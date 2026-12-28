extends "res://lab.gd"

var squad:Array=[]
var cuts:Dictionary={}
var clock_label:Label
var banner:Label
var total:=false
var match_bank:Dictionary
var plan:RefCounted
var dressed:Array=[]
var blobs:Array=[]
const Character=preload("res://character.gd")
const PARTS=["head","chest","hip","left_boot","right_boot","left_glove","right_glove"]
const Moves=preload("res://moves.gd")
const Recorded=preload("res://recorded.gd")
const Bench=preload("res://bench.gd")
var bench:RefCounted
# A figure for everybody on the way off or on: [rig, model, shadow].
var walkers:Array=[]

func _ready():
	var args:=OS.get_cmdline_user_args()
	var path:String=args[0] if args.size() else "res://match-7.json"
	var raw=JSON.parse_string(FileAccess.get_file_as_string(path))
	if not raw is Dictionary or not raw.has("pitch") or raw.frames.size()!=raw.options.seconds*30+1:
		push_error("Invalid match replay")
		get_tree().quit(1)
		return
	data=raw
	data.hz=30
	speed=1.
	camera=Camera3D.new()
	add_child(camera)
	camera.projection=Camera3D.PROJECTION_ORTHOGONAL
	var w:=float(data.pitch.x)
	var z:=float(data.pitch.z)
	# Grass around the pitch, for those who walk off.
	box(Vector3(0,-0.1,0),Vector3(2*w+22,0.12,2*z+24),Color("#144f3f"))
	for j in 16:
		box(Vector3(0,-0.06,(j-7.5)*(z+3)/8),Vector3(2*w+8,0.12,(z+3)/8),Color("#186952") if j%2 else Color("#1b7459"))
	var chalk:=Color("#d0e7d9")
	box(Vector3.ZERO,Vector3(2*w,0.02,0.10),chalk)
	for j in 80:
		var a:=TAU*j/80
		var line:=box(Vector3(9.15*cos(a),0.01,9.15*sin(a)),Vector3(0.09,0.02,0.73),chalk)
		line.rotation.y=-a
	for s in [-1,1]:
		box(Vector3(s*w,0,0),Vector3(0.1,0.02,2*z),chalk)
		box(Vector3(0,0,s*z),Vector3(2*w,0.02,0.1),chalk)
		box(Vector3(0,0.01,s*(z-11)),Vector3(0.26,0.02,0.26),ICE)
		var area:=Vector2(13,12) if data.pitch.n==7 else Vector2(20.16,16.5)
		for rect in [Vector2(9.16,5.5),area]:
			box(Vector3(0,0,s*(z-rect.y)),Vector3(2*rect.x,0.02,0.09),chalk)
			for edge in [-1,1]:
				box(Vector3(edge*rect.x,0,s*(z-rect.y/2)),Vector3(0.09,0.02,rect.y),chalk)
		for edge in [-1,1]:
			box(Vector3(edge*3.71,1.22,s*z),Vector3(0.1,2.44,0.1),ICE)
			box(Vector3(edge*3.71,2.44,s*(z+0.75)),Vector3(0.05,0.05,1.5),chalk)
		box(Vector3(0,2.49,s*z),Vector3(7.52,0.1,0.1),ICE)
		for j in 23:
			box(Vector3((j-11)*0.334,1.22,s*(z+1.5)),Vector3(0.022,2.44,0.022),chalk)
		for j in 9:
			box(Vector3(0,j*0.305,s*(z+1.5)),Vector3(7.4,0.022,0.022),chalk)
	match_bank=FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	# Clips captured from film stay on this computer; the viewer works without.
	if FileAccess.file_exists("res://captured.bin"):
		match_bank.merge(FileAccess.open("res://captured.bin",FileAccess.READ).get_var())
	# The character model is a local file. Without it the simple figures play.
	var dress:PackedScene=load("res://player.scn") if FileAccess.file_exists("res://player.scn") and not args.has("--simple") else null
	if dress!=null:
		light()
	for i in int(data.pitch.n)*2:
		var one:=figure(dress,i,i)
		squad.append(one[0])
		if dress!=null:
			dressed.append(one[1])
			blobs.append(one[2])
	ball=mesh(sphere(0.11),Vector3.ZERO,ICE)
	shade=mesh(sphere(0.18),Vector3.ZERO,INK)
	shade.scale.y=0.04
	for e in data.outcome.events:
		if e.kind in ["kickoff","halftime","goal_kick","corner","throw","penalty","offside","free_kick","throw_in","indirect","drop"]:
			cuts[ceili(e.tick/4.)]=true
	plan=Moves.new(data,match_bank,cuts)
	bench=Bench.new(data,cuts)
	for trip in bench.walks:
		# Whoever comes on is somebody else than the one going off.
		walkers.append(figure(dress,trip.player,trip.player+(7 if trip.fresh else 0)))
	if data.pitch.n==11:
		for s in [-1,1]:
			box(Vector3(s*(w+4.6),0.42,9.9),Vector3(0.45,0.08,9.),chalk)
			for k in 4:
				box(Vector3(s*(w+4.6),0.2,6.+k*2.6),Vector3(0.35,0.4,0.08),INK)
	if not args.has("--no-poses"):
		plan.recorded=Recorded.open(path+".pose",data,FileAccess.get_file_as_bytes(path).size())
	panel(0,0,1280,66,INK)
	panel(0,657,1280,63,INK)
	panel(35,20,5,26,MINT)
	clock_label=label_at(55,16,22,"")
	banner=label_at(465,19,19,"",MINT)
	status=label_at(885,19,18,"",AMBER)
	readout=label_at(35,676,15,"")
	label_at(595,676,15,"C Pitch   N / B Moves   P Set piece   U Change   Space Pause   ← / → Frame   R Replay   S Speed")
	progress=panel(0,654,1,3,MINT)
	update_pose()
	if args.has("--check"):
		paused=true
		var touches:={}
		for c in data.outcome.contacts:
			var f:=int(c.tick/4)
			for g in [f,f+1]:
				touches["%d/%d"%[g,c.player]]=PARTS.find(c.part)
		var furthest:=0.
		var astray:=0.
		var before:=[]
		var jump:=[0.]
		for index in data.frames.size():
			cursor=index
			update_pose()
			for j in squad.size():
				var actor:PlayerRig=squad[j]
				var keeper:bool=j%int(data.pitch.n)==0
				var hit:int=touches.get("%d/%d"%[index,j],-1)
				var now:=[]
				for k in 16:
					now.append(actor.get_bone_global_pose(k).origin)
				if index>0 and not cuts.has(index):
					for k in 16:
						var step:float=now[k].distance_to(before[j][k])
						if step>jump[0]:
							jump=[step,index,j,k,plan.current(j,index)]
				if index==0:
					before.append(now)
				else:
					before[j]=now
				for k in 7:
					var marker:=actor.play_marker(k)
					var gap:=marker.distance_to(xyz(data.frames[index].players[j].points[k]))
					# Exact wherever the ball is met, and exact everywhere while
					# no clip plays. Hands count only for a keeper near the ball.
					var free:float=actor.free_trunk if k<3 else actor.free_legs
					var strict:bool=k==hit or actor.active<=0. and free<=0. and (k<5 or keeper and actor.wary>=1.)
					if not marker.is_finite() or strict and gap>0.0001 or marker.y<0.:
						push_error("Invalid match skeleton at %d / %d part %d off %.4f clip %s"%[index,j,k,gap,plan.current(j,index)])
						get_tree().quit(1)
						return
					# Recorded running stays around the body of the physics.
					if k==2 and actor.active<=0.:
						astray=maxf(astray,gap)
					if k==2:
						furthest=maxf(furthest,gap)
		for trip in bench.walks:
			var p:Vector3=bench.place(trip,trip.first)
			for f in range(ceili(trip.first),ceili(trip.last)):
				var q:Vector3=bench.place(trip,f)
				if not q.is_finite() or q.distance_to(p)*30.>9.:
					push_error("A walk jumps at %d: player %d, %.2f m/s"%[f,trip.player,q.distance_to(p)*30.])
					get_tree().quit(1)
					return
				p=q
		print("WALKS ",bench.walks.size())
		if astray>0.3:
			push_error("Recorded running leaves the player's position by %.2f m"%astray)
			get_tree().quit(1)
			return
		if furthest>1.9:
			push_error("Body leaves the player's position by %.2f m"%furthest)
			get_tree().quit(1)
			return
		var names:Array=plan.used.keys().filter(func(x): return plan.used[x]>0)
		if plan.recorded!=null:
			for clip in plan.recorded.names:
				if not names.has(clip):
					names.append(clip)
			print("RECORDED hips at most %.3f m away"%astray)
		names.sort()
		print("STEP ",jump)
		print("CLIPS ",JSON.stringify(names))
		print("MATCH OK ",squad.size()," players, ",data.frames.size()," frames")
		get_tree().quit()

func figure(dress:PackedScene,i:int,look:int)->Array:
	var n:=int(data.pitch.n)
	var actor:=PlayerRig.new()
	add_child(actor)
	actor.setup(match_bank,i<n)
	if i%n==0:
		for hand in [6,9]:
			actor.oval(hand,Vector3.ZERO,Vector3.ONE*0.2,AMBER)
	if dress==null:
		return [actor,null,null]
	var body:=Character.new()
	add_child(body)
	body.setup(dress,i<n,i%n==0,look%n)
	var blob:=mesh(sphere(0.34),Vector3.ZERO,Color(0.02,0.09,0.08,0.45))
	blob.scale=Vector3(1.,0.02,1.)
	blob.material_override.transparency=BaseMaterial3D.TRANSPARENCY_ALPHA
	for item in actor.pieces:
		item[1].visible=false
	return [actor,body,blob]

func place_walkers():
	for k in walkers.size():
		var w:Dictionary=bench.walks[k]
		var on:bool=cursor>=w.first and cursor<w.last
		var one:Array=walkers[k]
		for part in one:
			if part!=null:
				part.visible=on
		if not on:
			continue
		var s:Dictionary=bench.state(w,cursor)
		one[0].pose_walk(s.at,s.face,s.speed,s.phase,cursor/30.+k*1.7)
		if one[1]!=null:
			one[1].follow(one[0])
			one[2].position=one[1].position+Vector3.UP*0.015

# Jump to the next change of players. After the last, start over.
func next_change():
	if bench.walks.is_empty():
		return
	var starts:Array=[]
	for w in bench.walks:
		starts.append(w.path[1][0] if w.fresh else w.first)
	starts.sort()
	var next:float=starts[0]
	for s in starts:
		if s>cursor+20.:
			next=s
			break
	showing={}
	paused=false
	cursor=maxf(0.,next-10.)
	update_pose()

# Jump to a move nobody has shown yet, close up. The same key steps on.
var showing:Dictionary={}
var gallery:Array=[]
var page:=-1
func next_move(way:int):
	if gallery.is_empty():
		var seen:={}
		for k in squad.size():
			for m in plan.moves[k]:
				if not seen.has(m.clip) or m.last-m.first>seen[m.clip].move.last-seen[m.clip].move.first+3:
					seen[m.clip]={"move":m,"player":k}
		var names:=seen.keys()
		names.sort()
		for clip in names:
			gallery.append(seen[clip])
	if gallery.is_empty():
		return
	page=posmod(page+way,gallery.size())
	showing=gallery[page]
	cursor=maxf(0.,showing.move.first-6.)
	paused=false
	update_pose()

func light():
	var sun:=DirectionalLight3D.new()
	sun.rotation=Vector3(-0.95,0.75,0)
	sun.light_energy=1.15
	sun.light_color=Color("#fff3dc")
	sun.shadow_enabled=true
	sun.directional_shadow_max_distance=70.
	add_child(sun)
	var air:=WorldEnvironment.new()
	air.environment=Environment.new()
	air.environment.background_mode=Environment.BG_COLOR
	air.environment.background_color=INK
	air.environment.ambient_light_source=Environment.AMBIENT_SOURCE_COLOR
	air.environment.ambient_light_color=Color("#cfe0ee")
	air.environment.ambient_light_energy=0.75
	add_child(air)
	var fill:=DirectionalLight3D.new()
	fill.rotation=Vector3(-0.5,-2.2,0)
	fill.light_energy=0.35
	fill.light_color=Color("#bcd4ff")
	add_child(fill)

func _unhandled_key_input(e):
	if not e.pressed:
		return
	match e.keycode:
		KEY_C: total=not total
		KEY_N: next_move(1)
		KEY_B: next_move(-1)
		KEY_P: next_set_piece()
		KEY_U: next_change()
		KEY_SPACE,KEY_LEFT,KEY_RIGHT,KEY_ESCAPE,KEY_R,KEY_S: super._unhandled_key_input(e)

# Average ball position around the cursor, half a second each way. It depends
# only on the cursor, so pausing, stepping and rewinding show the same view.
func follow() -> Vector3:
	var middle:=int(cursor)
	var sum:=Vector3.ZERO
	var weight:=0.
	for way in [-1,1]:
		for k in range(0 if way==1 else 1,17):
			var i:int=middle+way*k
			if i<0 or i>=data.frames.size() or cuts.has(i if way==1 else i+1) and k>0:
				break
			var w:=maxf(0.,16.-absf(i-cursor))
			sum+=xyz(data.frames[i].ball)*w
			weight+=w
	return sum/weight

# Touchline camera, low and close like a broadcast. C shows the whole pitch.
# Corners, prepared free kicks and penalties: call and kick, in frames.
func set_pieces()->Array:
	var out:=[]
	var list:Array=data.outcome.events
	for k in list.size()-1:
		var e:Dictionary=list[k]
		if e.kind in ["corner","free_kick","penalty"] and list[k+1].tick-e.tick>=400:
			out.append([ceili(e.tick/4.),list[k+1].tick/4.,e])
	return out

# Two seconds before the next one is taken. After the last, start over.
func next_set_piece():
	var all:=set_pieces()
	if all.is_empty():
		return
	showing={}
	paused=false
	var next:Array=all[0]
	for s in all:
		if s[1]-60.>cursor+1.:
			next=s
			break
	cursor=maxf(next[0],next[1]-60.)
	update_pose()

# Before a set piece show the ball and the box together, then follow the ball.
func staging()->Array:
	for s in set_pieces():
		var kick:float=s[1]
		if cursor>=s[0] and cursor<kick+64.:
			var e:Dictionary=s[2]
			var spot:=Vector3(e.ball[0],0.,e.ball[2])
			var box:=Vector3(0.,0.,signf(spot.z)*(data.pitch.z-10.))
			return [1.-smoothstep(kick+28.,kick+64.,cursor),spot.lerp(box,0.85 if e.kind=="corner" else 0.6)]
	return [0.,Vector3.ZERO]

func place_camera():
	if total:
		camera.projection=Camera3D.PROJECTION_ORTHOGONAL
		camera.size=2*data.pitch.x+11
		camera.position=Vector3(29,55,0)
		camera.look_at(Vector3.ZERO)
		return
	camera.projection=Camera3D.PROJECTION_PERSPECTIVE
	if not showing.is_empty():
		if cursor>showing.move.last+12. or cursor<showing.move.first-12.:
			showing={}
		else:
			var body:Vector3=squad[showing.player].get_bone_global_pose(0).origin
			var face:=xyz(data.frames[int(showing.move.at)].players[showing.player].face)
			camera.fov=30.
			body.y=0.95
			camera.position=body+(face.cross(Vector3.UP)*0.85+face*0.55).normalized()*7.+Vector3.UP*1.1
			camera.look_at(body)
			return
	camera.fov=30.
	for s in bench.shows:
		if cursor>=s[0] and cursor<s[1]:
			var actors:Vector3=bench.centre(s,cursor)
			camera.position=actors+Vector3(19,9,0)
			camera.look_at(actors)
			return
	var target:=follow()
	target.x=clampf(target.x,-data.pitch.x+4,data.pitch.x-4)
	target.y=1.
	target.z=clampf(target.z,-data.pitch.z+8,data.pitch.z-8)
	var stage:=staging()
	target=target.lerp(stage[1]+Vector3.UP,stage[0])
	camera.position=target+Vector3(25,12,0)*lerpf(1.,1.42,stage[0])
	camera.look_at(target)

func update_pose():
	var i:=int(cursor)
	var j:=mini(i+1,data.frames.size()-1)
	var u:=0. if cuts.has(j) else cursor-i
	var a=data.frames[i]
	var b=data.frames[j]
	var men:=[0,0]
	for k in squad.size():
		squad[k].pose_match(a.players[k],b.players[k],u,i+u,plan,k)
		# Those sent off wait far outside and are not shown.
		var on:bool=bench.here(i,k)
		men[k/int(data.pitch.n)]+=int(on)
		squad[k].visible=on and not bench.missing(k,cursor)
	for k in dressed.size():
		dressed[k].follow(squad[k])
		dressed[k].visible=squad[k].visible
		blobs[k].visible=squad[k].visible
		blobs[k].position=dressed[k].position+Vector3.UP*0.015
	place_walkers()
	ball.position=xyz(a.ball).lerp(xyz(b.ball),u)
	# A ball in the hands moves with the hands on screen. The rules also put it
	# on the line until a throw is taken.
	for hold in plan.carried:
		if cursor<hold[1] or cursor>hold[2]+7.:
			continue
		var actor:PlayerRig=squad[hold[0]]
		var trunk:=actor.get_bone_global_pose(1).basis
		var hands:=(actor.get_bone_global_pose(6).origin+actor.get_bone_global_pose(9).origin)*0.5
		var m=plan.current(hold[0],cursor)
		var grip:=1.
		if m!=null and m.clip=="throw in":
			grip=plan.weight(m,cursor)
			hands+=trunk.y*0.06
		else:
			grip=smoothstep(hold[1],hold[1]+4.,cursor)
			hands+=trunk.z*0.07
		# Out of the hand and onto its real path.
		grip*=1.-smoothstep(hold[2],hold[2]+7.,cursor)
		ball.position=ball.position.lerp(hands,grip)
	shade.position=Vector3(ball.position.x,0.02,ball.position.z)
	place_camera()
	var scores:=[0,0]
	var spots:=[0,0]
	var decider:=false
	var last:="READY"
	for e in data.outcome.events:
		if e.tick>cursor*4:
			break
		if e.kind=="goal":
			(spots if decider else scores)[int(e.team)]+=1
		decider=decider or e.kind=="shootout"
		last=e.kind.to_upper().replace("_"," ")
		if e.kind=="countdown":
			last="COUNTDOWN   %d"%maxi(0,5-int((cursor*4-e.tick)/120.))
		if e.kind in ["yellow","red","sub"]:
			last="%s   %s %02d"%[{"yellow":"YELLOW CARD","red":"RED CARD","sub":"SUBSTITUTE"}[e.kind],"RED" if e.team else "BLUE",int(e.player)%int(data.pitch.n)+1]
	clock_label.text="BLUE   %d    –    %d   RED       %02d:%02d"%[scores[0],scores[1],int(cursor/1800.),int(cursor/30.)%60]
	if decider:
		clock_label.text="BLUE   %d    –    %d   RED       PENALTIES   %d – %d"%(scores+spots)
	banner.visible=not decider
	banner.text="%d v %d    /    %03d   ·   %03d"%[men[0],men[1],data.pitch.shapes[0],data.pitch.shapes[1]]
	status.text=last if showing.is_empty() else "%d/%d  %s"%[page+1,gallery.size(),showing.move.clip]
	progress.size.x=1280*cursor/(data.frames.size()-1)
	readout.text="%s    /    %s   vs   %s     /     %s"%["PAUSED" if paused else "%.2fx"%speed,data.options.blue.to_upper(),data.options.red.to_upper(),"FREE BALL" if a.owner==null else "PLAYER %02d    ENERGY %d%%"%[a.owner+1,roundi(a.energy[int(a.owner)]*100)]]
