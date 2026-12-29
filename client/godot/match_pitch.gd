extends "res://lab.gd"

var squad:Array=[]
var box_view:Node2D
var cuts:Dictionary={}
const Stadium=preload("res://stadium.gd")
const Hud=preload("res://hud.gd")
const Controls=preload("res://controls.gd")
const Library=preload("res://library.gd")
const UI=preload("res://ui.gd")
var controls:CanvasLayer
var source:=""
var marks:Array=[]
var stadium:Node3D
var hud:CanvasLayer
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
	var picked:=Library.chosen!=""
	var path:String=Library.chosen if picked else args[0] if args.size() else "res://match-7.json"
	source=ProjectSettings.globalize_path(path)
	var raw
	var cover:CanvasLayer
	if picked:
		# From the front page: show something while the file is read.
		cover=curtain()
		var got:=[null]
		var task:=WorkerThreadPool.add_task(func(): got[0]=JSON.parse_string(FileAccess.get_file_as_string(path)))
		while not WorkerThreadPool.is_task_completed(task):
			await get_tree().process_frame
		WorkerThreadPool.wait_for_task_completion(task)
		raw=got[0]
		if not raw is Dictionary or not raw.has("frames"):
			go_home()
			return
	else:
		raw=JSON.parse_string(FileAccess.get_file_as_string(path))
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
	stadium=Stadium.new(data.pitch,data.outcome.events)
	add_child(stadium)
	var chalk:=Color("#e6eee2")
	box(Vector3.ZERO,Vector3(2*w,0.02,0.10),chalk)
	arc(Vector3.ZERO,9.15,0.,TAU,chalk)
	disc(Vector3.ZERO,0.14,chalk)
	for s in [-1,1]:
		box(Vector3(s*w,0,0),Vector3(0.1,0.02,2*z),chalk)
		box(Vector3(0,0,s*z),Vector3(2*w,0.02,0.1),chalk)
		disc(Vector3(0,0,s*(z-11)),0.12,chalk)
		var area:=Vector2(13,12) if data.pitch.n==7 else Vector2(20.16,16.5)
		if area.y>11.:
			var half:=acos(clampf((area.y-11.)/9.15,0.,1.))
			arc(Vector3(0,0,s*(z-11)),9.15,-s*PI/2-half,-s*PI/2+half,chalk)
		for edge in [-1,1]:
			var from:=atan2(-s,-edge)
			arc(Vector3(edge*w,0,s*z),1.,from-PI/4,from+PI/4,chalk)
		for rect in [Vector2(9.16,5.5),area]:
			box(Vector3(0,0,s*(z-rect.y)),Vector3(2*rect.x,0.02,0.09),chalk)
			for edge in [-1,1]:
				box(Vector3(edge*rect.x,0,s*(z-rect.y/2)),Vector3(0.09,0.02,rect.y),chalk)
		for edge in [-1,1]:
			box(Vector3(edge*3.71,1.22,s*z),Vector3(0.1,2.44,0.1),ICE)
			box(Vector3(edge*3.71,2.44,s*(z+0.75)),Vector3(0.05,0.05,1.5),chalk)
			for j in 4:
				box(Vector3(edge*3.71,1.22,s*(z+0.3*(j+1))),Vector3(0.02,2.44,0.02),chalk)
			for j in 8:
				box(Vector3(edge*3.71,j*0.305,s*(z+0.75)),Vector3(0.02,0.02,1.5),chalk)
		box(Vector3(0,2.49,s*z),Vector3(7.52,0.1,0.1),ICE)
		for j in 23:
			box(Vector3((j-11)*0.334,1.22,s*(z+1.5)),Vector3(0.022,2.44,0.022),chalk)
			box(Vector3((j-11)*0.334,2.44,s*(z+0.75)),Vector3(0.02,0.02,1.5),chalk)
		for j in 9:
			box(Vector3(0,j*0.305,s*(z+1.5)),Vector3(7.4,0.022,0.022),chalk)
	match_bank=FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	# Clips captured from film stay on this computer; the viewer works without.
	if FileAccess.file_exists("res://captured.bin"):
		match_bank.merge(FileAccess.open("res://captured.bin",FileAccess.READ).get_var())
	# The character model is a local file. Without it the simple figures play.
	var dress:PackedScene=load("res://player.scn") if FileAccess.file_exists("res://player.scn") and not args.has("--simple") else null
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
	cuts=Moves.restarts_at(data)
	var poses=null
	if not args.has("--no-poses"):
		poses=Recorded.open(path+".pose",data,FileAccess.get_file_as_bytes(path).size())
	plan=Moves.new(data,match_bank,cuts,poses)
	bench=Bench.new(data,cuts)
	for trip in bench.walks:
		# Whoever comes on is somebody else than the one going off.
		walkers.append(figure(dress,trip.player,trip.player+(7 if trip.fresh else 0)))
	if data.pitch.n==11:
		for s in [-1,1]:
			box(Vector3(s*(w+4.6),0.42,9.9),Vector3(0.45,0.08,9.),chalk)
			for k in 4:
				box(Vector3(s*(w+4.6),0.2,6.+k*2.6),Vector3(0.35,0.4,0.08),INK)
	hud=Hud.new(data.pitch)
	add_child(hud)
	update_pose()
	if not args.has("--check"):
		get_viewport().msaa_3d=Viewport.MSAA_4X
		if picked:
			await take_picture()
			var seen:=Library.seen(source)
			if seen>0.03 and seen<0.97:
				cursor=seen*last()
		if args.has("--full-body"):
			gallery=plan.full.gallery(plan,data.outcome.contacts)
		elif args.has("--live-body"):
			gallery=plan.live.gallery(plan)
		elif args.has("--box-runs"):
			box_view=preload("res://box_view.gd").new()
			add_child(box_view)
			box_view.setup(data)
			gallery=delivery_gallery()
			for shot in gallery:
				shot.move.last=last()
		elif args.has("--air-landing"):
			gallery=landing_gallery()
		elif args.has("--delivery"):
			gallery=delivery_gallery()
		elif args.has("--balance"):
			gallery=balance_gallery()
		elif args.has("--falls") or args.has("--steps"):
			gallery=recovery_gallery(args.has("--falls"))
		elif args.has("--body") or args.has("--landing"):
			gallery=body_gallery(args.has("--landing"))
		elif args.has("--movement") or args.has("--stride"):
			gallery=movement_gallery(args.has("--stride"))
		elif args.has("--shield"):
			gallery=shield_gallery()
		elif args.has("--aerial"):
			for i in squad.size():
				for m in plan.moves[i]:
					if m.has("impact") or m.has("plunge"):
						gallery.append({"move":m,"player":i})
		if not gallery.is_empty():
			gallery.sort_custom(func(a,b): return a.move.at<b.move.at)
			speed=0.5
			if args.has("--air-landing"):
				for k in gallery.size():
					if gallery[k].move.air_landing.kind!="step":
						page=k-1
						break
			next_move(1)
		controls=Controls.new(self)
		add_child(controls)
		if cover!=null:
			cover.queue_free()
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
							var motion=plan.current(j,index)
							jump=[step,index,j,k,motion.clip if motion!=null else "run"]
				if index==0:
					before.append(now)
				else:
					before[j]=now
				for k in 7:
					var marker:=actor.play_marker(k)
					var expected:=xyz(data.frames[index].players[j].points[k])
					# Unconstrained upper-body markers include the recorded
					# response. A ball touch must match the original sweep.
					if not keeper and k!=hit and k<2:
						expected+=plan.motion[j].head[index] if k==0 else plan.motion[j].chest[index]
					var gap:=marker.distance_to(expected)
					# Exact wherever the ball is met, and exact everywhere while
					# no clip plays. Hands count only for a keeper near the ball.
					var free:float=actor.free_trunk if k<3 else actor.free_legs
					var strict:bool=k==hit or actor.active<=0. and free<=0. and (k<5 or keeper and actor.wary>=1.)
					var tolerance:=0.0001
					if k!=hit and k in [3,4] and plan.recovery[j].has(index) and k==3+plan.recovery[j][index].leg:
						tolerance=0.171
					if not marker.is_finite() or strict and gap>tolerance or marker.y<0.:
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

func curtain()->CanvasLayer:
	var out:=CanvasLayer.new()
	out.layer=9
	var back:=ColorRect.new()
	back.color=UI.BACK
	back.size=Vector2(1280,720)
	back.theme=UI.theme()
	out.add_child(back)
	for line in [[Library.title(source),26,UI.PAPER,320],["正在載入…",16,UI.SOFT,368]]:
		var l:=UI.words(line[0],line[1],line[2])
		l.size=Vector2(1280,40)
		l.position.y=line[3]
		l.horizontal_alignment=HORIZONTAL_ALIGNMENT_CENTER
		back.add_child(l)
	add_child(out)
	return out

# For the front page: the first goal, or some moment of play without one.
func take_picture():
	var file:=Library.picture(source)
	if FileAccess.file_exists(file) or DisplayServer.get_name()=="headless":
		return
	DirAccess.make_dir_recursive_absolute("user://thumbs")
	var goals:=moments().filter(func(m): return m.big)
	var kept:=cursor
	cursor=clampf(goals[0].mark-8. if goals.size() else last()*0.3,0.,last())
	update_pose()
	var view:=SubViewport.new()
	view.size=Vector2i(584,328)
	view.msaa_3d=Viewport.MSAA_4X
	view.world_3d=get_world_3d()
	var eye:=Camera3D.new()
	view.add_child(eye)
	add_child(view)
	eye.global_transform=camera.global_transform
	eye.fov=camera.fov*0.72
	eye.make_current()
	view.render_target_update_mode=SubViewport.UPDATE_ALWAYS
	for k in 3:
		await RenderingServer.frame_post_draw
	view.get_texture().get_image().save_jpg(file,0.88)
	view.queue_free()
	cursor=kept
	update_pose()

func last()->float:
	return data.frames.size()-1.

func seek(frame:float):
	showing={}
	cursor=clampf(frame,0.,last())

func go_home():
	if not data.is_empty():
		Library.watched(source,cursor/last())
	get_tree().change_scene_to_file("res://home.tscn")

# What is worth jumping to: where to start, where it happens, and its name.
func moments()->Array:
	if marks.is_empty():
		var kicks:={}
		for s in set_pieces():
			kicks[s[2]]=maxf(s[0],s[1]-60.)
		for e in data.outcome.events:
			var name:=""
			var start:float=e.tick/4.-60.
			match e.kind:
				"goal":
					start=e.tick/4.-150.
					name=headline(e)
				"corner","free_kick","penalty":
					if not kicks.has(e):
						continue
					start=kicks[e]
					name="%s %s"%[headline(e),UI.SIDE[int(e.team)]]
				"yellow","red","sub","injury","halftime","shootout": name=headline(e)
				_: continue
			var at:=clampf(start,0.,last())
			var mark:=maxf(at,e.tick/4.) if e.kind!="corner" else at+60.
			marks.append({"at":at,"mark":minf(mark,last()),"text":name,"team":int(e.team),"big":e.kind=="goal"})
		marks.sort_custom(func(a,b): return a.mark<b.mark)
	return marks

func _process(delta):
	if hud==null or data.is_empty():
		return
	if not paused:
		cursor+=delta*data.hz*speed
		if cursor>=last():
			cursor=last()
			paused=true
	update_pose()
	if controls!=null:
		controls.step(delta)
		hud.lift(controls.shown)

func arc(at:Vector3,radius:float,from:float,to:float,color:Color):
	var parts:=maxi(6,int((to-from)*radius/0.7))
	var width:=(to-from)*radius/parts
	for j in parts:
		var a:=from+(to-from)*(j+0.5)/parts
		var line:=box(at+Vector3(radius*cos(a),0.,radius*sin(a)),Vector3(0.09,0.02,width+0.01),color)
		line.rotation.y=-a

func disc(at:Vector3,radius:float,color:Color):
	var shape:=CylinderMesh.new()
	shape.top_radius=radius
	shape.bottom_radius=radius
	shape.height=0.02
	mesh(shape,at,color)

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

# Use the same replay for both gait modes. Look at travel and heading,
# not the selected clip, so switching off matching preserves every camera.
func movement_gallery(detail:=false)->Array:
	var best:={}
	var names:=["衝刺步幅","轉向換步","減速收步"]
	var scores:=[5.5,1.1,1.5]
	if detail:
		names.append_array(["起步加速","橫向側移"])
		scores.append_array([1.5,1.2])
	var count:=int(data.pitch.n)
	var last_cut:=-1
	var scanned:=0
	for f in range(30,data.frames.size()-36,3):
		while scanned<=f+36:
			if cuts.has(scanned):
				last_cut=scanned
			scanned+=1
		if last_cut>=f-30:
			continue
		for i in squad.size():
			if i%count==0 or not bench.here(f,i) or plan.current(i,f)!=null:
				continue
			var start:float=plan.gaits[i][f-8][1]
			var end:float=plan.gaits[i][f+8][1]
			var turn:=xyz(data.frames[f-8].players[i].face).angle_to(xyz(data.frames[f+8].players[i].face))
			var values:=[minf(start,end),turn*smoothstep(1.,3.,start),start-end]
			if detail:
				var gait:Array=plan.gaits[i][f]
				values.append_array([end-start,absf(sin(gait[2]))*gait[1]])
			for k in values.size():
				if values[k]>scores[k]:
					scores[k]=values[k]
					best[k]={"player":i,"move":{"at":f,"first":f-24,"last":f+24,"clip":names[k]}}
	var distance:=0.
	for i in squad.size():
		for m in plan.moves[i]:
			if m.has("kick") and m.kick.offset.length()>distance:
				distance=m.kick.offset.length()
				best[names.size()]={"player":i,"move":{"at":m.at,"first":m.first,"last":m.last,"clip":"出腳與支撐"}}
	if detail:
		for shot in best.values():
			shot.move.stride=true
	return best.values()

# Live decisions are stored on the event/impact. Read the current
# stability from the frames instead of guessing a collision from a clip.
func landing_gallery()->Array:
	var shots:=[]
	var names:={"step":"落地補步","brace":"單手撐地","roll":"側滾卸力"}
	for i in plan.air_landings.size():
		var track:Dictionary=plan.air_landings[i]
		for f in track:
			var e:Dictionary=track[f]
			if e.start!=f:
				continue
			shots.append({"player":i,"move":{"at":float(e.start),"first":maxf(0.,e.start-12.),
				"last":minf(last(),e.end+2.),"clip":names.get(e.kind,"失衡落地"),"air_landing":e}})
	return shots

# Follow the first actual touch after the service, including interceptions.
func delivery_gallery()->Array:
	var shots:=[]
	var types:={"driven":"快平傳中","inswing":"內彎傳中","outswing":"外彎傳中","half":"半高傳中","lofted":"高吊傳中"}
	var saves:={"catch":"門將摘球","punch":"門將擊球","parry":"門將撲擋","chest":"胸部停球"}
	for cross in data.outcome.get("open_crosses",[]):
		for hit in data.outcome.contacts:
			if hit.tick<=cross.tick:
				continue
			var at:=Moves.impact_frame(hit)
			var first:=maxf(0.,cross.tick/4.-5.)
			if at-first>95. or at>=last() or (not hit.has("heading") and not saves.has(hit.action)):
				break
			var result:String=saves.get(hit.action,"")
			if hit.has("heading"):
				result="%s觸球  甩頭 +%.1f m/s"%[Moves.Full.patch(hit.heading),hit.heading.drive_mps]
				if hit.heading.has("technique"):
					var method:String=Moves.Full.TECHNIQUES.get(hit.heading.technique,"頭球")
					result="%s · %s  %.1f m/s"%[method,Moves.Full.patch(hit.heading),xyz(hit.after).length()]
			# Keep the ball in view through the keeper's response to the header.
			var tail:=50. if hit.get("heading",{}).has("technique") else 22.
			var finish:=minf(last(),at+tail)
			for f in range(ceili(at),ceili(finish)+1):
				if cuts.has(f):
					finish=f-0.01
					break
			if finish>at:
				shots.append({"player":int(hit.player),"move":{"first":first,"at":at,"last":finish,
					"clip":types[cross.kind],"delivery":cross,"contact":hit,"result":result}})
			break
	return shots

func balance_gallery()->Array:
	var shots:=[]
	if not data.frames[0].has("balance"):
		return shots
	for e in data.outcome.events:
		if e.kind!="off_balance":
			continue
		var t:float=e.tick/4.
		shots.append({"player":int(e.player),"move":{"at":t,"first":t-16.,"last":t+24.,
			"clip":"失衡","stability":true}})
	var tired:={}
	for c in data.outcome.contacts:
		if not c.has("execution"):
			continue
		var header:bool=c.action=="header"
		var detail:Dictionary=c.execution
		var t:=Moves.impact_frame(c)
		var shot:={"player":int(c.player),"move":{"at":t,"first":t-18.,"last":t+15.,
			"clip":"爭頂" if header else "疲勞出腳","stability":true,"detail":detail,"high":header}}
		if header and detail.contest>0.:
			shots.append(shot)
		elif not header and detail.fatigue>0. and (tired.is_empty() or detail.fatigue>tired.move.detail.fatigue):
			tired=shot
	if not tired.is_empty():
		shots.append(tired)
	for shot in shots:
		var m:Dictionary=shot.move
		m.first=maxf(0.,m.first)
		m.last=minf(last(),m.last)
		# Keep the camera on one side of a restart.
		for f in range(floori(m.at),maxi(0,floori(m.first))-1,-1):
			if cuts.has(f):
				m.first=maxf(m.first,f)
				break
		for f in range(floori(m.at)+1,ceili(m.last)+1):
			if cuts.has(f):
				m.last=minf(m.last,f-0.01)
				break
	return shots

# Use the same step/roll windows as the solver so a replay with different
# timing or no such action never gets a fabricated highlight.
func recovery_gallery(falls:bool)->Array:
	var shots:=[]
	for i in squad.size():
		if falls:
			for m in plan.moves[i]:
				if m.clip=="soccer trip":
					shots.append({"player":i,"move":{"at":m.fall.at,"first":m.first,"last":m.fall.last,
						"clip":"倒地、撐地與起身","roll":true}})
		else:
			for f in plan.recovery[i]:
				var step:Dictionary=plan.recovery[i][f]
				if f==step.start:
					shots.append({"player":i,"move":{"at":step.land,"first":step.impact,"last":step.end,
						"clip":"失衡補步","step":true}})
	return shots

# Pick the strongest contact in each burst. Keep the line of sight fixed
# at impact so crossing players never cause a 180 degree camera turn.
func body_gallery(landings_only:bool)->Array:
	var shots:=[]
	var recent:={}
	var start:=0
	var end:int=data.frames.size()
	for f in end:
		if cuts.has(f):
			start=f
		if f<start+24:
			continue
		for hit in data.frames[f].get("reactions",[]):
			if hit.load<0.25 or (landings_only and hit.opponent!=null):
				continue
			var last_frame:=mini(f+36,end-1)
			for g in range(f+1,last_frame+1):
				if cuts.has(g):
					last_frame=g-1
					break
			if last_frame<f+16:
				continue
			# Two opponents landing together can have different recovery
			# motions. Deduplicate repeated impulses per player for this view.
			var i:=int(hit.player)
			var group:=i if landings_only else -1
			var slot:int=recent.get(group,-1)
			if slot>=0 and shots[slot].move.at>=maxi(start,f-42):
				if shots[slot].load>=hit.load:
					continue
			else:
				slot=shots.size()
				recent[group]=slot
				shots.append({})
			var players:Array=data.frames[f].players
			var view:=xyz(players[i].face).rotated(Vector3.UP,0.85)
			var title:="落地回穩"
			if hit.opponent!=null:
				title="身體對抗"
				var delta:=xyz(players[i].points[2])-xyz(players[hit.opponent].points[2])
				var side:=delta.cross(Vector3.UP).normalized()
				if side!=Vector3.ZERO:
					view=side if side.dot(view)>0. else -side
			shots[slot]={"player":i,"other":hit.opponent,"view":view,"load":hit.load,
				"move":{"at":f,"first":f-18,"last":last_frame-12,"clip":title}}
	return shots

# Only offer sustained shielding, skip momentary switches of tactical role.
func shield_gallery()->Array:
	var out:=[]
	for i in squad.size():
		var f:=0
		while f<data.frames.size():
			if data.frames[f].players[i].phase!="shield":
				f+=1
				continue
			var start:=f
			var best:=f
			while f<data.frames.size() and (f==start or not cuts.has(f)) and data.frames[f].players[i].phase=="shield":
				if plan.pressure[i][f].y>plan.pressure[i][best].y:
					best=f
				f+=1
			if f-start>=8 and plan.pressure[i][best].y>0.65:
				var shot:={"first":start,"last":f-1,"at":best,"clip":"護球卡位"}
				out.append({"move":shot,"player":i})
	return out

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
	cursor=showing.move.first if showing.move.has("full") or showing.move.has("stability") or showing.move.has("delivery") else maxf(0.,showing.move.first-6.)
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
	if controls==null:
		return
	controls.wake()
	match e.keycode:
		KEY_SPACE,KEY_K: controls.toggle()
		KEY_LEFT,KEY_RIGHT:
			var way:=1 if e.keycode==KEY_RIGHT else -1
			if e.ctrl_pressed:
				controls.skip(way)
			else:
				controls.jump(way*5)
		KEY_J: controls.jump(-10)
		KEY_L: controls.jump(10)
		KEY_COMMA,KEY_PERIOD,KEY_LESS,KEY_GREATER:
			var way:=1 if e.keycode in [KEY_PERIOD,KEY_GREATER] else -1
			if e.shift_pressed:
				controls.pace(way)
			else:
				paused=true
				seek(round(cursor)+way)
		KEY_0,KEY_1,KEY_2,KEY_3,KEY_4,KEY_5,KEY_6,KEY_7,KEY_8,KEY_9: seek(last()*(e.keycode-KEY_0)/10.)
		KEY_HOME: seek(0.)
		KEY_END: seek(last())
		KEY_R:
			seek(0.)
			paused=false
		KEY_F: UI.turn_fullscreen()
		KEY_M: hud.map_on=not hud.map_on
		KEY_C: total=not total
		KEY_H,KEY_SLASH,KEY_QUESTION: controls.open(controls.help)
		KEY_ESCAPE:
			if controls.shut():
				pass
			elif DisplayServer.window_get_mode()==DisplayServer.WINDOW_MODE_FULLSCREEN:
				UI.turn_fullscreen()
			else:
				go_home()
		KEY_N: next_move(1)
		KEY_B: next_move(-1)
		KEY_P: next_set_piece()
		KEY_U: next_change()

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
		var margin:=0. if showing.move.has("full") or showing.move.has("stability") or showing.move.has("delivery") else 12.
		if cursor>showing.move.last+margin or cursor<showing.move.first-margin:
			showing={}
		else:
			var body:Vector3=squad[showing.player].get_bone_global_pose(0).origin
			if box_view!=null:
				var dir:=signf(showing.move.contact.ball[2])
				var target:=Vector3(ball.position.x*0.34,0.8,dir*(data.pitch.z-10.))
				camera.fov=42.
				camera.position=target+Vector3(0.,20.,-dir*22.)
				camera.look_at(target)
				return
			if showing.move.has("air_landing"):
				var e:Dictionary=showing.move.air_landing
				body.y=0.95
				camera.fov=31.
				camera.position=body+(Vector3(3.5,2.25,-4.3) if e.kind=="roll" else Vector3(-4.,1.55,-4.))
				camera.look_at(body)
				return
			if showing.move.has("delivery"):
				var shot:Dictionary=showing.move
				var toward:=signf(shot.contact.ball[2])
				var side_view:=Vector3(-signf(shot.delivery.velocity[0])*0.34,0.18,-toward).normalized()
				var distance:=ball.position.distance_to(body)
				var zoom:=smoothstep(1.2,9.,distance)
				body.y=clampf(shot.contact.ball[1]*0.64,0.92,1.42)
				var focus:=body.lerp(ball.position,0.5*zoom)
				camera.fov=29.
				camera.position=focus+side_view*(7.5+1.22*distance*zoom)+Vector3.UP*distance*0.25
				camera.look_at(focus)
				return
			if showing.move.has("full"):
				var shot:Dictionary=showing.move
				var span:=0.
				if shot.partner!=null:
					var other:Vector3=squad[int(shot.partner)].get_bone_global_pose(0).origin
					span=minf(body.distance_to(other),4.)
					body+=(other-body).limit_length(3.)*0.5
				var near_ground:=1.-smoothstep(0.2,0.86,body.y)
				var high:bool=shot.full in ["jump","header"]
				body.y=clampf(body.y+0.15,0.48,1.35) if high else 1.02-0.48*near_ground
				camera.fov=30.
				camera.position=body+shot.view*(6.5+0.62*span)+Vector3.UP*(1.15+near_ground)
				camera.look_at(body)
				return
			if showing.has("view"):
				var span:=0.
				if showing.other!=null:
					var other:Vector3=squad[showing.other].get_bone_global_pose(0).origin
					span=body.distance_to(other)
					body=body.lerp(other,0.5)
				body.y=1.22 if showing.other==null else 1.02
				camera.fov=27.
				camera.position=body+showing.view*sqrt(39.+span*span*2.)+Vector3.UP*0.88
				camera.look_at(body)
				return
			var face:=xyz(data.frames[int(showing.move.at)].players[showing.player].face)
			if showing.move.has("drive"):
				var down:=1.-smoothstep(0.24,0.86,body.y)
				body.y=1.12-0.55*down
				camera.fov=30.
				camera.position=body+face.rotated(Vector3.UP,1.2)*5.8+Vector3.UP*(1.12+down*0.94)
				camera.look_at(body)
				return
			if showing.move.has("stride"):
				body.y=0.96
				camera.fov=29.
				camera.position=body+face.rotated(Vector3.UP,1.05)*5.2+Vector3.UP*0.94
				camera.look_at(body)
				return
			if showing.move.has("stability"):
				var high:bool=showing.move.get("high",false)
				var angle:=face.rotated(Vector3.UP,1.36)
				body.y=1.25 if high else 0.98
				camera.fov=28.
				camera.position=body+angle*(7.3 if high else 6.3)+Vector3.UP*1.0
				camera.look_at(body)
				return
			if showing.move.has("roll") or showing.move.has("step"):
				var fall:bool=showing.move.has("roll")
				var dt:float=cursor-showing.move.at
				var low:=smoothstep(1.,16.,dt)*(1.-smoothstep(showing.move.last-26.,showing.move.last-4.,cursor))
				body.y=0.95-0.53*low if fall else 0.82
				var side:=face.rotated(Vector3.UP,-2.08 if fall else 1.15)
				camera.fov=27.
				camera.position=body+side*(5.5 if fall else 4.9)+Vector3.UP*(1.65 if fall else 0.8)
				camera.look_at(body)
				return
			camera.fov=30.
			body.y=1.24 if showing.move.has("flight") else 0.95
			var angle:=face.cross(Vector3.UP)*0.85+face*0.55
			if showing.move.has("plunge"):
				angle=Vector3.UP.cross(face)*0.94+face*0.34
			camera.position=body+angle.normalized()*7.+Vector3.UP*1.1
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
	camera.position=target+Vector3(26.5,9.6,0)*lerpf(1.,1.42,stage[0])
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
	ball.position=plan.ball_at(i,u)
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
	if box_view!=null:
		box_view.seek(cursor)
	var scores:=[0,0]
	var spots:=[0,0]
	var decider:=false
	var news:=""
	var since:=INF
	for e in data.outcome.events:
		if e.tick>cursor*4:
			break
		if e.kind=="goal":
			(spots if decider else scores)[int(e.team)]+=int(e.get("points",1))
		decider=decider or e.kind=="shootout"
		var told:=headline(e)
		if told!="":
			news=told
			since=cursor/30.-e.tick/120.
	stadium.show_at(cursor/30.,camera)
	hud.clock.text="%02d:%02d"%[int(cursor/1800.),int(cursor/30.)%60]
	hud.score.text="%d - %d"%[scores[0],scores[1]]
	if decider:
		hud.clock.text="點球"
		hud.score.text="%d - %d"%[spots[0],spots[1]]
	if not showing.is_empty():
		var label:String=showing.move.clip
		if showing.move.has("full"):
			var sample:Dictionary=plan.live.tracks[showing.player].get(int(cursor),{})
			if not sample.is_empty() and showing.move.full!="header":
				label+="   支撐 %d%%   傾斜 %.1f°"%[roundi(sample.support*100.),rad_to_deg(xyz(sample.tilt).length())]
		elif showing.move.has("drive"):
			var live:Dictionary=plan.live.tracks[showing.player].get(int(cursor),{})
			if not live.is_empty():
				label+="   支撐 %d%%   軀幹 %.1f°   下沉 %.1f cm"%[roundi(live.support*100.),rad_to_deg(xyz(live.tilt).length()),live.compression_m*100.]
		elif showing.move.has("stride"):
			var profile=plan.motion[showing.player]
			label+="  %d 號   %d cm   %d kg   %.1f m/s"%[showing.player%plan.count+1,roundi(profile.height*100.),roundi(profile.mass),plan.gaits[showing.player][int(cursor)][1]]
		elif showing.move.has("air_landing"):
			label+="  落地平衡 %d%%"%roundi(showing.move.air_landing.balance*100.)
		elif box_view!=null and not box_view.current.is_empty():
			label+="  "+("分區接應" if box_view.current.service else "二點球預判")
		elif showing.move.has("delivery"):
			if cursor<showing.move.at:
				label+="  %.1f m/s"%xyz(showing.move.delivery.velocity).length()
			else:
				label+="  "+showing.move.result
		elif showing.move.has("stability"):
			var value:float=lerpf(a.balance[showing.player],b.balance[showing.player],u)
			if showing.move.has("detail") and cursor>=showing.move.at:
				label+="  動作品質 %d%%"%roundi(showing.move.detail.quality*100.)
			else:
				label+="  平衡 %d%%"%roundi(value*100.)
		elif showing.move.has("plunge"):
			label="魚躍頭球" if showing.move.has("impact") else "魚躍撲空"
		elif showing.move.has("cushion"):
			label="胸部停球"
		elif showing.move.has("look_in"):
			label="跳躍頭球" if showing.move.has("flight") else "站立頭球"
		hud.tell("%d/%d  %s"%[page+1,gallery.size(),label],1.)
	else:
		hud.tell(news,1.-smoothstep(3.6,4.2,since))
	var dots:=[]
	for k in squad.size():
		var p:Vector3=xyz(a.players[k].points[2]).lerp(xyz(b.players[k].points[2]),u)
		dots.append(Vector2(p.x,p.z) if squad[k].visible else null)
	hud.map.men=dots
	hud.map.ball=Vector2(ball.position.x,ball.position.z)
	hud.map.holder=-1 if a.owner==null else int(a.owner)
	hud.map.visible=hud.map_on and not total and not (controls!=null and controls.peek.visible)
	hud.map.queue_redraw()
	var held:bool=a.owner!=null
	hud.stamina.visible=held
	hud.stamina_back.visible=held
	hud.holder.text=""
	if held:
		var n:=int(data.pitch.n)
		hud.holder.text="%s %d 號"%[UI.SIDE[int(a.owner>=n)],int(a.owner)%n+1]
		hud.stamina.size.x=120.*a.energy[int(a.owner)]
	hud.note.text="" if speed==1. else UI.times(speed)
	if men[0]!=men[1]:
		hud.note.text="%d 打 %d   "%men+hud.note.text
	hud.bar.size.x=1280*cursor/(data.frames.size()-1)

# What the scoreboard announces. Ordinary passes and touches stay unsaid.
func headline(e:Dictionary)->String:
	var side:String=UI.SIDE[int(e.team)]
	match e.kind:
		"goal": return ("頭球進球 +2 " if int(e.get("points",1))==2 else "進球 ")+side
		"yellow","red","sub":
			return "%s %s %d 號"%[{"yellow":"黃牌","red":"紅牌","sub":"換人"}[e.kind],side,int(e.player)%int(data.pitch.n)+1]
		"off_balance": return "%s %d 號失衡脫球"%[side,int(e.player)%int(data.pitch.n)+1]
		"countdown": return "倒數 %d"%maxi(0,5-int((cursor*4-e.tick)/120.))
	return {"kickoff":"開球","halftime":"下半場","fulltime":"比賽結束","corner":"角球","penalty":"點球","offside":"越位",
		"free_kick":"任意球","shootout":"點球大戰","injury":"受傷"}.get(e.kind,"")
