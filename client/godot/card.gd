extends Button

# One match: a picture with its length, the title, the score and its age.

const UI=preload("res://ui.gd")
const Library=preload("res://library.gd")
const ROUND="""shader_type canvas_item;
uniform vec2 box=vec2(290.,163.);
uniform float radius=10.;
void fragment(){
	vec2 q=abs(UV*box-box*.5)-box*.5+radius;
	COLOR.a*=1.-smoothstep(-.7,.7,length(max(q,0.))+min(max(q.x,q.y),0.)-radius);
}"""

var item:Dictionary
var wide:float

# Shown until a match has been opened once: its pitch and its score.
class Cover extends Control:
	var item:Dictionary
	func _draw():
		draw_style_box(UI.plate(Color("#2c5a14"),10),Rect2(Vector2.ZERO,size))
		var c:=size/2
		var line:=Color(1,1,1,0.25)
		for k in range(1,8,2):
			draw_rect(Rect2(size.x*k/8.,0,size.x/8.,size.y),Color("#356b18"))
		draw_line(Vector2(c.x,0),Vector2(c.x,size.y),line,1.5)
		draw_arc(c,size.y*0.26,0,TAU,48,line,1.5,true)
		for s in [0,1]:
			draw_rect(Rect2(Vector2(s*(size.x*0.86),size.y*0.22),Vector2(size.x*0.14,size.y*0.56)),line,false,1.5)
		var font:Font=UI.theme().default_font
		var text:="%d – %d"%item.score
		draw_string(font,Vector2(0,c.y+14),text,HORIZONTAL_ALIGNMENT_CENTER,size.x,38,Color.WHITE)

func _init(what:Dictionary,width:float):
	item=what
	wide=width
	var tall:=width*9./16.
	custom_minimum_size=Vector2(width,tall+68)
	UI.dress(self,Color(1,1,1,0),Color(1,1,1,0.07),12,0)
	var shot:Control
	var file:=Library.picture(item.path)
	if FileAccess.file_exists(file):
		var t:=TextureRect.new()
		t.texture=ImageTexture.create_from_image(Image.load_from_file(file))
		t.expand_mode=TextureRect.EXPAND_IGNORE_SIZE
		var m:=ShaderMaterial.new()
		m.shader=Shader.new()
		m.shader.code=ROUND
		m.set_shader_parameter("box",Vector2(width,tall))
		t.material=m
		shot=t
	else:
		shot=Cover.new()
		shot.item=item
	shot.size=Vector2(width,tall)
	add_child(shot)
	var time:=UI.words(UI.clock(item.seconds),12)
	time.add_theme_stylebox_override("normal",UI.plate(Color("#000000cc"),4,4))
	add_child(time)
	time.size=time.get_minimum_size()
	time.position=Vector2(width-time.size.x-8,tall-time.size.y-8)
	if item.seen>0.01:
		for part in [[1.,Color(1,1,1,0.35)],[item.seen,UI.LIME]]:
			var line:=ColorRect.new()
			line.position=Vector2(6,tall-4)
			line.size=Vector2((width-12)*part[0],4)
			line.color=part[1]
			add_child(line)
	var name:=UI.words(item.title,16)
	name.position=Vector2(6,tall+8)
	name.size=Vector2(width-12,24)
	name.clip_text=true
	name.text_overrun_behavior=TextServer.OVERRUN_TRIM_ELLIPSIS
	add_child(name)
	var more:="比分 %d – %d"%item.score
	if item.headed>0:
		more+="・頭球 %d"%item.headed
	var below:=UI.words("%s・%s"%[more,Library.ago(int(item.time))],13,UI.SOFT)
	below.position=Vector2(6,tall+34)
	add_child(below)
	for child in get_children():
		child.mouse_filter=Control.MOUSE_FILTER_IGNORE
	pressed.connect(func():
		Library.chosen=item.path
		get_tree().change_scene_to_file("res://match_pitch.tscn"))
