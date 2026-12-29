extends SceneTree
# Synthetic 30 Hz packets isolate camera motion from tactical randomness.
const Pitch = preload("res://live_pitch.gd")
const Hud = preload("res://live_hud.gd")
var pitch := Pitch.new()
var hud := Hud.new()
var failures := 0
var count := 0
var marked := 0
var state := {
	"pitch": {"n": 11, "x": 34.0, "z": 52.5},
	"tick": 0, "seconds": 120, "score": [0, 0], "done": false,
	"selected": 9, "attack_z": -1.0, "events": [{"kind":"kickoff"}],
	"frame": {"players": [], "energy": [], "owner": null, "ball": [0.0, 0.11, 0.0]}
}

func _initialize():
	run.call_deferred()

func expect(ok: bool, what: String):
	if not ok:
		if failures < 8:
			push_error("LIVE CAMERA tick %d   %s" % [state.tick, what])
		failures += 1

func actor(x: float, z: float) -> Dictionary:
	return {"role":"player", "phase":"set", "face":[0.,0.,-1.], "boot":0.06, "points":[
		[x,1.60,z-0.11], [x,1.32,z-0.06], [x,0.935,z],
		[x-0.13,0.085,z-0.13], [x+0.13,0.085,z-0.13],
		[x-0.29,0.93,z-0.23], [x+0.29,0.93,z-0.23]]}

func advance():
	var cam := pitch.camera
	var previous := cam.position
	var size := cam.size
	var jump := pitch.ball.position.distance_to(Pitch._v(state.frame.ball)) > 7.0
	pitch.present(state)
	hud.present(state, 0.0)
	var viewport := root.get_visible_rect().size
	var on_screen := cam.unproject_position(pitch.ball.position) / viewport
	expect(on_screen.x > 0.06 and on_screen.x < 0.94 and on_screen.y > 0.14 and on_screen.y < 0.86, "ball outside safe region")
	expect(cam.is_position_in_frustum(pitch.ball.position), "ball clipped")
	expect(cam.basis.x.is_equal_approx(Vector3.RIGHT), "camera flipped")
	expect(cam.size <= 35.0 and cam.size >= 19.5, "unbounded zoom")
	if not jump and count > 0:
		expect(absf(cam.size-size) <= 1.17, "abrupt zoom")
		var motion := cam.position - previous
		expect(Vector2(motion.x, motion.dot(cam.basis.y)).length() < 1.8, "abrupt pan")
	if hud.pin.visible:
		marked += 1
		expect(hud.pin_number.text == str(state.selected + 1), "wrong shirt number")
		var to_player := cam.unproject_position(pitch.marker.position) - viewport*0.5
		expect(to_player.normalized().dot(hud.pin.toward) > 0.97, "pin points away")
		expect(Rect2(Vector2.ZERO, viewport).grow(-24.).has_point(hud.pin.position), "pin clipped")
	else:
		expect(cam.is_position_in_frustum(pitch.marker.position), "selection missing without a guide")
	count += 1
	state.events = []
	state.tick += 4

func run():
	root.add_child(pitch)
	root.add_child(hud)
	pitch.setup(state.pitch)
	for i in 22:
		state.frame.players.append(actor(0., 0.32))
		state.frame.energy.append(1.0)
	for step in 15:
		advance()
	# The wide opening pass changes selection by 26 m in one command.
	state.selected = 8
	state.frame.players[8] = actor(25.84, 5.775)
	advance()
	expect(pitch.camera.is_position_in_frustum(pitch.marker.position), "opening receiver clipped")
	for step in 30:
		advance()
	expect(not hud.pin.visible, "pan did not settle")
	# Hard switch to a defender at the other end, followed by a high cross.
	state.selected = 2
	state.frame.players[2] = actor(-26., 50.)
	for step in 15:
		advance()
	expect(hud.pin.visible, "far switch lacks edge indicator")
	for step in 40:
		var t := step/39.0
		state.frame.ball = [-32.*t, 0.11+sin(t*PI)*10., -38.*t]
		advance()
	state.selected = 6
	state.frame.players[6] = actor(-32., -38.)
	state.frame.owner = 6
	for step in 36:
		advance()
	expect(hud.tip == "cross" and not hud.pin.visible, "wing hint or recenter")
	state.frame.owner = null
	state.frame.ball = [-30., 2., -36.]
	advance()
	expect(hud.tip == "header", "aerial controls")
	state.attack_z = 1.
	state.frame.ball = [32., 0.11, 38.]
	state.frame.players[6] = actor(32., 38.)
	state.frame.owner = 6
	advance()
	expect(hud.tip == "cross" and not hud.pin.visible, "half-time direction")
	print("LIVE CAMERA frames=",count," guided=",marked," failures=",failures)
	pitch.queue_free()
	hud.queue_free()
	await process_frame
	quit(int(failures>0))
