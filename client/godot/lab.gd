extends Node3D

const FILES = ["res://early.json", "res://demo.json", "res://late.json",
	"res://driven.json", "res://lofted.json", "res://low.json", "res://inswing.json", "res://outswing.json"]
const DUELS = ["res://shield.json", "res://intercept.json", "res://race.json", "res://aerial.json", "res://deflection.json"]
const GROUND = ["res://a4-dribble.json","res://a4-sprint.json","res://a4-turn.json","res://a4-trap.json","res://a4-shield.json"]
const PASSES = ["res://a5-cross.json","res://a5-driven.json","res://a5-lofted.json","res://a5-inswing.json",
	"res://a5-outswing.json","res://a5-cutback.json","res://a5-short.json","res://a5-long.json"]
const SHOTS = ["res://a6-place.json","res://a6-power.json","res://a6-curl.json","res://a6-low.json",
	"res://a6-volley.json","res://a6-halfvolley.json","res://a6-pressure.json","res://a6-post.json"]
var shot_id := -1
var shooting := false
var pass_id := -1
var passing := false
var ground_id := -1
const INK = Color("#0a1824")
const MINT = Color("#bbff65")
const ICE = Color("#edf8ff")
const AMBER = Color("#ffb557")

var data: Dictionary
var cursor := 0.0
var paused := false
var speed := 0.5
var ball: MeshInstance3D
const PlayerRig = preload("res://player.gd")
var head: Node3D
var defender: PlayerRig
var other_head: Node3D
var other_base: MeshInstance3D
var duel_id := -1
var torso: PlayerRig
var base: MeshInstance3D
var shade: MeshInstance3D
var trail: Node3D
var status: Label
var readout: Label
var jump: Label
var progress: ColorRect
var contact: ColorRect
var camera: Camera3D
var close_up := false

func _ready():
	var args := OS.get_cmdline_user_args()
	if not FileAccess.file_exists("res://motion.bin"):
		push_error("Run make motion in the project root to prepare the FBX clips.")
		get_tree().quit(1)
		return
	close_up=args.has("--close")
	if close_up:
		args.remove_at(args.find("--close"))
	build_pitch()
	build_hud()
	if args.has("--check"):
		paused = true
		var paths = FILES if args.size() == 1 else args.slice(1)
		for path in paths:
			if not load_clip(path) or not check_pose():
				push_error("Invalid replay pose: " + path)
				get_tree().quit(1)
				return
			print(path, " frames=", data.frames.size(), " header=", data.outcome.header_tick, " goal=", data.outcome.goal_tick)
		get_tree().quit()
		return
	if not load_clip(args[0] if args.size() else FILES[1]):
		get_tree().quit(1)
		return
	if args.size() == 3 and args[1] == "--preview":
		paused = true
		cursor = 149
		update_pose()
		await RenderingServer.frame_post_draw
		var error := get_viewport().get_texture().get_image().save_png(args[-1])
		get_tree().quit(error)

func check_pose() -> bool:
	torso.reset_metrics()
	defender.reset_metrics()
	for i in range(data.frames.size()):
		cursor = i
		update_pose()
		if data.has("ground"):
			for j in data.frames[i].players.size():
				var rig:=torso if j==0 else defender
				for foot in 2:
					var toe:=rig.toe_position(foot)
					if toe.distance_to(xyz(data.frames[i].players[j].toes[foot]))>0.00002 or toe.y<(0.04498 if passing else 0.08498):
						return false
		if torso.visible and not torso.measure(i,data.hz,xyz(data.frames[i].head)):
			return false
		if defender.visible and not defender.measure(i,data.hz,xyz(data.frames[i].players[1].head)):
			return false
		if ball.position.distance_to(xyz(data.frames[i].ball))>0.00001 or head.position.distance_to(xyz(data.frames[i].head))>0.00001:
			return false
		if data.outcome.has("duel"):
			if not defender.visible or other_head.position.distance_to(xyz(data.frames[i].players[1].head))>0.00001:
				return false
	for rig in [torso,defender]:
		if rig.visible:
			print("RIG ",JSON.stringify(rig.metrics))
	# Seeking backwards must rebuild exactly the same poses without integration.
	cursor=113.375
	update_pose()
	var saved: Array=[]
	for rig in [torso,defender]:
		if rig.visible:
			for id in rig.get_bone_count():
				saved.append(rig.get_bone_global_pose(id))
	cursor=276
	update_pose()
	cursor=113.375
	update_pose()
	for rig in [torso,defender]:
		if rig.visible:
			for id in rig.get_bone_count():
				if not rig.get_bone_global_pose(id).is_equal_approx(saved.pop_front()):
					return false
	if data.has("ground"):
		for tap in data.outcome.touches:
			cursor=tap.time_s*data.hz
			update_pose()
			var rig:=torso if tap.player==0 else defender
			var toe:=rig.toe_position(int(tap.foot))
			if toe.distance_to(xyz(tap.toe))>0.0001 or absf(ball.position.distance_to(toe)-(0.155 if passing else 0.17))>0.0002:
				return false
		print("GROUND ",data.ground.drill," contacts=",data.outcome.touches.size())
		return true
	var hit = data.outcome.get("impact")
	if data.cross.get("no_header",false) and (head.visible or torso.visible or base.visible):
		return false
	if data.outcome.has("duel"):
		for tap in data.outcome.duel.touches:
			cursor = tap.impact.time_s * data.hz
			update_pose()
			var center := xyz(tap.impact.point) + 0.11 * xyz(tap.impact.normal)
			if ball.position.distance_to(center) > 0.0002:
				return false
			var player := head if tap.player == "attacker" else other_head
			if tap.part == "head" and absf(ball.position.distance_to(player.position)-0.225) > 0.0002:
				return false
	elif hit != null:
		cursor = hit.time_s * data.hz
		update_pose()
		if absf(ball.position.distance_to(head.position) - 0.225) > 0.0001:
			return false
	return true

func read_clip(path: String) -> bool:
	var raw = JSON.parse_string(FileAccess.get_file_as_string(path))
	if not raw is Dictionary or (raw.get("version") != 1 and raw.get("version") != 2) or raw.get("hz") != 120 or not raw.get("frames") is Array or raw.frames.size() != 361:
		push_error("Missing or unsupported replay. Run make demo. " + path)
		return false
	if raw.version==2:
		if not raw.get("ground") is Dictionary or not raw.get("outcome") is Dictionary or not raw.outcome.get("touches") is Array:
			return false
		raw.cross={"jump_ms":0,"right":raw.ground.right}
		raw.outcome.header_tick=null
		raw.outcome.goal_tick=raw.outcome.get("goal_tick")
		for f in raw.frames:
			if not f is Dictionary or not f.get("players") is Array or f.players.size()!=(2 if raw.ground.drill=="shield" or raw.ground.get("pressure",0)>0 else 1):
				return false
			for player in f.players:
				if not player is Dictionary or not player.has_all(["head","feet","velocity","face","balance","toes"]) or player.toes.size()!=2:
					return false
				for v in [player.head,player.feet,player.face,player.velocity,player.toes[0],player.toes[1]]:
					if not v is Array or v.size()!=3 or not xyz(v).is_finite():
						return false
			f.head=f.players[0].head
			f.base_z=f.players[0].feet[2]
	elif raw.has("ground"):
		return false
	if not raw.get("cross") is Dictionary or not raw.cross.has("jump_ms") or not raw.get("outcome") is Dictionary or not raw.outcome.has_all(["header_tick","goal_tick"]):
		return false
	for frame in raw.frames:
		for field in ["head","ball","velocity"]:
			if not frame is Dictionary or not frame.get(field) is Array or frame[field].size() != 3:
				return false
			for value in frame[field]:
				if not value is float or not is_finite(value):
					return false
		if raw.outcome.has("duel"):
			if not frame.get("players") is Array or frame.players.size() != 2:
				return false
			for player in frame.players:
				for field in ["feet","head"]:
					if not player is Dictionary or not player.get(field) is Array or player[field].size() != 3:
						return false
					for value in player[field]:
						if not value is float or not is_finite(value):
							return false
	data = raw
	return true

func xyz(a: Array) -> Vector3:
	return Vector3(a[0], a[1], a[2])

func mesh(shape: PrimitiveMesh, pos: Vector3, color: Color, parent: Node3D = self) -> MeshInstance3D:
	var node := MeshInstance3D.new()
	node.mesh = shape
	var mat := StandardMaterial3D.new()
	mat.albedo_color = color
	mat.shading_mode = BaseMaterial3D.SHADING_MODE_UNSHADED
	node.material_override = mat
	parent.add_child(node)
	node.position = pos
	return node

func box(pos: Vector3, size: Vector3, color: Color) -> MeshInstance3D:
	var shape := BoxMesh.new()
	shape.size = size
	return mesh(shape, pos, color)

func sphere(radius: float) -> SphereMesh:
	var shape := SphereMesh.new()
	shape.radius = radius
	shape.height = radius * 2
	shape.radial_segments = 16
	shape.rings = 8
	return shape

func build_pitch():
	camera = Camera3D.new()
	trail = Node3D.new()
	torso = PlayerRig.new()
	add_child(camera)
	camera.projection = Camera3D.PROJECTION_ORTHOGONAL
	camera.size = 15
	camera.position = Vector3(4, 15, 19)
	camera.look_at(Vector3(-4, 1, -2))
	for i in range(-14, 14):
		box(Vector3(i*3+1.5,-0.06,0), Vector3(3,0.12,60), Color("#146553") if i%2 else Color("#166d59"))
	var line := Color("#9dcfb9")
	box(Vector3(0,0.01,-8), Vector3(66,0.02,0.09), line)
	for dimensions in [Vector2(9.16,5.5),Vector2(20.16,16.5)]:
		box(Vector3(0,0.01,dimensions.y-8),Vector3(2*dimensions.x,0.02,0.09),line)
		for side in [-1,1]:
			box(Vector3(side*dimensions.x,0.01,dimensions.y/2-8),Vector3(0.09,0.02,dimensions.y),line)
	box(Vector3(0,0.02,3),Vector3(0.22,0.02,0.22),ICE)
	for side in [-1,1]:
		box(Vector3(side*3.71,1.22,-8),Vector3(0.1,2.44,0.1),ICE)
	box(Vector3(0,2.49,-8), Vector3(7.52,0.1,0.1),ICE)
	for i in range(25):
		box(Vector3((i-12)*0.31,1.22,-9.5),Vector3(0.019,2.44,0.019),line)
	for i in range(9):
		box(Vector3(0,i*0.305,-9.5),Vector3(7.44,0.019,0.019),line)
	for side in [-1,1]:
		box(Vector3(side*3.71,2.44,-8.75),Vector3(0.045,0.045,1.5),line)
	var bank: Dictionary = FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	add_child(torso)
	torso.setup(bank,false)
	defender = PlayerRig.new()
	add_child(defender)
	defender.setup(bank,true)
	head = Node3D.new()
	other_head = Node3D.new()
	add_child(head)
	add_child(other_head)
	base = mesh(sphere(0.39),Vector3(0,0.02,0.32),Color("#094737"))
	base.scale.y = 0.025
	shade = mesh(sphere(0.15),Vector3.ZERO,Color("#062d29"))
	shade.scale.y = 0.04
	other_base = mesh(sphere(0.39),Vector3(0,0.02,0),Color("#094737"))
	other_base.scale.y = 0.025
	ball = mesh(sphere(0.11),Vector3.ZERO,ICE)
	add_child(trail)

func panel(x,y,w,h,color) -> ColorRect:
	var p := ColorRect.new()
	p.position = Vector2(x,y)
	p.size = Vector2(w,h)
	p.color = color
	add_child(p)
	return p

func label_at(x,y,size,text,color=ICE) -> Label:
	var l := Label.new()
	l.position = Vector2(x,y)
	l.add_theme_font_size_override("font_size",size)
	l.modulate = color
	l.text = text
	add_child(l)
	return l

func build_hud():
	panel(0,0,1280,84,INK)
	panel(0,626,1280,94,INK)
	panel(36,21,5,42,MINT)
	label_at(56,16,22,"FOOTBALL LAB")
	label_at(56,46,13,"A6    /    FINISHING      +      120 Hz",MINT)
	jump = label_at(520,27,20,"",AMBER)
	status = label_at(982,26,22,"",MINT)
	label_at(36,649,16,"F  Finish   P  Pass   G  Ground   C  Zoom   D  Duels   1–8  Crosses    SPACE  Pause    ← / →  Step    R  Restart    S  Speed")
	readout = label_at(36,681,14,"",MINT)
	panel(36,625,1208,5,Color("#416271"))
	progress = panel(36,625,0,5,MINT)
	contact = panel(36,619,3,17,AMBER)

func load_clip(path: String) -> bool:
	if not read_clip(path):
		return false
	cursor = 0
	for child in trail.get_children():
		child.free()
	shot_id=SHOTS.find(path)
	shooting=data.has("ground") and data.ground.has("timing_ms")
	if data.has("ground") and data.ground.has("swing") and data.outcome.arrival!=null:
		var gate:=xyz(data.outcome.arrival.position)
		var bar:=BoxMesh.new()
		bar.size=Vector3(4,0.012,0.055) if shooting else Vector3(0.055,0.012,4)
		mesh(bar,Vector3(gate.x,0.03,gate.z),AMBER,trail)
		mesh(sphere(0.075),gate,AMBER,trail)
	var dot := sphere(0.044)
	for i in range(0, data.frames.size(), 4):
		var after = data.outcome.header_tick != null and i >= data.outcome.header_tick
		mesh(dot,xyz(data.frames[i].ball),MINT if after else Color("#8fdacc"),trail)
	duel_id = DUELS.find(path)
	pass_id=PASSES.find(path)
	passing=data.has("ground") and data.ground.has("swing")
	ground_id=GROUND.find(path)
	defender.visible = data.outcome.has("duel") or (data.has("ground") and data.frames[0].players.size()==2)
	other_head.visible = defender.visible
	other_base.visible = defender.visible
	torso.bind_clip(data)
	if defender.visible:
		defender.bind_clip(data)
	head.visible = not data.cross.get("no_header",false)
	torso.visible = head.visible
	base.visible = head.visible
	var name_tag = path.get_file().get_basename().to_upper().left(12)
	jump.text = name_tag + ("   /   %04d ms" % int(data.cross.jump_ms) if head.visible else "   /   FREE")
	if data.has("ground"):
		jump.text=data.ground.drill.to_upper()
	camera.position = Vector3(4,15,19)
	camera.look_at(Vector3(-4,1,-2))
	if data.cross.get("right",false):
		camera.position.x = -4
		camera.look_at(Vector3(4,1,-2))
	contact.visible = data.outcome.header_tick != null
	if contact.visible:
		var marker = data.outcome.header_tick
		if data.outcome.get("impact") != null:
			marker = data.outcome.impact.time_s * data.hz
		contact.position.x = 36 + 1208 * marker / (data.frames.size()-1)
	if passing and not data.outcome.touches.is_empty():
		contact.visible=true
		contact.position.x=36+1208*data.outcome.touches[0].time_s*data.hz/(data.frames.size()-1)
	update_pose()
	return true

func _unhandled_key_input(event):
	if not event.pressed:
		return
	match event.keycode:
		KEY_1,KEY_2,KEY_3,KEY_4,KEY_5,KEY_6,KEY_7,KEY_8: load_clip(FILES[event.keycode-KEY_1])
		KEY_C: close_up = not close_up
		KEY_F:
			var path=SHOTS[(shot_id+1)%SHOTS.size()]
			if FileAccess.file_exists(path):
				load_clip(path)
		KEY_P:
			var path=PASSES[(pass_id+1)%PASSES.size()]
			if FileAccess.file_exists(path):
				load_clip(path)
		KEY_G:
			var path=GROUND[(ground_id+1)%GROUND.size()]
			if FileAccess.file_exists(path):
				load_clip(path)
		KEY_D:
			var path = DUELS[(duel_id+1)%DUELS.size()]
			if FileAccess.file_exists(path):
				load_clip(path)
		KEY_SPACE: paused = not paused
		KEY_R: cursor = 0
		KEY_S: speed = 1.0 if speed == 0.5 else (0.25 if speed == 1.0 else 0.5)
		KEY_LEFT, KEY_RIGHT:
			paused = true
			cursor = clampf(round(cursor) + (1 if event.keycode == KEY_RIGHT else -1),0,data.frames.size()-1)
		KEY_ESCAPE: get_tree().quit()

func _process(delta):
	if ball == null or data.is_empty():
		return
	if not paused:
		cursor += delta * data.hz * speed
		if cursor > data.frames.size()-1:
			cursor = 0
	update_pose()

# More than one player can contact the ball in the same physics tick.
func duel_ball(i:int, u:float, start:Vector3, finish:Vector3) -> Vector3:
	var previous := 0.0
	var ground:=data.has("ground")
	for tap in (data.outcome.touches if ground else data.outcome.duel.touches):
		if tap.tick != i+1:
			continue
		var at := clampf((tap.time_s if ground else tap.impact.time_s) * data.hz - i, previous, 1.0)
		var center := xyz(tap.ball) if ground else xyz(tap.impact.point) + 0.11 * xyz(tap.impact.normal)
		if u < at:
			return start.lerp(center, (u-previous)/(at-previous))
		previous = at
		start = center
	return start.lerp(finish,(u-previous)/(1.0-previous)) if previous < 1.0 else finish

func update_pose():
	var i := int(cursor)
	var a = data.frames[i]
	var b = data.frames[mini(i+1,data.frames.size()-1)]
	ball.position = xyz(a.ball).lerp(xyz(b.ball),cursor-i)
	# Split the segment at impact. Linear interpolation across the entire
	# frame would cut the corner and miss a fast glancing contact.
	var hit = data.outcome.get("impact")
	if defender.visible or data.has("ground"):
		ball.position = duel_ball(i,cursor-i,xyz(a.ball),xyz(b.ball))
	elif hit != null and i + 1 == data.outcome.header_tick:
		var u := clampf(hit.time_s * data.hz - i,0.0,1.0)
		var center := xyz(hit.point) + 0.11 * xyz(hit.normal)
		if cursor - i < u and u > 0.0:
			ball.position = xyz(a.ball).lerp(center,(cursor-i)/u)
		elif u < 1.0:
			ball.position = center.lerp(xyz(b.ball),(cursor-i-u)/(1.0-u))
	head.position = xyz(a.head).lerp(xyz(b.head),cursor-i)
	if torso.visible:
		torso.pose(cursor,data.hz,head.position)
		head.position=torso.get_bone_global_pose(3).origin
		base.position = Vector3(0,0.02,lerpf(a.get("base_z",0.32),b.get("base_z",0.32),cursor-i))
	if data.has("ground"):
		base.position.x=lerpf(a.players[0].feet[0],b.players[0].feet[0],cursor-i)
	if defender.visible:
		other_head.position=xyz(a.players[1].head).lerp(xyz(b.players[1].head),cursor-i)
		defender.pose(cursor,data.hz,other_head.position)
		other_head.position=defender.get_bone_global_pose(3).origin
		var foot := xyz(a.players[0].feet).lerp(xyz(b.players[0].feet),cursor-i)
		base.position.x=foot.x
		foot = xyz(a.players[1].feet).lerp(xyz(b.players[1].feet),cursor-i)
		other_base.position=Vector3(foot.x,0.02,foot.z)
	shade.position = Vector3(ball.position.x,0.025,ball.position.z)
	var side := -1.0 if data.cross.get("right",false) else 1.0
	camera.position.x = side*(4.0 + maxf(0,side*ball.position.x - 5.5))
	camera.position.z = 19.0 + ball.position.z - clampf(ball.position.z,-9.5,4.0)
	camera.position.y = 15.0 + maxf(0,ball.position.y - 4.0)
	if shooting and not close_up:
		var focus:=head.position.lerp(Vector3(0,1,-8),0.5)
		camera.size=maxf(10.0,data.ground.distance*0.86+4.0)
		camera.position=focus+Vector3(4*side,13,17)
		camera.look_at(focus)
	elif passing and not close_up:
		var focus:=head.position.lerp(ball.position,0.55)
		focus.y=1.0
		camera.size=maxf(5.0,head.position.distance_to(ball.position)*0.76)
		camera.position=focus+Vector3(2*side,12,16)
		camera.look_at(focus)
	elif close_up and torso.visible:
		camera.size=3.95
		var focus := head.position
		if defender.visible:
			focus=focus.lerp(other_head.position,0.5)
		focus.y=0.94 if data.has("ground") else 1.34
		camera.position=focus+Vector3(7*side,1.6,4)
		camera.look_at(focus)
	else:
		camera.size=15
		camera.look_at(camera.position+Vector3(-8*side,-14,-21))
	progress.size.x = 1208*cursor/(data.frames.size()-1)
	status.text = "CROSS"
	if data.has("ground"):
		status.text="TOUCHES   0"
		var count:=0
		for tap in data.outcome.touches:
			if tap.time_s*data.hz<=cursor:
				count+=1
				status.text=("DEFENDER   " if tap.player else "TOUCHES   ")+str(count)
	elif data.outcome.goal_tick != null and i >= data.outcome.goal_tick:
		status.text = "GOAL"
	elif data.outcome.header_tick != null and i >= data.outcome.header_tick:
		status.text = "HEADER"
		if defender.visible:
			status.text = data.outcome.duel.first_header.to_upper() + " HIT"
	elif not head.visible:
		status.text = "FREE FLIGHT"
	elif data.outcome.header_tick == null and side*ball.position.x > 0.4:
		status.text = "NO CONTACT"
	readout.text = "%s     /     %.2f s     /     FRAME %03d     /     BALL  %.1f m/s     /     HEIGHT  %.2f m" % ["PAUSED" if paused else "%.2fx" % speed,cursor/data.hz,i,xyz(a.velocity).length(),ball.position.y]
	if shooting:
		var r=data.outcome
		status.text="SET"
		if r.goal_tick!=null and i>=r.goal_tick:
			status.text="GOAL"
		elif r.frame_tick!=null and i>=r.frame_tick:
			status.text="WOODWORK"
		elif r.arrival!=null and cursor>=r.arrival.time_s*data.hz:
			status.text="OVER" if r.arrival.position[1]>2.33 else "WIDE"
		elif r.strike_tick!=null and i>=r.strike_tick:
			status.text="SHOT"
		elif cursor>data.hz:
			status.text="MISSED SWING"
		readout.text+="   /   %.1f m    /   TIMING  %+.0f ms" % [data.ground.distance,data.ground.timing_ms]
	elif passing:
		var arrival=data.outcome.arrival
		if arrival!=null and cursor>=arrival.time_s*data.hz:
			status.text="GATE   %.2f m" % arrival.position[1]
		elif cursor>data.hz and data.outcome.touches.is_empty():
			status.text="MISS"
		readout.text+="    /    SWING  %.1f m/s    /    GATE  %.0f m" % [data.ground.swing,data.ground.distance]
	if defender.visible:
		readout.text += "     /     BALANCE    A %02d%%    D %02d%%" % [roundi(a.players[0].balance*100), roundi(a.players[1].balance*100)]
