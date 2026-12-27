extends "res://lab.gd"

const SCENES=["box","break","recycle","wide","sequence","loose","scramble","near","far","smash","glance","layoff","dive","clearance","contest","deny",
	"poke","intercept","slide","block","catch","claim","parry","punch","spill","rush"]
const PARTS=["head","chest","hip","left_boot","right_boot","left_glove","right_glove"]
var actors:Array=[]
var current:=0
var bank:Dictionary
var stage:Label
var phase_text:Label
var check_error:=0.0
var step_max:=0.0
var max_arm:=0.0
var max_leg:=0.0

func _ready():
	var args:=OS.get_cmdline_user_args()
	bank=FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	build_pitch()
	for node in [torso,defender,head,other_head,base,other_base]:
		node.hide()
	panel(0,0,1280,82,INK)
	panel(0,627,1280,93,INK)
	panel(32,20,5,40,MINT)
	label_at(52,14,21,"FOOTBALL LAB",ICE)
	label_at(52,44,13,"A7 – A11     /     120 Hz",MINT)
	stage=label_at(375,24,23,"")
	status=label_at(832,24,22,"",MINT)
	panel(32,625,1216,4,Color("#35505a"))
	progress=panel(32,625,0,4,MINT)
	readout=label_at(32,643,15,"")
	phase_text=label_at(32,678,15,"",MINT)
	label_at(580,678,14,"N / B  Next / Prev      C  Close      Space  Pause      ← / →  Frame      R  Replay      S  Speed")
	if args.has("--check"):
		paused=true
		for path in args.slice(1):
			if not load_clip(path) or not inspect_play():
				push_error("Invalid continuous play: "+path+" at "+str(cursor))
				get_tree().quit(1)
				return
			print("PLAY ",data.play.scene," actors=",actors.size()," events=",data.outcome.events.size()," error=",check_error," step=",step_max," arm=",max_arm," leg=",max_leg)
		get_tree().quit()
		return
	if not load_clip(args[0] if args.size() else "res://play-sequence.json"):
		get_tree().quit(1)

func load_clip(path:String)->bool:
	var raw=JSON.parse_string(FileAccess.get_file_as_string(path))
	if not raw is Dictionary or raw.get("version")!=3 or raw.get("hz")!=120 or raw.frames.size()!=(961 if raw.outcome.has("teams") else 601):
		return false
	data=raw
	cursor=0.
	var title:String="loose" if data.play.scene=="sequence" and data.play.grip==0 else data.play.scene
	current=SCENES.find(title)
	stage.text=("%02d   /   "%(current+1))+title.to_upper()
	for rig in actors:
		rig.free()
	actors.clear()
	for dot in trail.get_children():
		dot.free()
	for p in data.frames[0].players:
		var rig:=PlayerRig.new()
		add_child(rig)
		rig.setup(bank,p.role in ["marker","defender","keeper","back","cover","outlet"])
		if p.role=="keeper":
			for hand in [6,9]:
				rig.oval(hand,Vector3.ZERO,Vector3.ONE*0.19,AMBER)
		actors.append(rig)
	for e in data.outcome.events:
		var mark:=panel(32+1216*e.time_s*data.hz/(data.frames.size()-1),619,3,16,AMBER)
		mark.reparent(trail)
	update_pose()
	return true

func update_pose():
	var i:=int(cursor)
	var u:=cursor-i
	var a=data.frames[i]
	var b=data.frames[mini(i+1,data.frames.size()-1)]
	var start:=xyz(a.ball)
	var finish:=xyz(b.ball)
	var prev:=0.
	var last="READY"
	var focus:=start
	var nearest:=INF
	for e in data.outcome.events:
		if e.time_s*data.hz<=cursor:
			last=e.action.to_upper()
		if e.tick!=i+1:
			continue
		var at:=clampf(e.time_s*data.hz-i,prev,1.)
		if u<at:
			finish=start.lerp(xyz(e.ball),(u-prev)/(at-prev))
			start=finish
			break
		start=xyz(e.ball)
		prev=at
	ball.position=start.lerp(finish,(u-prev)/(1.-prev)) if prev<1. else finish
	shade.position=Vector3(ball.position.x,0.026,ball.position.z)
	for j in actors.size():
		var rig:PlayerRig=actors[j]
		rig.pose_play(a.players[j],b.players[j],u,cursor/data.hz)
		var hip:=rig.play_marker(2)
		var d:=hip.distance_to(ball.position)
		if d<nearest:
			nearest=d
			focus=hip
			phase_text.text=a.players[j].role.to_upper()+"    /    "+a.players[j].phase.to_upper()
	var side:= -1. if data.play.right else 1.
	var target:=Vector3(-1.5*side,0.65,-2.2)
	camera.size=19.
	if data.outcome.has("teams"):
		camera.size=27.
		target.z=clampf(ball.position.z*0.7,0.,14.)
		for player in a.players:
			if player.phase=="carry":
				var team:="RED" if player.role in ["marker","back","cover","outlet"] else "BLUE"
				last=team+" / "+player.role.to_upper()

	if close_up:
		target=focus.lerp(ball.position,0.55)
		target.y=maxf(1.,target.y)
		camera.size=clampf(nearest*1.2,4.3,17.)
	else:
		target.x+=clampf(ball.position.x-target.x,-15.,15.)*0.45
		target.z+=clampf(ball.position.z-target.z,-8.,10.)*0.4
	camera.position=target+Vector3(8*side,4 if close_up else 17,17)
	camera.look_at(target)
	progress.size.x=1216*cursor/(data.frames.size()-1)
	status.text="GOAL" if data.outcome.goal_tick!=null and i>=data.outcome.goal_tick else last
	readout.text="%s     /     %.3f s     /     FRAME %03d     /     BALL %.1f km/h     /     HEIGHT %.2f m"%["PAUSED" if paused else "%.2fx"%speed,cursor/data.hz,i,xyz(a.velocity).length()*3.6,ball.position.y]

func _unhandled_key_input(event):
	if not event.pressed:
		return
	match event.keycode:
		KEY_N,KEY_B:
			var direction:=1 if event.keycode==KEY_N else -1
			for distance in range(1,SCENES.size()+1):
				var next:=posmod(current+direction*distance,SCENES.size())
				var path="res://play-"+SCENES[next]+".json"
				if FileAccess.file_exists(path):
					load_clip(path)
					break
		KEY_C,KEY_R,KEY_SPACE,KEY_S,KEY_LEFT,KEY_RIGHT,KEY_ESCAPE:
			super._unhandled_key_input(event)

func inspect_play()->bool:
	check_error=0.
	max_arm=0.
	max_leg=0.
	step_max=0.
	var previous:Dictionary={}
	for i in data.frames.size():
		cursor=i
		update_pose()
		var frame=data.frames[i]
		if ball.position.distance_to(xyz(frame.ball))>0.00002:
			return false
		for j in actors.size():
			var rig:PlayerRig=actors[j]
			var p=frame.players[j]
			for bone_id in [4,5,7,8]:
				max_arm=maxf(max_arm,rig.lengths[bone_id])
			for bone_id in [10,11,13,14]:
				max_leg=maxf(max_leg,rig.lengths[bone_id])
			for id in rig.get_bone_count():
				var xf:=rig.get_bone_global_pose(id)
				if not xf.is_finite() or absf(xf.basis.determinant()-1.)>0.001:
					return false
				var key:=j*16+id
				if previous.has(key):
					step_max=maxf(step_max,xf.origin.distance_to(previous[key]))
				previous[key]=xf.origin
			for k in 7:
				check_error=maxf(check_error,rig.play_marker(k).distance_to(xyz(p.points[k])))
			for sole in rig.sole_meshes:
				if (sole.transform*Vector3(0,-0.5,0)).y< -0.0001:
					return false
	for e in data.outcome.events:
		cursor=e.time_s*data.hz
		update_pose()
		if e.role=="pitch":
			if absf(ball.position.y-0.11)>0.0001:
				return false
			continue
		var j:int=data.frames[0].players.find_custom(func(p):return p.role==e.role)
		if j<0 or PARTS.find(e.part)<0:
			return false
		var center:Vector3=actors[j].play_marker(PARTS.find(e.part))
		if center.distance_to(xyz(e.center))>0.0001 or absf(center.distance_to(ball.position)-0.11-e.radius)>0.0002:
			return false
	return check_error<0.00003
