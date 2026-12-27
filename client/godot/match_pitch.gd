extends "res://lab.gd"

var squad:Array=[]
var cuts:Dictionary={}
var clock_label:Label
var banner:Label
var total:=false
var match_bank:Dictionary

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
	for i in int(data.pitch.n)*2:
		var actor:=PlayerRig.new()
		add_child(actor)
		actor.setup(match_bank,i<data.pitch.n)
		if i%int(data.pitch.n)==0:
			for hand in [6,9]:
				actor.oval(hand,Vector3.ZERO,Vector3.ONE*0.2,AMBER)
		squad.append(actor)
	ball=mesh(sphere(0.11),Vector3.ZERO,ICE)
	shade=mesh(sphere(0.18),Vector3.ZERO,INK)
	shade.scale.y=0.04
	for e in data.outcome.events:
		if e.kind in ["kickoff","halftime","goal_kick","corner","throw","penalty","offside","free_kick","throw_in"]:
			cuts[ceili(e.tick/4.)]=true
	panel(0,0,1280,66,INK)
	panel(0,657,1280,63,INK)
	panel(35,20,5,26,MINT)
	clock_label=label_at(55,16,22,"")
	banner=label_at(465,19,19,"",MINT)
	status=label_at(885,19,18,"",AMBER)
	readout=label_at(35,676,15,"")
	label_at(595,676,15,"C  Full pitch    Space  Pause    ← / →  Frame    R  Replay    S  Speed")
	progress=panel(0,654,1,3,MINT)
	update_pose()
	if args.has("--check"):
		paused=true
		for index in data.frames.size():
			cursor=index
			update_pose()
			for j in squad.size():
				var actor:PlayerRig=squad[j]
				for k in 7:
					var marker:=actor.play_marker(k)
					if not marker.is_finite() or marker.distance_to(xyz(data.frames[index].players[j].points[k]))>0.0001:
						push_error("Invalid match skeleton at %d / %d"%[index,j])
						get_tree().quit(1)
						return
		print("MATCH OK ",squad.size()," players, ",data.frames.size()," frames")
		get_tree().quit()

func _unhandled_key_input(e):
	if not e.pressed:
		return
	match e.keycode:
		KEY_C: total=not total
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
func place_camera():
	if total:
		camera.projection=Camera3D.PROJECTION_ORTHOGONAL
		camera.size=2*data.pitch.x+11
		camera.position=Vector3(29,55,0)
		camera.look_at(Vector3.ZERO)
		return
	camera.projection=Camera3D.PROJECTION_PERSPECTIVE
	camera.fov=30.
	var target:=follow()
	target.x=clampf(target.x,-data.pitch.x+4,data.pitch.x-4)
	target.y=1.
	target.z=clampf(target.z,-data.pitch.z+8,data.pitch.z-8)
	camera.position=target+Vector3(25,12,0)
	camera.look_at(target)

func update_pose():
	var i:=int(cursor)
	var j:=mini(i+1,data.frames.size()-1)
	var u:=0. if cuts.has(j) else cursor-i
	var a=data.frames[i]
	var b=data.frames[j]
	for k in squad.size():
		squad[k].pose_play(a.players[k],b.players[k],u,cursor/30.)
	ball.position=xyz(a.ball).lerp(xyz(b.ball),u)
	shade.position=Vector3(ball.position.x,0.02,ball.position.z)
	place_camera()
	var scores:=[0,0]
	var last:="READY"
	for e in data.outcome.events:
		if e.tick>cursor*4:
			break
		if e.kind=="goal":
			scores[int(e.team)]+=1
		last=e.kind.to_upper().replace("_"," ")
	clock_label.text="BLUE   %d    –    %d   RED       %02d:%02d"%[scores[0],scores[1],int(cursor/1800.),int(cursor/30.)%60]
	banner.text="%d v %d    /    %03d   ·   %03d"%[data.pitch.n,data.pitch.n,data.pitch.shapes[0],data.pitch.shapes[1]]
	status.text=last
	progress.size.x=1280*cursor/(data.frames.size()-1)
	readout.text="%s    /    %s   vs   %s     /     %s"%["PAUSED" if paused else "%.2fx"%speed,data.options.blue.to_upper(),data.options.red.to_upper(),"FREE BALL" if a.owner==null else "PLAYER %02d    ENERGY %d%%"%[a.owner+1,roundi(a.energy[int(a.owner)]*100)]]
