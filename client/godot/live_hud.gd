extends CanvasLayer

# The simulator owns the clock, possession and score. Only announcement
# lifetimes use the client clock, and they stop while the menu is open.
signal resume_requested
signal restart_requested
signal home_requested
signal pause_requested

const UI = preload("res://ui.gd")
const INK = Color("#0d1621ee")
const SOFT_BLUE = Color("#96c7ff")
const AMBER = Color("#ffc15c")
const SHORTCUTS = [
	["移動", "WASD / 方向鍵", "左搖桿 / 十字鍵"],
	["加速", "Shift", "RT / RB"],
	["趟球", "E", "按右搖桿"],
	["跳躍", "Space", "LT"],
	["切換球員", "Q", "LB"],
	["暫停", "Esc", "Start"],
	["傳球", "J", "A"],
	["射門", "K", "B"],
	["頭球瞄準", "Z C ／ V X", "右搖桿"],
	["傳中", "L", "X"],
	["長傳", "I", "LB + X"],
	["直塞", "U", "Y"],
	["回首頁", "Backspace", "Back"],
]
const NEWS = {
	"kickoff": "開球", "halftime": "下半場", "offside": "越位",
	"corner": "角球", "free_kick": "自由球", "penalty": "十二碼",
	"yellow": "黃牌", "red": "紅牌", "header": "頭球", "punch": "擊球解圍",
	"parry": "撲擋", "catch": "接穩", "cross": "傳中", "injury": "受傷",
}

# Point toward a distant receiver during a pan. Its number is the same
# one shown in the stamina strip, including on a manual switch.
class EdgePin extends Control:
	var toward := Vector2.RIGHT

	func _draw():
		var normal := toward.orthogonal()
		draw_circle(Vector2.ZERO, 16.0, INK)
		draw_arc(Vector2.ZERO, 15.0, 0.0, TAU, 36, UI.LIME, 2.0, true)
		draw_colored_polygon(PackedVector2Array([
			toward * 26.0, toward * 18.0 + normal * 6.0, toward * 18.0 - normal * 6.0,
		]), UI.LIME)

var pin := EdgePin.new()
var pin_number: Label
var pad_hints := false
var tip := ""
var strip: Control
var clock: Label
var score: Label
var selected: Label
var possession: Label
var stamina: ColorRect
var charge_fill: ColorRect
var charge_box: Panel
var direction: Label
var notice: Panel
var headline: Label
var notice_time := 0.0
var goal_flash := false
var last_tick := -1
var progress: ColorRect
var modal: ColorRect
var mode := ""
var result := ""
var scoreline := ""
var hint: Label
var drill: Panel
var drill_text: Label
var contact_strip: Panel
var touch_labels: Array[Label] = []
var speed_labels: Array[Label] = []
var touches: Array[Dictionary] = []
var practice_text := ""
var scramble_at := -1
var plan: Panel
var plan_lines: Array[Label] = []
var lead_line: Label
var plan_wanted := false
var last_header := ""
var runners := ["", ""]
const SERVE_DELAYS := ["立刻", "0.35 秒後", "0.7 秒後"]
const SERVE_FLIGHTS := ["低平快球", "半高球", "內弧", "外弧", "高吊", "倒三角"]
const SERVE_AREAS := ["近柱", "中路", "遠柱"]
const FINISH_TIMES := ["提早", "照常", "延後"]
const FINISH_GOALS := ["照常處理", "近柱低", "近柱高", "遠柱低", "遠柱高", "頂給隊友"]
const LEADS := ["照內建打法", "向前慢帶", "向前衝刺", "左前慢帶", "左前衝刺", "右前慢帶", "右前衝刺",
	"向左慢帶", "向左衝刺", "向右慢帶", "向右衝刺", "回頭慢帶", "回頭衝刺"]
const PAIR_TROUBLE := {
	"the model file is missing": "找不到模型檔", "the model file is damaged": "模型檔損壞",
	"not a model file": "不是模型檔", "too many late or broken answers": "模型反應太慢或輸出異常",
	"needs 11 players a side and --composure": "目前的比賽設定不支援",
}
const TOUCH_NAMES := {
	"cross": "傳中", "header": "頭球", "shot": "射門", "block": "擋球",
	"chest": "胸停", "thigh": "腿停", "catch": "摘球", "parry": "撲擋",
	"punch": "擊出", "trap": "停球", "long": "長傳", "pass": "傳球",
}

func _ready() -> void:
	layer = 10
	process_mode = Node.PROCESS_MODE_ALWAYS
	strip = Control.new()
	strip.mouse_filter = Control.MOUSE_FILTER_IGNORE
	strip.theme = UI.theme()
	add_child(strip)
	strip.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	drill = _panel(strip, Rect2(324, 20, 632, 40), INK)
	drill_text = _text(drill, "", Rect2(0, 0, 632, 40), 15, UI.LIME)
	drill.hide()
	contact_strip = _panel(strip, Rect2(274, 638, 490, 60), INK)
	for i in 3:
		var x := 4 + 162 * i
		touch_labels.append(_text(contact_strip, "", Rect2(x, 4, 158, 24), 15))
		speed_labels.append(_text(contact_strip, "", Rect2(x, 29, 158, 24), 14))
	contact_strip.hide()
	var board := _panel(strip, Rect2(24, 20, 282, 40), INK)
	progress = _bar(board, Rect2(8, 38, 0, 2), UI.LIME)
	clock = _text(board, "", Rect2(0, 0, 80, 40), 18, UI.LIME)
	_bar(board, Rect2(80, 8, 4, 24), UI.TEAM[0])
	_text(board, "藍隊", Rect2(84, 0, 56, 40), 16)
	score = _text(board, "", Rect2(140, 0, 66, 40), 20)
	_text(board, "紅隊", Rect2(206, 0, 56, 40), 16)
	_bar(board, Rect2(262, 8, 4, 24), UI.TEAM[1])
	notice = _panel(strip, Rect2(24, 65, 170, 29), UI.LIME)
	headline = _text(notice, "", Rect2(0, 0, 170, 29), 14, UI.DARK)
	notice.hide()
	var pause := Button.new()
	pause.text = "暫停  Esc"
	UI.dress(pause, INK, UI.RAISED, 8)
	pause.position = Vector2(1140, 20)
	pause.size = Vector2(116, 36)
	pause.pressed.connect(pause_requested.emit)
	strip.add_child(pause)

	var player := _panel(strip, Rect2(24, 638, 230, 60), INK)
	_bar(player, Rect2(0, 10, 4, 40), UI.TEAM[0])
	selected = _text(player, "", Rect2(10, 3, 106, 34), 17, SOFT_BLUE)
	possession = _text(player, "", Rect2(120, 4, 102, 32), 14)
	_bar(player, Rect2(16, 40, 198, 5), UI.RAISED)
	stamina = _bar(player, Rect2(16, 40, 198, 5), UI.LIME)
	charge_box = _panel(strip, Rect2(24, 595, 230, 38), INK)
	_text(charge_box, "蓄力", Rect2(8, 0, 46, 38), 14)
	_bar(charge_box, Rect2(60, 16, 154, 6), UI.RAISED)
	charge_fill = _bar(charge_box, Rect2(60, 16, 0, 6), AMBER)
	charge_box.hide()
	var help := _panel(strip, Rect2(784, 658, 472, 40), INK)
	direction = _text(help, "", Rect2(0, 0, 92, 40), 15, UI.LIME)
	hint = _text(help, "", Rect2(92, 0, 368, 40), 14)
	pin.mouse_filter = Control.MOUSE_FILTER_IGNORE
	strip.add_child(pin)
	pin_number = _text(pin, "", Rect2(-14, -13, 28, 26), 14, UI.LIME)
	pin.hide()
	plan = _panel(strip, Rect2(956, 66, 300, 118), INK)
	for i in 4:
		plan_lines.append(_text(plan, "", Rect2(10, 5 + 27 * i, 280, 27), 14, AMBER if i == 0 else UI.PAPER))
	plan.hide()
	var lead := _panel(strip, Rect2(956, 66, 300, 34), INK)
	lead_line = _text(lead, "", Rect2(10, 3, 280, 27), 14, UI.PAPER)
	lead.hide()
	_update_hints()
	Input.joy_connection_changed.connect(_update_hints.unbind(2))
	modal = ColorRect.new()
	modal.color = Color("#06101aa6")
	modal.theme = UI.theme()
	add_child(modal)
	modal.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	modal.hide()

func toggle_plan() -> bool:
	plan_wanted = not plan_wanted
	return plan_wanted

func _who(index: int, n: int) -> String:
	return "%s %d 號" % ["藍" if index < n else "紅", 1 + index % n]

# What the trained winger and runner decided. Trouble is always shown.
func _plan(state: Dictionary) -> void:
	var pair = state.get("pair")
	plan.visible = pair != null and (plan_wanted or not pair.on)
	if int(state.tick) == 0:
		last_header = ""
	for hit in state.get("contacts", []):
		if hit.action == "header":
			last_header = _who(int(hit.player), int(state.pitch.n))
	if not plan.visible:
		return
	plan.size.y = 118 if pair.on else 64
	for i in 4:
		plan_lines[i].visible = pair.on or i < 2
	if not pair.on:
		plan_lines[0].text = "AI 傳中已停用，改用內建打法"
		plan_lines[1].text = PAIR_TROUBLE.get(pair.reason, "模型檔版本不符，請重新匯出")
		return
	var n := int(state.pitch.n)
	var said = pair.last
	plan_lines[0].text = "AI 傳中    F3 隱藏"
	plan_lines[1].text = "還沒有決策"
	if said != null:
		var k := int(said.choice)
		var what := ""
		if said.kind == "serve":
			what = "%s%s傳%s" % [SERVE_DELAYS[k / 36], SERVE_FLIGHTS[k / 6 % 6], SERVE_AREAS[k / 2 % 3]]
		else:
			what = "%s搶點，%s" % [FINISH_TIMES[k / 6], FINISH_GOALS[k % 6]]
		plan_lines[1].text = "%s  %s" % [_who(int(said.player), n), what]
	var runner := "無人執行" if pair.runner == null else _who(int(pair.runner), n) + (" 已起跳" if pair.airborne else " 執行中")
	plan_lines[2].text = runner + ("" if pair.landing == null else "    落點 %.1f 秒後" % pair.landing[2])
	plan_lines[3].text = "最近頭球  " + (last_header if last_header != "" else "無")

# Which way the trained carrier leads the ball, seen from its own team.
func _lead(state: Dictionary) -> void:
	var dribble = state.get("dribble")
	lead_line.get_parent().visible = dribble != null and (plan_wanted or not dribble.on)
	if dribble == null:
		return
	lead_line.get_parent().position.y = 66 + (plan.size.y + 6 if plan.visible else 0.)
	if not dribble.on:
		lead_line.text = "AI 盤帶已停用：" + PAIR_TROUBLE.get(dribble.reason, "模型檔版本不符")
	elif dribble.last == null:
		lead_line.text = "AI 盤帶  還沒有決策"
	else:
		lead_line.text = "AI 盤帶  %s  %s" % [_who(int(dribble.last.player), int(state.pitch.n)), LEADS[int(dribble.last.choice)]]

func practice(wing: String) -> void:
	drill.visible = not wing.is_empty()
	var side := "右路" if wing == "right" else "左路"
	practice_text = side + "    斜前近柱    橫向蓄力遠柱    後拉倒三角    R / 按左搖桿重試    Tab 換邊"

	drill_text.text = practice_text
	touches.clear()
	contact_strip.hide()
	scramble_at = -1

static func _kmh(velocity: Array) -> int:
	return roundi(Vector3(velocity[0], velocity[1], velocity[2]).length() * 3.6)

func _feedback(state: Dictionary, tick: int) -> void:
	var n := int(state.pitch.n)
	if not touches.is_empty() and tick - int(touches[-1].tick) > 480:
		touches.clear()
		contact_strip.hide()
	for hit in state.get("contacts", []):
		if not TOUCH_NAMES.has(hit.action):
			continue
		if hit.action == "cross":
			touches.clear()
		touches.append(hit)
		if touches.size() > 3:
			touches.pop_front()
		for i in 3:
			touch_labels[i].visible = i < touches.size()
			speed_labels[i].visible = i < touches.size()
			if i >= touches.size():
				continue
			var c := touches[i]
			var id := int(c.player)
			var side := "藍" if id < n else "紅"
			touch_labels[i].text = "%s %d   %s" % [side, 1 + id % n, TOUCH_NAMES[c.action]]
			touch_labels[i].add_theme_color_override("font_color", SOFT_BLUE if id < n else Color("#ffab91"))
			speed_labels[i].text = "%d → %d km/h" % [_kmh(c.before), _kmh(c.after)]
		contact_strip.show()
	# Keep the first observed reaction of each side, even when the other
	# side appears later in a second snapshot of the same rebound.
	for read in state.get("pursuits", []):
		var origin := int(read.tick) - int(read.reaction_ticks)
		if origin != scramble_at:
			scramble_at = origin
			runners = ["", ""]
		for team in 2:
			var run = read.runners[team]
			if run != null and runners[team].is_empty():
				runners[team] = "%s %d 號  %d ms" % ["藍" if team == 0 else "紅",
					1 + int(run.player) % n, roundi(read.reaction_ticks * 1000. / 120.)]
	if scramble_at >= 0 and tick - scramble_at < 300:
		drill_text.text = "二點球反應    %s     %s     R 重試" % runners
	else:
		drill_text.text = practice_text

func _update_hints() -> void:
	pad_hints = not Input.get_connected_joypads().is_empty()
	match tip:
		"cross":
			hint.text = "瞄準禁區    按住 X 蓄力，放開傳中" if pad_hints else "瞄準禁區    按住 L 蓄力，放開傳中"
		"header":
			hint.text = "LT 起跳    B 頭球攻門    A 擺渡" if pad_hints else "Space 起跳    K 頭球攻門    J 擺渡"
		_:
			hint.text = "A 傳球    B 射門    X 傳中    LT 跳躍    LB 切人" if pad_hints else "J 傳球    K 射門    L 傳中    Space 跳躍    Q 切人"

func _player_guide(state: Dictionary, index: int) -> void:
	var show_pin := false
	var frame: Dictionary = state.frame
	var players: Array = frame.get("players", [])
	var next_tip := ""
	if index >= 0 and index < players.size():
		var points: Array = players[index].points
		var pos := Vector3(points[2][0], points[2][1], points[2][2])
		var camera := get_viewport().get_camera_3d()
		if camera != null:
			var viewport := get_viewport().get_visible_rect().size
			var delta := camera.unproject_position(pos) - viewport * 0.5
			# Reserve room for the scoreboard, action hints and the charge bar.
			var edge := delta.abs() / viewport
			if edge.x > 0.47 or edge.y > 0.42:
				var limit := viewport * Vector2(0.46, 0.29)
				var ratio := maxf(absf(delta.x)/limit.x, absf(delta.y)/limit.y)
				pin.position = viewport * 0.5 + delta / ratio
				pin.toward = delta.normalized()
				pin_number.text = str(index+1)
				show_pin = true
				pin.queue_redraw()
		var ball: Array = frame.ball
		if frame.get("owner") == index and absf(ball[0]) > state.pitch.x * 0.45 and ball[2]*state.attack_z > state.pitch.z * 0.28:
			next_tip = "cross"
		elif frame.get("owner") == null and ball[1] > 1.0 and Vector2(pos.x-ball[0], pos.z-ball[2]).length() < 12.0:
			next_tip = "header"
	pin.visible = show_pin
	if next_tip != tip:
		tip = next_tip
		_update_hints()

func _panel(parent: Control, rect: Rect2, color: Color) -> Panel:
	var item := Panel.new()
	item.add_theme_stylebox_override("panel", UI.plate(color, 8))
	item.position = rect.position
	item.size = rect.size
	item.mouse_filter = Control.MOUSE_FILTER_IGNORE
	parent.add_child(item)
	return item

func _bar(parent: Control, rect: Rect2, color: Color) -> ColorRect:
	var item := ColorRect.new()
	item.color = color
	item.position = rect.position
	item.size = rect.size
	item.mouse_filter = Control.MOUSE_FILTER_IGNORE
	parent.add_child(item)
	return item

func _text(parent: Control, value: String, rect: Rect2, size: int, ink := UI.PAPER) -> Label:
	var item := UI.words(value, size, ink)
	item.position = rect.position
	item.size = rect.size
	item.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	item.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	parent.add_child(item)
	return item

func _announce(event: Dictionary) -> void:
	var kind: String = event.get("kind", "")
	var goal := kind == "goal"
	if not goal and (goal_flash or not NEWS.has(kind)):
		return
	var team := int(event.get("team", 0))
	var side: String = "" if kind == "halftime" or team not in [0, 1] else UI.SIDE[team] + "   "
	var title: String = NEWS.get(kind, "")
	if goal:
		title = "頭球進球 +2" if int(event.get("points", 1)) == 2 else "進球"
	headline.text = side + title
	goal_flash = goal
	notice_time = 2.8 if goal else 1.4
	notice.modulate.a = 1.0
	notice.show()

func _process(delta: float) -> void:
	if notice_time > 0.0 and not modal.visible:
		notice_time = maxf(0.0, notice_time - delta)
		notice.modulate.a = minf(1.0, notice_time / 0.25)
		if notice_time == 0.0:
			notice.hide()
			goal_flash = false

func present(state: Dictionary, charge: float) -> void:
	var tick := int(state.tick)
	var elapsed := int(tick / 120.0)
	clock.text = UI.clock(elapsed)
	progress.size.x = 266.0 * clampf(elapsed / maxf(1.0, float(state.seconds)), 0.0, 1.0)
	var blue := int(state.score[0])
	var red := int(state.score[1])
	score.text = "%d – %d" % [blue, red]
	scoreline = "藍隊    %s    紅隊" % score.text
	result = "平手" if blue == red else ("藍隊勝利" if blue > red else "紅隊勝利")
	direction.text = "進攻 ↑" if state.attack_z < 0 else "進攻 ↓"
	var index := int(state.selected) if state.get("selected") != null else -1
	_player_guide(state, index)
	_plan(state)
	_lead(state)
	selected.text = "藍隊  %d 號" % (index + 1) if index >= 0 else "藍隊"
	var frame: Dictionary = state.frame
	var owner = frame.get("owner")
	var energy: float = frame.energy[index] if index >= 0 and index < frame.energy.size() else 0.0
	stamina.size.x = 198.0 * clampf(energy, 0.0, 1.0)
	stamina.color = AMBER if energy < 0.25 else UI.LIME
	if owner == null or owner < 0:
		possession.text = "無人持球"
	elif int(owner) == index:
		possession.text = "持球中"
	else:
		possession.text = "隊友持球" if int(owner) * 2 < frame.energy.size() else "對手持球"
	charge_box.visible = charge > 0.0
	charge_fill.size.x = 154.0 * clampf(charge, 0.0, 1.0)
	if tick < last_tick:
		notice_time = 0.0
		goal_flash = false
		notice.hide()
	if tick != last_tick:
		if drill.visible:
			_feedback(state, tick)
		for event in state.get("events", []):
			_announce(event)
	last_tick = tick
	if state.done:
		status("finished")

func _action(parent: HBoxContainer, caption: String, action: Callable, primary: bool) -> void:
	var button := UI.chip(caption, false)
	button.custom_minimum_size = Vector2(158, 42)
	if primary:
		UI.dress(button, UI.LIME, Color("#deff86"), 8)
		for key in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color"]:
			button.add_theme_color_override(key, UI.DARK)
	button.focus_mode = Control.FOCUS_ALL
	var ring := UI.plate(Color.TRANSPARENT, 8)
	ring.set_border_width_all(2)
	ring.border_color = UI.PAPER
	button.add_theme_stylebox_override("focus", ring)
	button.pressed.connect(action)
	parent.add_child(button)
	if primary:
		button.grab_focus()

func _shortcuts(card: Panel) -> void:
	for column in 2:
		var x := 20 + 322 * column
		_bar(card, Rect2(x, 108, 314, 28), UI.RAISED)
		for j in 3:
			_text(card, ["操作", "鍵盤", "手把"][j], Rect2(x + [0, 82, 198][j], 108, [82, 116, 116][j], 28), 13, UI.SOFT)
		var rows := ceili(SHORTCUTS.size() / 2.0)
		for row in mini(rows, SHORTCUTS.size() - column * rows):
			var pair: Array = SHORTCUTS[column * rows + row]
			_text(card, pair[0], Rect2(x, 137 + row*32, 82, 32), 14, SOFT_BLUE)
			_text(card, pair[1], Rect2(x+82, 137 + row*32, 116, 32), 14)
			_text(card, pair[2], Rect2(x+198, 137 + row*32, 116, 32), 14)

func status(message: String) -> void:
	if message == mode:
		return
	if message == "loading":
		last_tick = -1
		notice_time = 0.0
		goal_flash = false
		notice.hide()
	mode = message
	for child in modal.get_children():
		modal.remove_child(child)
		child.queue_free()
	modal.visible = not message.is_empty()
	strip.visible = not modal.visible
	if not modal.visible:
		return
	var paused := mode in ["paused", "暫停", "比賽暫停"]
	var finished := mode == "finished"
	var loading := mode == "loading"
	var height := 488 if paused else (146 if loading else 246)
	var card := _panel(modal, Rect2(302, (720-height)/2.0, 676, height), UI.PANEL)
	var title := "無法開始比賽"
	if paused:
		title = "暫停   ·   " + clock.text
	elif finished:
		title = "終場   ·   " + result
	elif loading:
		title = "正在準備比賽…"
	_text(card, title, Rect2(24, 20, 628, 34), 20, UI.LIME)
	if paused or finished:
		_text(card, scoreline, Rect2(24, 54, 628, 44), 28)
		if paused:
			_shortcuts(card)
			_text(card, "按住球路鍵蓄力，放開出球。不推方向，放開射門鍵時按住瞄準，球員會自己搶點。", Rect2(24, 372, 628, 28), 15, UI.SOFT)
		else:
			_text(card, "比賽時間   " + clock.text, Rect2(24, 105, 628, 36), 16, UI.SOFT)
	elif loading:
		_text(card, "正在連接本機模擬器", Rect2(24, 68, 628, 38), 16, UI.SOFT)
		return
	else:
		var reason := _text(card, message, Rect2(36, 58, 604, 98), 15)
		reason.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		reason.max_lines_visible = 4
		reason.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		reason.tooltip_text = message
	var actions := HBoxContainer.new()
	actions.position = Vector2(24, height-68)
	actions.size = Vector2(628, 42)
	actions.alignment = BoxContainer.ALIGNMENT_CENTER
	actions.add_theme_constant_override("separation", 12)
	card.add_child(actions)
	if paused:
		_action(actions, "繼續比賽", resume_requested.emit, true)
	_action(actions, "再踢一場" if finished else "重新開始", restart_requested.emit, not paused)
	_action(actions, "回首頁", home_requested.emit, false)
