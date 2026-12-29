extends CanvasLayer

# Playing a match works like any video: click to pause, drag the line, the same
# keys. Everything fades while nobody moves the mouse.

const UI=preload("res://ui.gd")
const Hud=preload("res://hud.gd")
const Library=preload("res://library.gd")
const Card=preload("res://card.gd")
const SPEEDS=[0.25,0.5,0.75,1.,1.25,1.5,2.]
const KEYS=[["空白鍵 / K","播放或暫停"],["← / →","倒退或快轉 5 秒"],["J / L","倒退或快轉 10 秒"],[", / .","暫停時逐格看"],
	["Ctrl + ← / →","上一個或下一個精彩片段"],["0 – 9","跳到 0% – 90%"],["< / >","放慢或加快"],["R","從頭播放"],["F","全螢幕"],
	["C","切換全場視角"],["M","顯示或隱藏小地圖"],["P","下一個定位球"],["U","下一次換人"],["N / B","逐一看動作"],["Esc","回首頁"]]

var game:Node
var shown:=1.
var idle:=0.
var root:Control
var frame:Control
var line:Line
var play:Button
var time:Label
var menu:PanelContainer
var moments:PanelContainer
var help:PanelContainer
var finish:Control
var bezel:PanelContainer
var bezel_icon:UI.Icon
var bezel_text:Label
var bezel_left:=0.
var chips:={}

# The line below the picture. Dots mark goals; hovering shows the players there.
class Line extends Control:
	var ui:CanvasLayer
	var over:=false
	var held:=false
	var went:=false
	var at:=0.
	func _init(owner:CanvasLayer):
		ui=owner
		position=Vector2(16,636)
		size=Vector2(1248,24)
		mouse_default_cursor_shape=CURSOR_POINTING_HAND
		mouse_entered.connect(func(): over=true)
		mouse_exited.connect(func(): over=false)
	func _gui_input(e):
		if e is InputEventMouse:
			at=clampf(e.position.x/size.x,0.,1.)
		if e is InputEventMouseButton and e.button_index==MOUSE_BUTTON_LEFT:
			if e.pressed:
				held=true
				went=not ui.game.paused
				ui.game.paused=true
			elif held:
				held=false
				ui.game.paused=not went
		if held:
			ui.game.seek(at*ui.game.last())
	func _draw():
		var y:=size.y/2
		var thick:=6. if over or held else 4.
		var part:float=ui.game.cursor/ui.game.last()
		draw_rect(Rect2(0,y-thick/2,size.x,thick),Color(1,1,1,0.28))
		if over:
			draw_rect(Rect2(0,y-thick/2,size.x*at,thick),Color(1,1,1,0.3))
		draw_rect(Rect2(0,y-thick/2,size.x*part,thick),UI.LIME)
		for m in ui.game.moments():
			if m.big:
				var p:=Vector2(size.x*m.mark/ui.game.last(),y)
				draw_circle(p,6.,Color.WHITE,true,-1.,true)
				draw_circle(p,4.4,UI.TEAM[m.team],true,-1.,true)
		if over or held:
			draw_circle(Vector2(size.x*part,y),8.,UI.LIME,true,-1.,true)

var peek:PanelContainer
var peek_map:Control
var peek_text:Label

func _init(match_scene:Node):
	game=match_scene
	layer=3

func gradient(top:float,height:float,down:bool):
	var g:=GradientTexture2D.new()
	g.gradient=Gradient.new()
	g.gradient.colors=PackedColorArray([Color(0,0,0,0 if down else 0.6),Color(0,0,0,0.75 if down else 0)])
	g.fill_to=Vector2(0,1)
	var t:=TextureRect.new()
	t.texture=g
	t.position=Vector2(0,top)
	t.size=Vector2(1280,height)
	t.mouse_filter=Control.MOUSE_FILTER_IGNORE
	frame.add_child(t)

func _ready():
	root=Control.new()
	root.size=Vector2(1280,720)
	root.theme=UI.theme()
	add_child(root)
	var picture:=Control.new()
	picture.size=root.size
	picture.gui_input.connect(on_picture)
	root.add_child(picture)
	frame=Control.new()
	frame.size=root.size
	frame.mouse_filter=Control.MOUSE_FILTER_IGNORE
	root.add_child(frame)
	gradient(560,160,true)
	gradient(0,90,false)
	put(UI.press("back","回首頁 (Esc)",game.go_home),12,8)
	var title:=UI.words(Library.title(game.source),17)
	title.position=Vector2(58,15)
	frame.add_child(title)
	line=Line.new(self)
	frame.add_child(line)
	play=put(UI.press("pause","",toggle),12,668)
	put(UI.press("next","下一個精彩片段 (Ctrl + →)",func(): skip(1)),56,668)
	put(UI.press("replay","倒退 10 秒 (J)",func(): jump(-10)),100,668)
	put(UI.press("forward","快轉 10 秒 (L)",func(): jump(10)),144,668)
	time=UI.words("",15)
	time.position=Vector2(196,677)
	frame.add_child(time)
	put(UI.press("list","精彩片段",func(): open(moments)),1016,668)
	put(UI.press("help","快捷鍵 (?)",func(): open(help)),1064,668)
	put(UI.press("camera","切換全場視角 (C)",func(): game.total=not game.total),1112,668)
	put(UI.press("gear","設定",func(): open(menu)),1160,668)
	put(UI.press("full","全螢幕 (F)",UI.turn_fullscreen),1216,668)
	build_peek()
	build_menu()
	build_moments()
	build_help()
	bezel=box(root)
	bezel.add_theme_stylebox_override("panel",UI.plate(Color("#000000a0"),44,20))
	bezel.mouse_filter=Control.MOUSE_FILTER_IGNORE
	var stack:=VBoxContainer.new()
	stack.mouse_filter=Control.MOUSE_FILTER_IGNORE
	bezel.add_child(stack)
	bezel_icon=UI.Icon.new("play",44)
	stack.add_child(bezel_icon)
	bezel_text=UI.words("",15)
	bezel_text.horizontal_alignment=HORIZONTAL_ALIGNMENT_CENTER
	stack.add_child(bezel_text)

func put(b:Button,x:float,y:float)->Button:
	b.position=Vector2(x,y)
	frame.add_child(b)
	return b

func box(parent:Node)->PanelContainer:
	var p:=PanelContainer.new()
	p.add_theme_stylebox_override("panel",UI.plate(UI.PANEL,12,14))
	p.visible=false
	parent.add_child(p)
	return p

func build_peek():
	peek=box(frame)
	peek.add_theme_stylebox_override("panel",UI.plate(Color("#000000c0"),8,6))
	peek.mouse_filter=Control.MOUSE_FILTER_IGNORE
	var stack:=VBoxContainer.new()
	peek.add_child(stack)
	peek_map=Hud.Map.new()
	peek_map.pitch=Vector2(game.data.pitch.x,game.data.pitch.z)
	peek_map.custom_minimum_size=Vector2(176,114)
	stack.add_child(peek_map)
	peek_text=UI.words("",13)
	peek_text.horizontal_alignment=HORIZONTAL_ALIGNMENT_CENTER
	stack.add_child(peek_text)

# One row of choices in the settings.
func choices(rows:Node,name:String,options:Array,act:Callable):
	rows.add_child(UI.words(name,14,UI.SOFT))
	var row:=HBoxContainer.new()
	row.add_theme_constant_override("separation",6)
	rows.add_child(row)
	chips[name]=[]
	for o in options:
		var b:=UI.chip(o[0],false)
		b.pressed.connect(func(): act.call(o[1]))
		row.add_child(b)
		chips[name].append([b,o[1],false])

func build_menu():
	menu=box(frame)
	var rows:=VBoxContainer.new()
	rows.add_theme_constant_override("separation",8)
	menu.add_child(rows)
	choices(rows,"播放速度",SPEEDS.map(func(s): return ["正常" if s==1. else UI.times(s),s]),func(s): game.speed=s)
	choices(rows,"鏡頭",[["轉播",false],["全場",true]],func(x): game.total=x)
	choices(rows,"小地圖",[["顯示",true],["隱藏",false]],func(x): game.hud.map_on=x)

func build_moments():
	moments=box(frame)
	var rows:=VBoxContainer.new()
	moments.add_child(rows)
	rows.add_child(UI.words("精彩片段",17))
	var scroll:=ScrollContainer.new()
	scroll.horizontal_scroll_mode=ScrollContainer.SCROLL_MODE_DISABLED
	scroll.custom_minimum_size=Vector2(270,minf(400.,game.moments().size()*42.))
	rows.add_child(scroll)
	var list:=VBoxContainer.new()
	list.size_flags_horizontal=Control.SIZE_EXPAND_FILL
	scroll.add_child(list)
	for m in game.moments():
		var b:=Button.new()
		UI.dress(b,Color(1,1,1,0),Color(1,1,1,0.12),6,10)
		b.alignment=HORIZONTAL_ALIGNMENT_LEFT
		b.custom_minimum_size.y=38
		b.text="%s    %s"%[UI.clock(m.mark/30.),m.text]
		b.add_theme_color_override("font_color",UI.LIME if m.big else UI.PAPER)
		b.pressed.connect(func():
			game.seek(m.at)
			game.paused=false)
		list.add_child(b)

func build_help():
	help=box(root)
	var rows:=GridContainer.new()
	rows.columns=2
	rows.add_theme_constant_override("h_separation",28)
	rows.add_theme_constant_override("v_separation",7)
	help.add_child(rows)
	for k in KEYS:
		rows.add_child(UI.words(k[0],15,UI.LIME))
		rows.add_child(UI.words(k[1],15))

func open(what:PanelContainer):
	var on:=not what.visible
	for p in [menu,moments,help]:
		p.visible=false
	what.visible=on
	what.reset_size()
	what.position=Vector2(1264-what.size.x,628-what.size.y) if what!=help else (Vector2(1280,680)-what.size)/2
	wake()

func shut()->bool:
	for p in [menu,moments,help]:
		if p.visible:
			p.visible=false
			return true
	return false

func wake():
	idle=0.

func on_picture(e):
	if e is InputEventMouseButton and e.pressed and e.button_index==MOUSE_BUTTON_LEFT:
		if e.double_click:
			UI.turn_fullscreen()
			toggle()
		elif not shut():
			toggle()

func _input(e):
	if e is InputEventMouse:
		wake()

func toggle():
	if game.cursor>=game.last():
		game.seek(0.)
		game.paused=true
	game.paused=not game.paused
	flash("pause" if game.paused else "play","",640)

func jump(seconds:float):
	game.seek(game.cursor+seconds*30.)
	flash("replay" if seconds<0 else "forward","%d 秒"%absf(seconds),260 if seconds<0 else 1020)

func skip(way:int):
	var best=null
	for m in game.moments():
		if way>0 and m.at>game.cursor+15.:
			best=m
			break
		if way<0 and m.at<game.cursor-45.:
			best=m
	if best==null:
		return
	game.seek(best.at)
	game.paused=false
	flash("next",best.text,640)

func pace(way:int):
	var k:=0
	for i in SPEEDS.size():
		if absf(SPEEDS[i]-game.speed)<absf(SPEEDS[k]-game.speed):
			k=i
	game.speed=SPEEDS[clampi(k+way,0,SPEEDS.size()-1)]
	flash("forward",UI.times(game.speed),640)

func flash(kind:String,text:String,x:float):
	wake()
	bezel_icon.kind=kind
	bezel_text.text=text
	bezel_text.visible=text!=""
	bezel_icon.size_flags_horizontal=Control.SIZE_SHRINK_CENTER
	bezel.visible=true
	bezel.reset_size()
	bezel.position=Vector2(x,330)-bezel.size/2
	bezel_left=0.6

# After the end: again, or something else.
func build_finish():
	finish=Control.new()
	finish.size=Vector2(1280,630)
	finish.mouse_filter=Control.MOUSE_FILTER_IGNORE
	root.add_child(finish)
	var dim:=ColorRect.new()
	dim.color=Color(0,0,0,0.72)
	dim.size=Vector2(1280,720)
	dim.mouse_filter=Control.MOUSE_FILTER_IGNORE
	finish.add_child(dim)
	root.move_child(finish,1)
	var o:Dictionary=game.data.outcome
	var score:=UI.words("%s  %d – %d  %s"%[UI.SIDE[0],o.score[0],o.score[1],UI.SIDE[1]],34)
	score.size=Vector2(1280,50)
	score.position.y=92
	score.horizontal_alignment=HORIZONTAL_ALIGNMENT_CENTER
	finish.add_child(score)
	var held:float=maxf(1.,o.possession[0]+o.possession[1])
	var rows:=[["用腳射門",o.shots],["傳球成功",o.completed],["控球",[ "%d%%"%roundi(100.*o.possession[0]/held),"%d%%"%roundi(100.*o.possession[1]/held)]],
		["頭球進球",o.mechanics.get("headed_goals",[0,0])],["撲救",o.saves]]
	for k in rows.size():
		for part in [[0,440],[1,740]]:
			var v=rows[k][1][part[0]]
			var cell:=UI.words(v if v is String else str(int(v)),19)
			cell.size=Vector2(100,28)
			cell.position=Vector2(part[1],156+k*32)
			cell.horizontal_alignment=HORIZONTAL_ALIGNMENT_CENTER
			finish.add_child(cell)
		var name:=UI.words(rows[k][0],15,UI.SOFT)
		name.size=Vector2(200,28)
		name.position=Vector2(540,158+k*32)
		name.horizontal_alignment=HORIZONTAL_ALIGNMENT_CENTER
		finish.add_child(name)
	var others:=Library.list().filter(func(m): return m.path!=game.source)
	for k in mini(4,others.size()):
		var card:=Card.new(others[k],230.)
		card.position=Vector2(146+k*252,376)
		finish.add_child(card)
	if others.size():
		var next:=UI.words("接著看",17)
		next.position=Vector2(152,340)
		finish.add_child(next)

func step(delta:float):
	idle+=delta
	var over:bool=game.cursor>=game.last() and not line.held
	if over and finish==null:
		build_finish()
	if finish!=null:
		finish.visible=over
	var busy:bool=game.paused or line.held or line.over or menu.visible or moments.visible or help.visible
	shown=move_toward(shown,1. if busy or idle<2.5 else 0.,delta*5.)
	frame.modulate.a=shown
	frame.visible=shown>0.
	DisplayServer.mouse_set_mode(DisplayServer.MOUSE_MODE_VISIBLE if shown>0. else DisplayServer.MOUSE_MODE_HIDDEN)
	play.get_node("icon").kind="replay" if over else "play" if game.paused else "pause"
	play.tooltip_text="重看" if over else "播放 (空白鍵)" if game.paused else "暫停 (空白鍵)"
	time.text="%s / %s"%[UI.clock(game.cursor/30.),UI.clock(game.last()/30.)]
	line.queue_redraw()
	peek.visible=line.over or line.held
	if peek.visible:
		show_peek()
	for row in [["播放速度",game.speed],["鏡頭",game.total],["小地圖",game.hud.map_on]]:
		for c in chips[row[0]]:
			var on:bool=c[1]==row[1]
			if c[2]!=on:
				c[2]=on
				UI.light(c[0],on)
	if bezel_left>0.:
		bezel_left-=delta
		bezel.modulate.a=clampf(bezel_left/0.35,0.,1.)
		bezel.visible=bezel_left>0.

func show_peek():
	var f:=int(line.at*game.last())
	var a:Dictionary=game.data.frames[f]
	var men:=[]
	for k in a.players.size():
		var p:Array=a.players[k].points[2]
		men.append(Vector2(p[0],p[2]) if game.bench.here(f,k) else null)
	peek_map.men=men
	peek_map.ball=Vector2(a.ball[0],a.ball[2])
	peek_map.queue_redraw()
	var text:=UI.clock(f/30.)
	for m in game.moments():
		if absf(m.mark-f)<maxf(30.,game.last()*0.008):
			text="%s  %s"%[UI.clock(m.mark/30.),m.text]
	peek_text.text=text
	peek.reset_size()
	peek.position=Vector2(clampf(line.position.x+line.at*line.size.x-peek.size.x/2,8,1272-peek.size.x),630-peek.size.y)
