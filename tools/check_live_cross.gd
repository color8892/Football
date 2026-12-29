extends SceneTree

# Exercise the actual training scene and input adapters with the local host.
const Drill = preload("res://live_cross.tscn")
var game
var failures := 0

func _initialize():
	run.call_deferred()

func expect(ok: bool, message: String):
	if not ok:
		push_error(message)
		failures += 1

func key(code: Key, down := true):
	var ev := InputEventKey.new()
	ev.keycode = code
	ev.pressed = down
	game._input(ev)

func wait_for_start(sign_x: int) -> bool:
	var end := Time.get_ticks_msec() + 5000
	while game.state.is_empty() and not game.child.is_empty() and Time.get_ticks_msec()<end:
		await process_frame
	if game.state.is_empty():
		expect(false,"No wing setup " + game.hud.mode)
		return false
	await create_timer(0.13).timeout
	expect(game.state.tick==0 and game.state.selected==8,"unexpected drift before input")
	expect(game.state.frame.ball[0]*sign_x > 20,"wrong side")
	var camera: Camera3D = game.view.camera
	for pos in [Vector3(-sign_x*5.,1.6,-43.),Vector3(0.,2.44,-52.5),Vector3(0.,0.,-34.)]:
		expect(camera.is_position_in_frustum(pos),"target area outside view")
	expect(game.hud.drill.visible and game.hud.tip=="cross","missing coaching hints")
	return true

func run():
	game = Drill.instantiate()
	game.replay_dir = ""
	root.add_child(game)
	if not await wait_for_start(1):
		quit(1)
		return
	# First let the player run, then rewind and take the opposite flank.
	key(KEY_W)
	await create_timer(0.25).timeout
	expect(not game.state.is_empty() and game.state.tick>0,"drill clock did not start")
	key(KEY_W,false)
	key(KEY_R)
	if not await wait_for_start(1):
		quit(1)
		return
	var restart := InputEventJoypadButton.new()
	restart.button_index = JOY_BUTTON_LEFT_STICK
	restart.pressed = true
	game._input(restart)
	expect(game.state.is_empty(),"left stick did not reset the drill")
	if not await wait_for_start(1):
		quit(1)
		return
	key(KEY_TAB)
	if not await wait_for_start(-1):
		quit(1)
		return
	# Lean forward and inside, release L, then immediately release the stick.
	key(KEY_L)
	var released := false
	var seen := false
	var end := Time.get_ticks_msec()+5000
	while not game.child.is_empty() and Time.get_ticks_msec()<end:
		await process_frame
		if not released and game.pad.charge>0.32:
			key(KEY_D)
			key(KEY_W)
			key(KEY_L,false)
			key(KEY_D,false)
			key(KEY_W,false)
			released = true
		for event in game.state.events:
			if event.kind=="cross":
				seen = true
				expect(event.player==8 and event.target==9,"wrong near-post receiver")
		if seen and game.state.frame.ball[1]>1.:
			break
	expect(seen and released and game.state.frame.ball[1]>1.,"live input failed to lift cross")
	expect(game.state.selected==9,"missing control handover")
	if not OS.get_cmdline_user_args().has("--a115"):
		expect(game.hud.contact_strip.visible and game.hud.touches.size()==1,"missing or duplicate contact")
		expect(game.hud.touch_labels[0].text.contains("傳中"),"wrong release label")
	print("LIVE CROSS tick=",game.state.tick," selected=",game.state.selected," errors=",failures)
	game.queue_free()
	await process_frame
	quit(int(failures>0))
