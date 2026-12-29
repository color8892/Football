extends SceneTree

const Controls = preload("res://live_input.gd")
var pad := Controls.new()
var checks := 0
var failures := 0

func _initialize() -> void:
	_run.call_deferred()

func expect(ok: bool, label: String) -> void:
	checks += 1
	if not ok:
		failures += 1
		push_error(label)

func key(code: Key, down := true, repeat := false) -> void:
	var event := InputEventKey.new()
	event.keycode = code
	event.pressed = down
	event.echo = repeat
	pad.feed(event)

func button(code: JoyButton, down := true, device := 0) -> void:
	var event := InputEventJoypadButton.new()
	event.device = device
	event.button_index = code
	event.pressed = down
	pad.feed(event)

func axis(code: JoyAxis, value: float, device := 0) -> void:
	var event := InputEventJoypadMotion.new()
	event.device = device
	event.axis = code
	event.axis_value = value
	pad.feed(event)

func sample(dt := 1.0 / 60.0) -> Dictionary:
	return pad.sample(dt)

func neutral() -> bool:
	return sample() == {"x": 0.0, "z": 0.0, "sprint": false, "action": "", "jump": false,
			"switch": false, "power": 0.0}

func _run() -> void:
	expect(neutral(), "initial state")
	key(KEY_W)
	key(KEY_RIGHT)
	key(KEY_SHIFT)
	var p := sample()
	expect(Vector2(p.x, p.z).is_equal_approx(Vector2(1,-1).normalized()) and p.sprint, "diagonal")
	key(KEY_A)
	key(KEY_DOWN)
	expect(sample().x == 0.0 and sample().z == 0.0, "opposite inputs")
	pad.reset()
	key(KEY_LEFT)
	key(KEY_S)
	p = sample()
	expect(p.x < 0 and p.z > 0, "negative x, positive z")
	pad.reset()
	key(KEY_SPACE)
	key(KEY_Q)
	p = sample()
	expect(p.jump and p.switch, "jump and switch edges")
	key(KEY_SPACE, true, true)
	key(KEY_Q)
	expect(neutral(), "repeat suppression")
	key(KEY_SPACE, false)
	key(KEY_SPACE)
	key(KEY_SPACE, false)
	expect(sample().jump and neutral(), "short tap between samples")
	for code in [KEY_J, KEY_K, KEY_L, KEY_I, KEY_U, KEY_E]:
		key(code)
		key(code, false)
	for name in ["pass", "shot", "cross", "long", "through", "knock"]:
		p = sample()
		expect(p.action == name and p.power > 0.0, "key " + name)
	expect(neutral(), "queue drained")
	key(KEY_K)
	expect(sample(0.375).action == "" and is_equal_approx(pad.charge, 0.5), "charge held")
	key(KEY_K, false)
	p = sample()
	expect(p.action == "shot" and is_equal_approx(p.power, 0.65) and pad.charge == 0.0, "charge release")
	key(KEY_U)
	sample(1.0)
	expect(pad.charge == 1.0, "charge capped")
	key(KEY_U, false)
	expect(sample().power == 1.0 and neutral(), "max strength")
	key(KEY_ESCAPE)
	key(KEY_BACKSPACE)
	expect(pad.consume_pause() and not pad.consume_pause(), "pause")
	expect(pad.consume_back() and not pad.consume_back(), "back")
	key(KEY_SHIFT)
	key(KEY_W)
	key(KEY_J)
	sample(0.2)
	key(KEY_E)
	key(KEY_SPACE)
	root.focus_exited.emit()
	key(KEY_J, false)
	expect(neutral() and pad.charge == 0.0, "focus clears movement, edges and charge")

	axis(JOY_AXIS_LEFT_X, 0.10)
	expect(neutral(), "drift ignored")
	axis(JOY_AXIS_LEFT_X, 0.15)
	axis(JOY_AXIS_LEFT_Y, -0.15)
	p = sample()
	expect(p.x > 0.0 and is_equal_approx(p.x, -p.z), "radial diagonal crosses threshold")
	axis(JOY_AXIS_LEFT_Y, 0.0)
	axis(JOY_AXIS_LEFT_X, 0.59)
	expect(is_equal_approx(sample().x, 0.5), "stick midpoint preserved")
	axis(JOY_AXIS_LEFT_Y, -1.0)
	p = sample()
	expect(p.z < 0 and is_equal_approx(Vector2(p.x, p.z).length(), 1.0), "stick magnitude capped")
	axis(JOY_AXIS_LEFT_X, 0.12)
	axis(JOY_AXIS_LEFT_Y, 0.10)
	expect(neutral(), "radial dead zone")
	button(JOY_BUTTON_DPAD_DOWN)
	expect(sample().z == 1.0, "dpad")
	button(JOY_BUTTON_DPAD_DOWN, false)
	axis(JOY_AXIS_TRIGGER_LEFT, 0.70)
	axis(JOY_AXIS_TRIGGER_RIGHT, 0.92)
	p = sample()
	expect(p.jump and p.sprint, "trigger press")
	axis(JOY_AXIS_TRIGGER_LEFT, 0.43)
	axis(JOY_AXIS_TRIGGER_LEFT, 0.65)
	axis(JOY_AXIS_TRIGGER_RIGHT, 0.48)
	p = sample()
	expect(not p.jump and p.sprint, "trigger hysteresis")
	axis(JOY_AXIS_TRIGGER_LEFT, 0.20)
	axis(JOY_AXIS_TRIGGER_RIGHT, 0.1)
	axis(JOY_AXIS_TRIGGER_LEFT, 0.72)
	expect(sample().jump and neutral(), "trigger rearmed")
	button(JOY_BUTTON_RIGHT_SHOULDER)
	expect(sample().sprint, "sprint button")
	button(JOY_BUTTON_RIGHT_SHOULDER, false)
	for code in [JOY_BUTTON_A, JOY_BUTTON_B, JOY_BUTTON_X, JOY_BUTTON_Y, JOY_BUTTON_RIGHT_STICK]:
		button(code)
		button(code, false)
	for name in ["pass", "shot", "cross", "through", "knock"]:
		expect(sample().action == name, "joy " + name)
	button(JOY_BUTTON_LEFT_SHOULDER)
	button(JOY_BUTTON_X)
	button(JOY_BUTTON_LEFT_SHOULDER, false)
	button(JOY_BUTTON_X, false)
	p = sample()
	expect(p.action == "long" and not p.switch, "chord survives modifier release")
	button(JOY_BUTTON_LEFT_SHOULDER)
	button(JOY_BUTTON_LEFT_SHOULDER, false)
	expect(sample().switch and neutral(), "single shoulder tap")
	button(JOY_BUTTON_START)
	button(JOY_BUTTON_BACK)
	expect(pad.consume_pause() and pad.consume_back(), "joy menus")
	button(JOY_BUTTON_X)
	axis(JOY_AXIS_LEFT_X, 0.9)
	axis(JOY_AXIS_LEFT_Y, 0.08, 1)
	sample(0.25)
	expect(pad.charge > 0, "idle second pad ignored")
	button(JOY_BUTTON_A, true, 1)
	button(JOY_BUTTON_X, false, 0)
	button(JOY_BUTTON_A, false, 1)
	p = sample()
	expect(p.x == 0.0 and p.action == "pass" and neutral(), "pad switch cancels stale input")
	button(JOY_BUTTON_DPAD_RIGHT, true, 1)
	Input.joy_connection_changed.emit(1, false)
	expect(neutral(), "unplug")
	button(JOY_BUTTON_B)
	key(KEY_D)
	button(JOY_BUTTON_B, false)
	p = sample()
	expect(p.x == 1.0 and p.action == "", "keyboard takes over")
	pad.reset()
	key(KEY_K)
	sample(0.2)
	key(KEY_U)
	key(KEY_U, false)
	expect(sample().action == "" and pad.charge > 0, "overlap preserves the first kick")
	key(KEY_K, false)
	expect(sample().action == "shot" and neutral(), "overlap cannot fire an extra kick")
	key(KEY_D)
	key(KEY_ESCAPE)
	key(KEY_BACKSPACE)
	pad.reset()
	expect(neutral() and not pad.consume_pause() and not pad.consume_back(), "reset clears menus")
	button(JOY_BUTTON_LEFT_SHOULDER)
	button(JOY_BUTTON_X)
	button(JOY_BUTTON_X, false)
	button(JOY_BUTTON_LEFT_SHOULDER, false)
	p = sample()
	expect(p.action == "long" and not p.switch, "chord released in the other order")
	key(KEY_K)
	sample(-0.25)
	sample(NAN)
	expect(pad.charge == 0.0, "invalid time does not poison power")
	_check_walk()
	_check_edges()
	_check_interruptions()
	print("LIVE INPUT %d checks, %d failures" % [checks, failures])
	quit(1 if failures else 0)

func _check_walk() -> void:
	pad.reset()
	axis(JOY_AXIS_LEFT_X, 0.175)
	expect(neutral(), "resting stick stays idle")
	axis(JOY_AXIS_LEFT_X, 0.181)
	var slow: float = sample().x
	expect(slow > 0.12 and slow < 0.13, "walk clears host dead zone")
	axis(JOY_AXIS_LEFT_X, 0.175)
	expect(is_equal_approx(sample().x, Controls.WALK_MIN), "walk survives jitter")
	axis(JOY_AXIS_LEFT_X, 0.159)
	axis(JOY_AXIS_LEFT_X, 0.179)
	expect(neutral(), "noise after release cannot restart motion")
	var last := 0.0
	var monotone := true
	var fine := 0.0
	var fast := 0.0
	for i in range(19, 101):
		axis(JOY_AXIS_LEFT_X, i / 100.0)
		var x: float = sample().x
		monotone = monotone and x > last and x <= 1.0
		if i == 20:
			fine = x - last
		if i == 100:
			fast = x - last
		last = x
	expect(monotone and last == 1.0, "continuous increasing speed to full tilt")
	expect(fine > 0.0 and fine < fast, "smaller low-speed increments")
	axis(JOY_AXIS_LEFT_X, -1.0)
	expect(sample().x == -1.0, "stick reversal has no frame lag")
	axis(JOY_AXIS_LEFT_X, -0.17, 1)
	expect(sample().x == -1.0, "resting second pad does not inherit active threshold")

func _check_edges() -> void:
	pad.reset()
	key(KEY_A)
	key(KEY_A, false)
	expect(sample().x == -1.0 and neutral(), "sub-frame movement tap once")
	button(JOY_BUTTON_DPAD_UP)
	button(JOY_BUTTON_DPAD_UP, false)
	expect(sample().z == -1.0 and neutral(), "sub-frame dpad tap once")
	key(KEY_A)
	expect(sample().x == -1.0, "move left")
	key(KEY_A, false)
	key(KEY_D)
	expect(sample().x == 1.0, "keyboard reversal instant")
	key(KEY_D, false)
	key(KEY_K)
	sample(0.375)
	key(KEY_W)
	key(KEY_SHIFT)
	key(KEY_K, false)
	key(KEY_SHIFT, false)
	key(KEY_W, false)
	key(KEY_S)
	var p := sample()
	expect(p.action == "shot" and is_equal_approx(p.power, 0.65) and p.sprint and p.z == -1.0,
			"release latches direction and sprint after charge")
	expect(p.size() == 7 and p.has_all(["x","z","jump","switch","sprint","action","power"]),
			"no internal fields sent to CLI")
	p = sample()
	expect(p.z == 1.0 and not p.sprint and p.action == "", "movement restored on next tick")
	key(KEY_S, false)
	key(KEY_J)
	key(KEY_J, false)
	key(KEY_A)
	key(KEY_E)
	key(KEY_E, false)
	key(KEY_A, false)
	key(KEY_D)
	key(KEY_U)
	key(KEY_U, false)
	key(KEY_D, false)
	p = sample()
	expect(p.action == "pass" and p.x == 0.0 and p.z == 0.0, "neutral tap retains automatic aim")
	p = sample()
	expect(p.action == "knock" and p.x == -1.0, "knock snapshots direction on press")
	p = sample()
	expect(p.action == "through" and p.x == 1.0 and neutral(), "queued taps keep individual aims")
	axis(JOY_AXIS_LEFT_X, -0.59)
	button(JOY_BUTTON_X)
	button(JOY_BUTTON_X, false)
	axis(JOY_AXIS_LEFT_X, 0.80)
	p = sample()
	expect(p.action == "cross" and is_equal_approx(p.x, -0.5) and sample().x > 0.5,
			"stick release keeps magnitude and heading")

func _check_interruptions() -> void:
	pad.reset()
	key(KEY_W)
	key(KEY_J)
	key(KEY_J, false)
	key(KEY_ESCAPE)
	expect(pad.consume_pause(), "pause during queued action")
	pad.reset() # live_match resets on pause and resume
	expect(neutral(), "resume does not play pre-pause kick")
	button(JOY_BUTTON_B)
	axis(JOY_AXIS_LEFT_X, 0.77)
	sample(0.3)
	button(JOY_BUTTON_B, false)
	button(JOY_BUTTON_LEFT_SHOULDER)
	Input.joy_connection_changed.emit(0, false)
	button(JOY_BUTTON_LEFT_SHOULDER, false)
	expect(neutral() and pad.charge == 0.0, "unplug discards queued shot and shoulder chord")
	axis(JOY_AXIS_LEFT_X, 0.17)
	expect(neutral(), "fresh pad starts below activation threshold")
	key(KEY_D)
	key(KEY_D, false)
	root.focus_exited.emit()
	expect(neutral(), "focus loss clears direction tap")
