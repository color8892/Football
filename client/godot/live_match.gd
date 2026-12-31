extends Node

# Only one command may be in flight. The host has no wall clock. The pipe
# is nonblocking: a slow reply may delay a frame but cannot freeze the UI.
const Pitch = preload("res://live_pitch.gd")
const Pad = preload("res://live_input.gd")
const HUD = preload("res://live_hud.gd")
const Library = preload("res://library.gd")
const STEP := 1.0 / 30.0
const MAX_REPLY := 262144
@export var wing := ""
var view := Pitch.new()
var hud := HUD.new()
var pad := Pad.new()
var state: Dictionary = {}
var child: Dictionary = {}
var pending := false
var buffer := PackedByteArray()
var deadline := 0
var elapsed := 0.0
var saved := ""
var size := 11
var seconds := 120
var seed_value := 0
var replay_dir := "target/played"
var pair_file := ""
var dribble_file := ""
var paused := false

func _ready() -> void:
	add_child(view)
	add_child(hud)
	hud.pause_requested.connect(set_pause.bind(true))
	hud.resume_requested.connect(set_pause.bind(false))
	hud.restart_requested.connect(start)
	hud.home_requested.connect(home)
	get_window().focus_exited.connect(set_pause.bind(true))
	DisplayServer.window_set_title("FootBall · 即時對戰")
	DisplayServer.mouse_set_mode(DisplayServer.MOUSE_MODE_VISIBLE)
	if not wing.is_empty():
		if OS.get_cmdline_user_args().has("--left"):
			wing = "left"
		seconds = 20
		DisplayServer.window_set_title("FootBall · 傳中練習")
	elif seed_value == 0:
		seed_value = randi_range(1, 999999)
	start()

func start() -> void:
	stop()
	state = {}
	paused = false
	elapsed = 0.
	pad.reset()
	hud.status("loading")
	var base := Library.root()
	var exe := base.path_join("target/release/football-cli")
	if not FileAccess.file_exists(exe):
		fail("找不到本機模擬器。請在專案目錄執行 make build。")
		return
	var args := PackedStringArray(["--live","--match",str(size),"--seconds",str(seconds),
		"--seed",str(seed_value),"--blue","wide","--red","balanced"])
	var flags := OS.get_cmdline_user_args()
	var aerial := Library.aerial()
	if Library.square_up() and aerial<=0:
		aerial = Library.AERIAL
	if aerial>0:
		# Implies --composure and everything below it.
		args.append_array(["--aerial-ai",str(aerial)])
		if Library.square_up():
			args.append("--square-up")
	elif flags.has("--composure") or Library.pair() or Library.dribble():
		args.append("--composure")
	elif flags.has("--realism-pass"):
		args.append("--realism-pass")
	elif flags.has("--match-tuning"):
		args.append("--match-tuning")
	elif flags.has("--contact-physics") or (not wing.is_empty() and not flags.has("--a115")):
		args.append("--contact-physics")
	if Library.pair():
		args.append_array(["--pair",pair_file if pair_file!="" else Library.pair_file()])
	if Library.dribble():
		args.append_array(["--dribble",dribble_file if dribble_file!="" else Library.dribble_file()])
	if not wing.is_empty():
		args.append_array(["--wing-start",wing])
	hud.practice(wing)
	if not replay_dir.is_empty():
		var folder := base.path_join(replay_dir)
		if DirAccess.make_dir_recursive_absolute(folder) != OK:
			fail("無法建立回放目錄")
			return
		saved = folder.path_join("live-%d-%d.json" % [Time.get_unix_time_from_system(),Time.get_ticks_usec()])
		args.append_array(["--replay", saved])
	child = OS.execute_with_pipe(exe, args, false)
	if child.is_empty():
		fail("無法啟動本機模擬器，請檢查執行權限。")
		return
	pending = true
	deadline = Time.get_ticks_msec()+10000

func stop() -> void:
	if not child.is_empty():
		# Closing both directions also releases a host waiting for more input.
		child.stdio.close()
		child.stderr.close()
		child = {}
	buffer.clear()
	pending = false

func _exit_tree() -> void:
	stop()

func fail(reason: String) -> void:
	stop()
	hud.status(reason)

func home() -> void:
	stop()
	get_tree().change_scene_to_file("res://home.tscn")

func set_pause(value: bool) -> void:
	if state.is_empty() or state.done or child.is_empty():
		return
	paused = value
	pad.reset()
	elapsed = 0.
	if not paused:
		deadline = Time.get_ticks_msec()+10000
	hud.status("paused" if paused else "")

func _input(event: InputEvent) -> void:
	if event is InputEventKey and event.pressed and not event.echo and event.keycode == KEY_F3:
		view.plan_shown = hud.toggle_plan()
		if not state.is_empty():
			view.plan(state)
		get_viewport().set_input_as_handled()
		return
	if not wing.is_empty() and event.is_pressed() and not event.is_echo():
		var swap: bool = event is InputEventKey and event.keycode == KEY_TAB
		var retry: bool = event is InputEventKey and event.keycode == KEY_R
		if event is InputEventJoypadButton and event.button_index == JOY_BUTTON_LEFT_STICK:
			retry = true
		if swap or retry:
			if swap:
				wing = "left" if wing == "right" else "right"
			start()
			get_viewport().set_input_as_handled()
			return
	pad.feed(event)
	if pad.consume_back():
		home()
		return
	if pad.consume_pause():
		set_pause(not paused)
		get_viewport().set_input_as_handled()

func _process(delta: float) -> void:
	if paused or child.is_empty():
		return
	if not state.is_empty():
		elapsed = minf(elapsed+delta, STEP*3.)
	if pending:
		_read_reply()
	if not pending and not child.is_empty() and elapsed >= STEP:
		elapsed -= STEP
		var command := pad.sample(STEP)
		# Let a player study the setup before the defence starts moving.
		if not wing.is_empty() and state.tick == 0 and pad.charge == 0.0 \
				and command.x == 0 and command.z == 0 and command.action == "" \
				and not command.jump and not command.switch:
			return
		child.stdio.store_line(JSON.stringify(command))
		child.stdio.flush()
		pending = true
		deadline = Time.get_ticks_msec()+10000
		_read_reply()

func _read_reply() -> void:
	var io: FileAccess = child.stdio
	# A full skeleton packet can span several OS pipe buffers.
	var until := Time.get_ticks_usec()+1800
	while Time.get_ticks_usec() < until:
		var part := io.get_buffer(65536)
		if part.is_empty():
			if Time.get_ticks_msec() > deadline or not OS.is_process_running(child.pid):
				var message: String = child.stderr.get_buffer(4096).get_string_from_utf8()
				fail(message if message != "" else "模擬器未回應，請重新開始。")
				return
			OS.delay_usec(50)
			continue
		buffer.append_array(part)
		if buffer.size() > MAX_REPLY:
			fail("比賽資料超過大小限制")
			return
		if buffer[-1] == 10:
			var reply = JSON.parse_string(buffer.get_string_from_utf8())
			buffer.clear()
			pending = false
			if not reply is Dictionary or not reply.has_all(["pitch","frame","selected","events","tick","done","ball_rotation"]):
				fail("模擬器回傳格式錯誤，請重新建置。")
				return
			if state.is_empty():
				view.setup(reply.pitch)
				hud.status("")
			elif int(reply.tick) != int(state.tick)+4:
				fail("比賽時間不連續")
				return
			state = reply
			view.present(state)
			hud.present(state,pad.charge)
			if state.done:
				stop()
			return
