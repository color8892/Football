extends Control

# The front page: every match on this computer, newest first, and a button to
# play a new one.

const UI=preload("res://ui.gd")
const Library=preload("res://library.gd")
const Card=preload("res://card.gd")
const FILTERS=["全部","AI 比賽","場景練習","有頭球進球","看過的"]

var items:Array=[]
var grid:GridContainer
var empty:Label
var find:LineEdit
var filter:=0
var tabs:Array=[]
var task:=-1
# A new match.
var sheet:Control
var picks:={"blue":"balanced","red":"press","blue_shape":433,"red_shape":433,"seconds":120}
var rows:={}
var go:Button
var note:Label
var job:=-1
var code:=0
var steps:Array=[]
var made:=""

func _ready():
	theme=UI.theme()
	DisplayServer.window_set_title("FootBall")
	DisplayServer.mouse_set_mode(DisplayServer.MOUSE_MODE_VISIBLE)
	var back:=ColorRect.new()
	back.color=UI.BACK
	back.set_anchors_preset(PRESET_FULL_RECT)
	add_child(back)
	var mark:=Panel.new()
	mark.add_theme_stylebox_override("panel",UI.plate(UI.LIME,8))
	mark.position=Vector2(28,16)
	mark.size=Vector2(38,28)
	add_child(mark)
	var arrow:=UI.Icon.new("play",18)
	arrow.color=UI.DARK
	arrow.position=Vector2(10,5)
	mark.add_child(arrow)
	var name:=UI.words("FootBall",22)
	name.position=Vector2(74,14)
	add_child(name)
	find=LineEdit.new()
	find.placeholder_text="搜尋"
	find.position=Vector2(315,11)
	find.size=Vector2(458,38)
	find.clear_button_enabled=true
	var field:=UI.plate(Color("#171e24"),19)
	field.border_color=Color("#38434d")
	field.set_border_width_all(1)
	field.content_margin_left=18
	field.content_margin_right=14
	find.add_theme_stylebox_override("normal",field)
	var lit:=field.duplicate()
	lit.border_color=UI.LIME
	find.add_theme_stylebox_override("focus",lit)
	find.text_changed.connect(func(_t): fill())
	add_child(find)
	var drill:=Button.new()
	drill.text="傳中練習"
	drill.tooltip_text="從邊路帶球，練習傳中與爭頂"
	UI.dress(drill,UI.RAISED,Color("#3a454f"),19,16)
	drill.position=Vector2(840,11)
	drill.size=Vector2(132,38)
	drill.pressed.connect(func():
		if job<0 and not sheet.visible:
			get_tree().change_scene_to_file("res://live_cross.tscn"))
	add_child(drill)
	var live:=Button.new()
	live.name="LiveMatch"
	live.text="即時對戰"
	live.tooltip_text="按 Enter 或手把 A 控制藍隊上場比賽"
	UI.dress(live,UI.LIME,Color("#d8ff66"),19,18)
	for state in ["font_color","font_hover_color","font_pressed_color","font_focus_color"]:
		live.add_theme_color_override(state,UI.DARK)
	live.position=Vector2(988,11)
	live.size=Vector2(132,38)
	live.pressed.connect(play_live)
	add_child(live)
	var fresh:=Button.new()
	fresh.text="＋ AI 比賽"
	UI.dress(fresh,UI.RAISED,Color("#3a454f"),19,14)
	for state in ["font_color","font_hover_color","font_pressed_color"]:
		fresh.add_theme_color_override(state,UI.PAPER)
	fresh.position=Vector2(1136,11)
	fresh.size=Vector2(116,38)
	fresh.pressed.connect(func(): sheet.visible=true)
	fresh.disabled=not FileAccess.file_exists("res://motion.bin")
	if fresh.disabled:
		fresh.tooltip_text="用 make motion 準備動作素材後即可生成及觀看回放。"
	add_child(fresh)
	var bar:=HBoxContainer.new()
	bar.position=Vector2(28,66)
	bar.add_theme_constant_override("separation",10)
	add_child(bar)
	for k in FILTERS.size():
		var b:=UI.chip(FILTERS[k],k==0)
		b.pressed.connect(choose.bind(k))
		bar.add_child(b)
		tabs.append(b)
	var aerial:=UI.chip("",false)
	aerial.name="AerialAI"
	aerial.position=Vector2(1092,66)
	aerial.size=Vector2(160,34)
	aerial.tooltip_text="用於即時對戰與傳中練習，兩隊都套用。球員更會搶點，J 回做會頂給指定隊友。"
	var show_aerial:=func():
		aerial.text="進階爭頂："+("開" if Library.aerial()>0 else "關")
		UI.light(aerial,Library.aerial()>0)
	aerial.pressed.connect(func():
		Library.picked=0 if Library.aerial()>0 else Library.AERIAL
		show_aerial.call())
	show_aerial.call()
	add_child(aerial)
	var square:=UI.chip("",false)
	square.name="SquareUp"
	square.position=Vector2(752,66)
	square.size=Vector2(160,34)
	square.tooltip_text="用於即時對戰與傳中練習，兩隊都套用。後衛會更早看出誰要頂球，並面向來球起跳。會一併開啟進階爭頂。"
	var show_square:=func():
		square.text="後衛搶球："+("開" if Library.square_up() else "關")
		UI.light(square,Library.square_up())
	square.pressed.connect(func():
		Library.squared=0 if Library.square_up() else 1
		if Library.square_up() and Library.aerial()<=0:
			Library.picked=Library.AERIAL
			show_aerial.call()
		show_square.call())
	show_square.call()
	add_child(square)
	# It builds on the aerial reads, so it goes off with them.
	aerial.pressed.connect(func():
		if Library.aerial()<=0:
			Library.squared=0
			show_square.call())
	var pair:=UI.chip("",false)
	pair.name="PairAI"
	pair.position=Vector2(922,66)
	pair.size=Vector2(160,34)
	var show_pair:=func():
		pair.text="AI 傳中："+("開" if Library.pair() else "關")
		UI.light(pair,Library.pair())
	pair.pressed.connect(func():
		Library.paired=0 if Library.pair() else 1
		show_pair.call())
	pair.tooltip_text="實驗功能，用於即時對戰與傳中練習。對手照訓練過的模型傳中與搶點。你傳中後放開按鍵，隊友也會照模型接應；一按鍵就由你控制。比賽中按 F3 看決策。"
	pair.disabled=not FileAccess.file_exists(Library.pair_file())
	if pair.disabled:
		Library.paired=0
		pair.tooltip_text="找不到模型。請先在專案目錄執行 make pair。"
	show_pair.call()
	add_child(pair)
	var dribble:=UI.chip("",false)
	dribble.name="DribbleAI"
	dribble.position=Vector2(582,66)
	dribble.size=Vector2(160,34)
	var show_dribble:=func():
		dribble.text="AI 盤帶："+("開" if Library.dribble() else "關")
		UI.light(dribble,Library.dribble())
	dribble.pressed.connect(func():
		Library.dribbling=0 if Library.dribble() else 1
		show_dribble.call())
	dribble.tooltip_text="實驗功能，用於即時對戰與傳中練習。對手在前場被逼近時，照訓練過的模型選帶球方向。比賽中按 F3 看決策。"
	dribble.disabled=not FileAccess.file_exists(Library.dribble_file())
	if dribble.disabled:
		Library.dribbling=0
		dribble.tooltip_text="找不到模型。請先在專案目錄執行 make carry。"
	show_dribble.call()
	add_child(dribble)
	var scroll:=ScrollContainer.new()
	scroll.position=Vector2(22,116)
	scroll.size=Vector2(1250,604)
	scroll.horizontal_scroll_mode=ScrollContainer.SCROLL_MODE_DISABLED
	add_child(scroll)
	grid=GridContainer.new()
	grid.columns=4
	grid.add_theme_constant_override("h_separation",18)
	grid.add_theme_constant_override("v_separation",14)
	scroll.add_child(grid)
	empty=UI.words("正在讀取比賽…",18,UI.SOFT)
	empty.position=Vector2(28,150)
	add_child(empty)
	build_sheet()
	task=WorkerThreadPool.add_task(func():
		var found:=Library.list()
		set_deferred("items",found))

func choose(k:int):
	filter=k
	for i in tabs.size():
		UI.light(tabs[i],i==k)
	fill()

func fill():
	for c in grid.get_children():
		c.queue_free()
	var count:=0
	var word:=find.text.strip_edges().to_lower()
	for m in items:
		var ok:bool=[true,m.ai,m.corners or m.get("drill",false),m.headed>0,m.seen>0.01][filter]
		if ok and (word=="" or word in m.title.to_lower() or word in m.path.get_file().to_lower()):
			var replay:=Card.new(m,292.)
			if not FileAccess.file_exists("res://motion.bin"):
				replay.disabled=true
				replay.tooltip_text="回放已保存。用 make motion 準備動作素材後即可播放。"
			grid.add_child(replay)
			count+=1
	empty.visible=count==0
	empty.text="沒有符合的比賽" if items.size() else "還沒有回放。按「即時對戰」控制藍隊上場比賽。"

func option(parent:Node,key:String,name:String,options:Array):
	var line:=HBoxContainer.new()
	line.add_theme_constant_override("separation",8)
	parent.add_child(line)
	var label:=UI.words(name,15,UI.SOFT)
	label.custom_minimum_size.x=84
	line.add_child(label)
	rows[key]=[]
	for o in options:
		var b:=UI.chip(o[0],picks[key]==o[1])
		b.pressed.connect(func():
			picks[key]=o[1]
			for r in rows[key]:
				UI.light(r[0],r[1]==o[1])
			tell())
		line.add_child(b)
		rows[key].append([b,o[1]])

func trained()->String:
	var file:=Library.root().path_join("target/trial2.pt")
	return file if FileAccess.file_exists(file) and FileAccess.file_exists(Library.root().path_join("target/release/football_sim."+("pyd" if OS.has_feature("windows") else "so"))) else ""

func build_sheet():
	sheet=ColorRect.new()
	sheet.color=Color(0,0,0,0.65)
	sheet.set_anchors_preset(PRESET_FULL_RECT)
	sheet.visible=false
	sheet.gui_input.connect(func(e):
		if e is InputEventMouseButton and e.pressed and job<0:
			sheet.visible=false)
	add_child(sheet)
	var card:=PanelContainer.new()
	card.add_theme_stylebox_override("panel",UI.plate(Color("#1c232a"),16,28))
	card.mouse_filter=MOUSE_FILTER_STOP
	sheet.add_child(card)
	var list:=VBoxContainer.new()
	list.add_theme_constant_override("separation",14)
	card.add_child(list)
	list.add_child(UI.words("新比賽",24))
	var styles:=UI.STYLES.keys().map(func(k): return [UI.STYLES[k],k])
	option(list,"blue","藍隊戰術",styles+([["訓練過的 AI","ai"]] if trained()!="" else []))
	option(list,"blue_shape","藍隊陣型",[["4-3-3",433],["4-4-2",442]])
	option(list,"red","紅隊戰術",styles)
	option(list,"red_shape","紅隊陣型",[["4-3-3",433],["4-4-2",442]])
	option(list,"seconds","比賽長度",[["1 分鐘",60],["2 分鐘",120],["5 分鐘",300]])
	note=UI.words("",14,UI.SOFT)
	list.add_child(note)
	go=Button.new()
	go.custom_minimum_size=Vector2(0,46)
	UI.dress(go,UI.LIME,Color("#d8ff66"),23,18)
	for state in ["font_color","font_hover_color","font_pressed_color","font_disabled_color"]:
		go.add_theme_color_override(state,UI.DARK)
	go.add_theme_font_size_override("font_size",18)
	go.text="開始比賽"
	go.pressed.connect(start)
	list.add_child(go)
	tell()
	card.reset_size()
	card.position=(Vector2(1280,720)-card.get_combined_minimum_size())/2

func tell():
	var ai:bool=picks.blue=="ai"
	for key in ["blue_shape","red_shape"]:
		for r in rows[key]:
			r[0].disabled=ai
			r[0].modulate.a=0.4 if ai else 1.
	note.text="AI 用自己學會的站位踢，兩隊陣型固定。" if ai else "每次開賽的過程都不一樣。"

# The simulator plays the match, then the recorded running is fitted to it.
func start():
	var base:=Library.root()
	var dir:=base.path_join("target/played")
	DirAccess.make_dir_recursive_absolute(dir)
	var stamp:=Time.get_datetime_string_from_system().replace(":","").replace("T","-")
	made=dir.path_join(("ai-" if picks.blue=="ai" else "")+stamp+".json")
	var seed:=str(randi_range(1,999_999))
	var tools:=base.path_join("target/release")
	if picks.blue=="ai":
		OS.set_environment("PYTHONPATH",tools)
		steps=[["python" if OS.has_feature("windows") else "python3",[base.path_join("training/train.py"),"replay","--device","cpu","--policy",trained(),"--red",picks.red,"--seconds",str(picks.seconds),"--seed",seed,"--out",made]]]
	else:
		steps=[[Library.program("football-cli"),["--match","11","--seconds",str(picks.seconds),"--seed",seed,"--blue",picks.blue,"--red",picks.red,
			"--blue-shape",str(picks.blue_shape),"--red-shape",str(picks.red_shape),"--replay",made]]]
	var gait:=base.path_join("target/gait.bin")
	if FileAccess.file_exists(gait) and FileAccess.file_exists(Library.program("football-motion")):
		steps.append([Library.program("football-motion"),[gait,made]])
	go.disabled=true
	go.text="正在踢比賽…"
	next_step()

func next_step():
	var s:Array=steps.pop_front()
	# Aside, so that the page stays alive. The simulator's report is not needed.
	job=WorkerThreadPool.add_task(func(): code=OS.execute(s[0],s[1],[],true))

func fail():
	job=-1
	go.disabled=false
	go.text="再試一次"
	note.text="比賽沒有產生。請先在專案資料夾執行一次 make build。"

func _process(_delta):
	if task>=0 and WorkerThreadPool.is_task_completed(task):
		WorkerThreadPool.wait_for_task_completion(task)
		task=-1
		fill.call_deferred()
	if job>=0 and WorkerThreadPool.is_task_completed(job):
		WorkerThreadPool.wait_for_task_completion(job)
		if code!=0 or not FileAccess.file_exists(made):
			fail()
		elif steps.is_empty():
			job=-1
			# Its title and score, for the player.
			Library.list()
			Library.chosen=made
			get_tree().change_scene_to_file("res://match_pitch.tscn")
		else:
			next_step()

func _exit_tree():
	for id in [task,job]:
		if id>=0:
			WorkerThreadPool.wait_for_task_completion(id)

func play_live():
	if job<0 and not sheet.visible:
		get_tree().change_scene_to_file("res://live_match.tscn")

func _unhandled_input(event):
	if event is InputEventJoypadButton and event.pressed and event.button_index==JOY_BUTTON_A:
		play_live()

func _unhandled_key_input(e):
	if not e.pressed:
		return
	match e.keycode:
		KEY_ESCAPE:
			if sheet.visible and job<0:
				sheet.visible=false
			elif DisplayServer.window_get_mode()==DisplayServer.WINDOW_MODE_FULLSCREEN:
				UI.turn_fullscreen()
		KEY_ENTER, KEY_KP_ENTER: play_live()
		KEY_F: UI.turn_fullscreen()
		KEY_SLASH: find.grab_focus()
