extends RefCounted
## Feed events from _input, then sample exactly once per simulation command.
## Charges use simulation time. A tap between two samples still produces a kick.

const KEYBOARD_HELP := "WASD / 方向鍵 移動　Shift 加速　J 傳球　K 射門　L 傳中　I 長傳　U 直塞　E 趟球　Space 起跳　Z / C 頭球瞄左右　V / X 瞄高低　Q 切人　Esc 暫停　Backspace 返回"
const PAD_HELP := "左搖桿 / 十字鍵 移動　RT / RB 加速　A 傳球　B 射門　X 傳中　LB+X 長傳　Y 直塞　RS 按下趟球　LT 起跳　右搖桿 頭球瞄準　LB 切人　Start 暫停　Back 返回"
const CHARGE_HELP := "按住球路鍵蓄力，放開時鎖定出球方向。"
const DEAD_ZONE := 0.18
const STICK_RELEASE := 0.16
# The Rust host treats magnitudes <= 0.12 as automatic direction.
const WALK_MIN := 0.125
const CHARGE_SECONDS := 0.75
const KEYBOARD := -1
const DIRECTIONS := [KEY_W, KEY_A, KEY_S, KEY_D, KEY_LEFT, KEY_UP, KEY_RIGHT, KEY_DOWN]
# Header target, held while a shot is released. Kept apart from the run.
const AIMS := {KEY_Z: Vector2(-1, 0), KEY_C: Vector2(1, 0), KEY_V: Vector2(0, 1), KEY_X: Vector2(0, -1)}
const AIM_DEAD := 0.35
const KICKS := {KEY_J: "pass", KEY_K: "shot", KEY_L: "cross", KEY_I: "long", KEY_U: "through"}
const PAD_KEYS := {
	JOY_BUTTON_A: KEY_J, JOY_BUTTON_B: KEY_K, JOY_BUTTON_X: KEY_L, JOY_BUTTON_Y: KEY_U,
	JOY_BUTTON_RIGHT_STICK: KEY_E, JOY_BUTTON_RIGHT_SHOULDER: KEY_SHIFT,
	JOY_BUTTON_LEFT_SHOULDER: KEY_Q, JOY_BUTTON_START: KEY_ESCAPE, JOY_BUTTON_BACK: KEY_BACKSPACE,
	JOY_BUTTON_DPAD_LEFT: KEY_LEFT, JOY_BUTTON_DPAD_RIGHT: KEY_RIGHT,
	JOY_BUTTON_DPAD_UP: KEY_UP, JOY_BUTTON_DPAD_DOWN: KEY_DOWN,
}

var charge := 0.0
var _device := KEYBOARD
var _held := {}
var _stick := Vector2.ZERO
var _sticks := {}
var _aim_stick := Vector2.ZERO
var _tap := Vector2.ZERO
var _rt := false
var _lt := false
var _lb_chord := false
var _charging := 0
var _kind := ""
var _pause := false
var _back := false
var _jump := false
var _switch := false
var _actions: Array[Dictionary] = []
var _watching_focus := false

func _init() -> void:
	Input.joy_connection_changed.connect(_connection)
	_watch_focus()

func _watch_focus() -> void:
	var tree := Engine.get_main_loop() as SceneTree
	if tree != null and tree.root != null:
		tree.root.focus_exited.connect(reset)
		_watching_focus = true

func _connection(device: int, connected: bool) -> void:
	if not connected:
		_sticks.erase(device)
		if device == _device:
			reset()

func reset() -> void:
	_device = KEYBOARD
	_held.clear()
	_sticks.clear()
	_stick = Vector2.ZERO
	_aim_stick = Vector2.ZERO
	_tap = Vector2.ZERO
	_rt = false
	_lt = false
	_lb_chord = false
	_charging = 0
	_kind = ""
	charge = 0.0
	_pause = false
	_back = false
	_jump = false
	_switch = false
	_actions.clear()

func _select(device: int) -> void:
	if _device != device:
		reset()
		_device = device

func feed(event: InputEvent) -> void:
	# A SceneTree member can be constructed before the root window exists.
	if not _watching_focus:
		_watch_focus()
	if event.is_canceled():
		reset()
	elif event is InputEventKey:
		if event.echo:
			return
		var key: int = event.keycode if event.keycode != KEY_NONE else event.physical_keycode
		if not KICKS.has(key) and not AIMS.has(key) and key not in DIRECTIONS and key not in [
				KEY_SHIFT, KEY_E, KEY_SPACE, KEY_Q, KEY_ESCAPE, KEY_BACKSPACE]:
			return
		if event.pressed:
			_select(KEYBOARD)
		if _device == KEYBOARD:
			_button(key, event.pressed)
	elif event is InputEventJoypadButton and PAD_KEYS.has(event.button_index):
		if event.pressed:
			_select(event.device)
		if event.device == _device:
			_button(PAD_KEYS[event.button_index], event.pressed)
	elif event is InputEventJoypadMotion:
		_motion(event)

func _motion(event: InputEventJoypadMotion) -> void:
	var axis := event.axis
	var value := event.axis_value
	if not is_finite(value):
		return
	if axis == JOY_AXIS_LEFT_X or axis == JOY_AXIS_LEFT_Y:
		# Both components may be below the threshold on a diagonal. Keep
		# each pad's raw vector separate until it leaves the radial dead zone.
		var stick: Vector2 = _sticks.get(event.device, Vector2.ZERO)
		stick[0 if axis == JOY_AXIS_LEFT_X else 1] = clampf(value, -1.0, 1.0)
		var moving := event.device == _device and _stick != Vector2.ZERO
		var threshold := STICK_RELEASE if moving else DEAD_ZONE
		var radius := stick.length()
		if radius > threshold:
			_select(event.device)
		_sticks[event.device] = stick
		if event.device == _device:
			# Hysteresis remains local to the active pad. The curved response
			# gives finer control at walking pace and still reaches full speed.
			var t := clampf((radius - DEAD_ZONE) / (1.0 - DEAD_ZONE), 0.0, 1.0)
			var extent := WALK_MIN + t * (0.625 + 0.25 * t)
			_stick = stick.normalized() * extent if radius > threshold else Vector2.ZERO
	elif axis == JOY_AXIS_RIGHT_X or axis == JOY_AXIS_RIGHT_Y:
		# Never takes over the active device: resting thumbs drift.
		if event.device == _device:
			_aim_stick[0 if axis == JOY_AXIS_RIGHT_X else 1] = clampf(value, -1.0, 1.0)
	elif axis == JOY_AXIS_TRIGGER_LEFT or axis == JOY_AXIS_TRIGGER_RIGHT:
		# Separate press and release thresholds reject chatter on analog triggers.
		if value >= 0.55:
			_select(event.device)
		if event.device != _device:
			return
		if axis == JOY_AXIS_TRIGGER_LEFT:
			var down := value >= (0.35 if _lt else 0.55)
			if down and not _lt:
				_jump = true
			_lt = down
		else:
			_rt = value >= (0.35 if _rt else 0.55)

func _button(key: int, down: bool) -> void:
	if _held.has(key) == down:
		return
	if not down:
		_held.erase(key)
		if key == _charging:
			_queue_action(_kind, lerpf(0.30, 1.0, charge))
			_charging = 0
			_kind = ""
			charge = 0.0
		elif key == KEY_Q and _device != KEYBOARD:
			# Decide on release so an LB+X pass never switches the player.
			if not _lb_chord:
				_switch = true
			_lb_chord = false
		return
	_held[key] = true
	if key in DIRECTIONS:
		# A very short keyboard or D-pad tap can fit between two 30 Hz
		# requests. Retain it for one command, never smoothing reversals.
		_tap = _digital()
		return
	if KICKS.has(key):
		var long_pass := _device != KEYBOARD and key == KEY_L and _held.has(KEY_Q)
		if long_pass:
			_lb_chord = true
		if _charging == 0:
			_charging = key
			_kind = "long" if long_pass else KICKS[key]
		return
	match key:
		KEY_E: _queue_action("knock", 1.0)
		KEY_Q:
			if _device == KEYBOARD:
				_switch = true
		KEY_SPACE: _jump = true
		KEY_ESCAPE: _pause = true
		KEY_BACKSPACE: _back = true

func consume_pause() -> bool:
	var result := _pause
	_pause = false
	return result

func consume_back() -> bool:
	var result := _back
	_back = false
	return result

func _digital() -> Vector2:
	var x := int(_held.has(KEY_D) or _held.has(KEY_RIGHT)) - int(_held.has(KEY_A) or _held.has(KEY_LEFT))
	var z := int(_held.has(KEY_S) or _held.has(KEY_DOWN)) - int(_held.has(KEY_W) or _held.has(KEY_UP))
	return Vector2(x, z).normalized()

func _direction() -> Vector2:
	var digital := _digital()
	if digital != Vector2.ZERO:
		return digital
	return _tap if _tap != Vector2.ZERO else _stick

func _aim() -> Vector2:
	var aim := Vector2.ZERO
	for key in AIMS:
		if _held.has(key):
			aim += AIMS[key]
	if aim == Vector2.ZERO and _aim_stick.length() > AIM_DEAD:
		# Pushing the stick up aims high.
		aim = Vector2(_aim_stick.x, -_aim_stick.y)
	return aim

func _queue_action(kind: String, power: float) -> void:
	# Preserve aim on the actual release edge, including deliberately neutral
	# aim. Movement can change again before the host asks for the next command.
	_actions.append({"action": kind, "power": power, "direction": _direction(),
			"sprint": _rt or _held.has(KEY_SHIFT), "aim": _aim() if kind == "shot" else Vector2.ZERO})
	_tap = Vector2.ZERO

func sample(delta: float) -> Dictionary:
	if _charging != 0 and is_finite(delta):
		charge = minf(1.0, charge + maxf(delta, 0.0) / CHARGE_SECONDS)
	var kick: Dictionary = {} if _actions.is_empty() else _actions.pop_front()
	var direction: Vector2 = _direction() if kick.is_empty() else kick.direction
	var command := {
		"x": direction.x, "z": direction.y, "sprint": kick.get("sprint", _rt or _held.has(KEY_SHIFT)),
		"action": kick.get("action", ""), "jump": _jump, "switch": _switch,
		"power": kick.get("power", 0.0)
	}
	# Left out when neutral, so older hosts keep accepting the input.
	var aim: Vector2 = kick.get("aim", Vector2.ZERO)
	if aim != Vector2.ZERO:
		command["aim_x"] = aim.x
		command["aim_y"] = aim.y
	_jump = false
	_switch = false
	_tap = Vector2.ZERO
	return command
