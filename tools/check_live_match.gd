extends SceneTree

# Real Rust host, native Godot scene, simulated device events. No renderer.
const MatchScene = preload("res://live_match.tscn")
var errors := 0
var game
var steps := 0
var previous := -1
var timeout := 0

func expect(ok: bool, msg: String):
	if not ok:
		push_error(msg)
		errors += 1

func key(code: Key, down: bool):
	var ev := InputEventKey.new()
	ev.keycode = code
	ev.pressed = down
	game._input(ev)

func _initialize():
	run.call_deferred()

func run():
	game = MatchScene.instantiate()
	game.size = 11
	game.seed_value = 24
	game.seconds = 6
	game.replay_dir = "target/a107"
	root.add_child(game)
	timeout = Time.get_ticks_msec()+20000
	while game.state.is_empty() and not game.child.is_empty() and Time.get_ticks_msec()<timeout:
		await process_frame
	if game.state.is_empty():
		push_error("No kickoff: "+game.hud.mode)
		quit(1)
		return
	expect(game.view.squad.size()==22,"team size")
	expect(game.hud.mode=="","live HUD")
	var first_pid: int = game.child.pid
	var abandoned: String = game.saved
	game.hud.restart_requested.emit()
	expect(game.state.is_empty() and first_pid!=game.child.pid,"restart did not replace the host")
	var paused_once := false
	var charged := false
	var half := false
	var spinning := false
	var peak := 0.
	while Time.get_ticks_msec()<timeout:
		await process_frame
		if game.state.is_empty():
			if game.child.is_empty(): break
			continue
		var state: Dictionary = game.state
		var tick := int(state.tick)
		if previous == tick:
			if game.child.is_empty(): break
			continue
		expect(previous<0 or tick>previous and (tick-previous)%4==0,"tick sequence")
		previous = tick
		steps += 1
		var q: Array = state.ball_rotation
		var rotation := Quaternion(q[0],q[1],q[2],q[3]).normalized()
		if absf(rotation.w)<0.99: spinning = true
		expect(absf(game.view.ball.quaternion.dot(rotation))>0.99999,"ball rotation")
		var at: Array = state.frame.ball
		peak = maxf(peak,game.view.ball.position.distance_to(Vector3(at[0],at[1],at[2])))
		expect(game.view.camera.is_position_in_frustum(game.view.ball.global_position),"ball out of view")
		expect(game.view.squad[int(state.selected)].is_visible_in_tree(),"missing player")
		if tick>=32 and not paused_once:
			paused_once = true
			key(KEY_ESCAPE,true)
			expect(game.paused and game.hud.mode=="paused","pause")
			for n in 6: await process_frame
			expect(game.state.tick==tick,"paused host advanced")
			game.hud.resume_requested.emit()
			key(KEY_W,true)
			key(KEY_J,true)
		if game.pad.charge>0.15:
			charged = true
			key(KEY_J,false)
			key(KEY_W,false)
		if state.attack_z>0: half = true
		if state.done: break
	expect(game.hud.mode=="finished" and game.state.done and previous==720,"did not finish "+game.hud.mode)
	expect(game.child.is_empty() and not game.pending,"host not closed")
	expect(paused_once and charged and half,"controls/half-time")
	expect(peak<0.0001 and spinning,"ball alignment/spin")
	expect(not FileAccess.file_exists(abandoned),"abandoned match saved")
	var header = game.Library.beginning(game.saved)
	expect(header != null and header.outcome.events[-1].kind=="fulltime","missing completed replay")
	if header != null:
		var flags := OS.get_cmdline_user_args()
		var aerial: int = game.Library.aerial()
		expect(int(header.options.get("aerial_ai", 0)) == aerial, "wrong aerial set")
		expect(header.options.get("square_up", false) == game.Library.square_up(), "wrong defenders")
		var composure := aerial>0 or flags.has("--composure")
		expect(header.options.get("composure", false) == composure, "wrong composure mode")
		var realism := composure or flags.has("--realism-pass")
		expect(header.options.get("realism_pass", false) == realism, "wrong realism mode")
		var tuned := realism or flags.has("--match-tuning")
		expect(header.options.get("match_tuning", false) == tuned, "wrong tuning mode")
		expect(header.options.get("contact_physics", false) == (tuned or flags.has("--contact-physics")), "wrong contact mode")
		DirAccess.remove_absolute(game.saved)
	print("LIVE MATCH steps=",steps," tick=",previous," peak_m=",peak," errors=",errors)
	game.queue_free()
	await process_frame
	quit(int(errors>0))
