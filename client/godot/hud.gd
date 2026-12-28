extends CanvasLayer

# Small broadcast graphics: scoreboard, the latest event, a map and the player
# on the ball. H shows the keys.

const INK=Color("#0d1621e6")
const PAPER=Color("#f3f6f8")
const TEAM=[Color("#2f6fe4"),Color("#ec4a1c")]
const LIME=Color("#c6f24e")
const KEYS="SPACE  pause     ← →  frame     S  speed     R  replay     C  whole pitch     N B  moves     P  set piece     U  change     H  hide keys"

class Map extends Control:
	var pitch:Vector2
	var men:Array=[]
	var ball:=Vector2.ZERO
	var holder:=-1

	# The camera looks across the pitch, so its length runs from left to right.
	func at(p:Vector2)->Vector2:
		return Vector2(0.5-p.y/pitch.y*0.5,0.5+p.x/pitch.x*0.5)*(size-Vector2(12,12))+Vector2(6,6)

	func _draw():
		draw_rect(Rect2(Vector2.ZERO,size),Color("#16301c99"))
		var line:=Color(1,1,1,0.38)
		draw_rect(Rect2(at(Vector2(-pitch.x,pitch.y)),size-Vector2(12,12)),line,false,1.)
		draw_line(at(Vector2(-pitch.x,0)),at(Vector2(pitch.x,0)),line,1.)
		draw_arc(at(Vector2.ZERO),9.15/pitch.y*0.5*(size.x-12),0,TAU,32,line,1.)
		for s in [-1,1]:
			var a:=at(Vector2(-20.16,s*pitch.y))
			var b:=at(Vector2(20.16,s*(pitch.y-16.5)))
			draw_rect(Rect2(a,b-a).abs(),line,false,1.)
		for k in men.size():
			if men[k]==null:
				continue
			var p:=at(men[k])
			if k==holder:
				draw_circle(p,6.,Color.WHITE)
			draw_circle(p,4.,TEAM[int(k>=men.size()/2)])
		draw_circle(at(ball),2.6,Color("#fff36b"))

var board:Control
var clock:Label
var score:Label
var flash:Label
var flash_back:ColorRect
var map:Map
var holder:Label
var stamina:ColorRect
var stamina_back:ColorRect
var keys:Control
var hint:Label
var note:Label
var bar:ColorRect

func patch(parent:Node,x:float,y:float,w:float,h:float,color:Color)->ColorRect:
	var out:=ColorRect.new()
	out.position=Vector2(x,y)
	out.size=Vector2(w,h)
	out.color=color
	parent.add_child(out)
	return out

func words(parent:Node,x:float,y:float,w:float,h:float,size:int,color:Color,centre:=true)->Label:
	var out:=Label.new()
	out.position=Vector2(x,y)
	out.size=Vector2(w,h)
	out.vertical_alignment=VERTICAL_ALIGNMENT_CENTER
	out.horizontal_alignment=HORIZONTAL_ALIGNMENT_CENTER if centre else HORIZONTAL_ALIGNMENT_LEFT
	out.add_theme_font_size_override("font_size",size)
	out.add_theme_color_override("font_color",color)
	parent.add_child(out)
	return out

func _init(pitch:Dictionary):
	board=Control.new()
	add_child(board)
	patch(board,28,24,66,32,INK)
	clock=words(board,28,24,66,32,17,PAPER)
	patch(board,94,24,160,32,PAPER)
	patch(board,94,24,5,32,TEAM[0])
	patch(board,249,24,5,32,TEAM[1])
	words(board,99,24,46,32,16,Color("#14202c")).text="BLU"
	words(board,203,24,46,32,16,Color("#14202c")).text="RED"
	patch(board,145,24,58,32,Color("#14202c"))
	score=words(board,145,24,58,32,17,PAPER)
	flash_back=patch(board,28,58,226,25,LIME)
	flash=words(board,28,58,226,25,13,Color("#14202c"))
	map=Map.new()
	map.pitch=Vector2(pitch.x,pitch.z)
	map.position=Vector2(546,580)
	map.size=Vector2(188,126)
	add_child(map)
	holder=words(self,28,662,240,24,15,PAPER,false)
	holder.add_theme_color_override("font_shadow_color",Color(0,0,0,0.7))
	stamina_back=patch(self,28,690,120,5,Color(0,0,0,0.5))
	stamina=patch(self,28,690,120,5,LIME)
	note=words(self,1000,662,252,24,13,PAPER,false)
	note.horizontal_alignment=HORIZONTAL_ALIGNMENT_RIGHT
	hint=words(self,1000,682,252,20,12,Color(1,1,1,0.65),false)
	hint.horizontal_alignment=HORIZONTAL_ALIGNMENT_RIGHT
	hint.text="H  keys"
	for l in [note,hint]:
		l.add_theme_color_override("font_shadow_color",Color(0,0,0,0.7))
	keys=Control.new()
	add_child(keys)
	patch(keys,130,520,1020,32,INK)
	words(keys,130,520,1020,32,14,PAPER).text=KEYS
	keys.visible=false
	bar=patch(self,0,717,1,3,LIME)

func turn_keys():
	keys.visible=not keys.visible

func tell(text:String,strength:float,color:=LIME):
	flash.text=text
	flash_back.color=color
	for part in [flash,flash_back]:
		part.visible=strength>0.01
		part.modulate.a=strength
