extends RefCounted

# Colours, type, icons and buttons shared by the front page and the player.

const BACK=Color("#0f1418")
const PANEL=Color("#1c232af2")
const RAISED=Color("#2a333c")
const PAPER=Color("#f3f6f8")
const SOFT=Color("#a9b4bd")
const LIME=Color("#c6f24e")
const DARK=Color("#14202c")
const TEAM=[Color("#2f6fe4"),Color("#ec4a1c")]
const SIDE=["藍隊","紅隊"]
const STYLES={"balanced":"平衡","press":"高壓逼搶","counter":"反擊","wide":"邊路"}

static var look:Theme

static func theme()->Theme:
	if look==null:
		look=Theme.new()
		var font:=SystemFont.new()
		font.font_names=PackedStringArray(["Noto Sans CJK TC","Noto Sans TC","PingFang TC","Microsoft JhengHei","sans-serif"])
		look.default_font=font
		look.default_font_size=15
		look.set_stylebox("panel","TooltipPanel",plate(Color("#000000d0"),4,6))
		look.set_color("font_color","TooltipLabel",PAPER)
		look.set_font_size("font_size","TooltipLabel",13)
	return look

static func plate(color:Color,radius:=8,pad:=0)->StyleBoxFlat:
	var out:=StyleBoxFlat.new()
	out.bg_color=color
	out.set_corner_radius_all(radius)
	out.set_content_margin_all(pad)
	return out

static func words(text:String,size:int,color:=PAPER)->Label:
	var out:=Label.new()
	out.text=text
	out.add_theme_font_size_override("font_size",size)
	out.add_theme_color_override("font_color",color)
	return out

static func clock(seconds:float)->String:
	return "%d:%02d"%[int(seconds)/60,int(seconds)%60]

static func times(speed:float)->String:
	return ("%.2f"%speed).rstrip("0").rstrip(".")+"×"

static func turn_fullscreen():
	var full:=DisplayServer.window_get_mode()==DisplayServer.WINDOW_MODE_FULLSCREEN
	DisplayServer.window_set_mode(DisplayServer.WINDOW_MODE_WINDOWED if full else DisplayServer.WINDOW_MODE_FULLSCREEN)

static func dress(b:Button,normal:Color,hover:Color,radius:int,side:=14):
	b.focus_mode=Control.FOCUS_NONE
	b.mouse_default_cursor_shape=Control.CURSOR_POINTING_HAND
	for pair in [["normal",normal],["hover",hover],["pressed",hover],["disabled",normal]]:
		var s:=plate(pair[1],radius)
		s.content_margin_left=side
		s.content_margin_right=side
		b.add_theme_stylebox_override(pair[0],s)

# A choice among several: the chosen one is light, as everybody knows it.
static func chip(text:String,on:bool)->Button:
	var b:=Button.new()
	b.text=text
	b.custom_minimum_size.y=34
	light(b,on)
	return b

static func light(b:Button,on:bool):
	dress(b,PAPER if on else RAISED,Color.WHITE if on else Color("#3a454f"),8)
	for state in ["font_color","font_hover_color","font_pressed_color","font_disabled_color"]:
		b.add_theme_color_override(state,DARK if on else PAPER)

class Icon extends Control:
	var kind:="":
		set(k):
			if k!=kind:
				kind=k
				queue_redraw()
	var color:=Color.WHITE

	func _init(k:="",side:=24.):
		kind=k
		size=Vector2(side,side)
		custom_minimum_size=size
		mouse_filter=MOUSE_FILTER_IGNORE

	func shape(points:Array):
		var out:=PackedVector2Array()
		for p in points:
			out.append(p*size.x/24.)
		draw_colored_polygon(out,color)

	func bar(x:float,y:float,w:float,h:float):
		draw_rect(Rect2(Vector2(x,y)*size.x/24.,Vector2(w,h)*size.x/24.),color)

	func ring(at:Vector2,r:float,from:float,to:float,w:=2.):
		draw_arc(at*size.x/24.,r*size.x/24.,from,to,32,color,w*size.x/24.,true)

	func _draw():
		match kind:
			"play": shape([Vector2(6,4),Vector2(20,12),Vector2(6,20)])
			"pause":
				bar(6,4,4.4,16)
				bar(13.6,4,4.4,16)
			"next":
				shape([Vector2(5,5),Vector2(15.5,12),Vector2(5,19)])
				bar(16.5,5,2.6,14)
			"replay","forward":
				var s:=1. if kind=="replay" else -1.
				ring(Vector2(12,13),7.,-PI/2,PI*1.2) if s>0 else ring(Vector2(12,13),7.,-PI*0.2-PI*2.,-PI/2)
				shape([Vector2(12-s*4.8,6),Vector2(12+s*1.4,1.8),Vector2(12+s*1.4,10.2)])
			"gear":
				for k in 8:
					var d:=Vector2.from_angle(k*PI/4)
					var e:=d.orthogonal()*1.7
					shape([Vector2(12,12)+d*6.+e,Vector2(12,12)+d*10.+e*0.8,Vector2(12,12)+d*10.-e*0.8,Vector2(12,12)+d*6.-e])
				ring(Vector2(12,12),5.4,0,TAU,3.4)
			"list":
				for k in 3:
					bar(3,5.5+k*6,2.4,2.4)
					bar(8,5.5+k*6,13,2.4)
			"camera":
				bar(2,7,13,10.5)
				shape([Vector2(16.2,11),Vector2(22,7),Vector2(22,17.5),Vector2(16.2,13.5)])
			"full":
				for s in [Vector2(0,0),Vector2(1,0),Vector2(0,1),Vector2(1,1)]:
					bar(3 if s.x==0 else 15,3 if s.y==0 else 18.6,6,2.4)
					bar(3 if s.x==0 else 18.6,3 if s.y==0 else 15,2.4,6)
			"back":
				draw_polyline(PackedVector2Array([Vector2(13,5)*size.x/24.,Vector2(6,12)*size.x/24.,Vector2(13,19)*size.x/24.]),color,2.4*size.x/24.,true)
				bar(6.5,10.9,13,2.2)
			"help":
				ring(Vector2(12,12),9.,0,TAU)
				ring(Vector2(12,9.6),2.8,-PI,PI*0.45)
				bar(11,12.3,2,2.4)
				bar(11,16,2,2)
			"plus":
				bar(11,5,2.2,14)
				bar(5.1,10.9,14,2.2)
			"search":
				ring(Vector2(10,10),6.,0,TAU)
				draw_line(Vector2(14.5,14.5)*size.x/24.,Vector2(20,20)*size.x/24.,color,2.4*size.x/24.,true)

# An icon to press, with its name and key shown on hover.
static func press(kind:String,tip:String,act:Callable)->Button:
	var b:=Button.new()
	dress(b,Color(1,1,1,0),Color(1,1,1,0.16),20,0)
	b.custom_minimum_size=Vector2(40,40)
	b.size=b.custom_minimum_size
	b.tooltip_text=tip
	var i:=Icon.new(kind)
	i.position=Vector2(8,8)
	i.name="icon"
	b.add_child(i)
	b.pressed.connect(act)
	return b
