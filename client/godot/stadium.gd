extends Node3D

# Everything around the players: grass, stands, crowd and advertising boards.
# It is drawn from code, so no pictures are needed, and it moves only with the
# replay: pausing and seeking show the same crowd.

const BOARD=0.95
const ROW=0.82
const SEAT=0.62
const TIERS=[[0,18],[21,36]]
const SLOGANS=["FOOTBALL LAB","ONE TOUCH","PLAY THE NEXT PASS","120 STEPS A SECOND","KEEP THE BALL","ELEVEN AGAINST ELEVEN"]

const GRASS="""
shader_type spatial;
render_mode specular_disabled;
uniform sampler2D blades : filter_linear_mipmap_anisotropic, repeat_enable;
uniform vec2 pitch;
varying vec3 at;
void vertex() { at=(MODEL_MATRIX*vec4(VERTEX,1.)).xyz; }
float stripe(float x) {
	float w=max(fwidth(x),0.02);
	float s=abs(fract(x*.5)*2.-1.)-.5;
	return smoothstep(-w,w,s);
}
void fragment() {
	float inside=step(abs(at.x),pitch.x+3.)*step(abs(at.z),pitch.y+3.);
	float bands=stripe(at.z/(pitch.y/9.)+.5);
	float fine=texture(blades,at.xz*.9).r;
	float broad=texture(blades,at.xz*.035).r;
	vec3 light=vec3(.205,.315,.062);
	vec3 dark=vec3(.158,.262,.050);
	vec3 c=mix(vec3(.128,.215,.046),mix(dark,light,bands),inside);
	c*=.80+.28*fine+.14*broad;
	c=mix(c,c*vec3(1.16,1.05,.9),smoothstep(.55,.8,broad)*.5);
	ALBEDO=c;
	ROUGHNESS=1.;
}
"""

# Vertex colour: red 1 is skin, red 0.5 is hair, red 0 is the shirt.
const CROWD="""
shader_type spatial;
render_mode unshaded;
uniform float clock;
uniform float blue_joy;
uniform float red_joy;
varying flat vec4 shirt;
varying flat vec3 skin;
varying float shade;
void vertex() {
	float own=INSTANCE_CUSTOM.y;
	float joy=own<.5?blue_joy:(own>.75?red_joy:0.);
	float beat=INSTANCE_CUSTOM.x*6.283;
	float sway=sin(clock*1.3+beat)*.018;
	float hop=abs(sin(clock*(6.5+INSTANCE_CUSTOM.x*1.8)+beat))*.30;
	VERTEX.x+=sway*VERTEX.y;
	VERTEX.y+=joy*(hop+.18*step(.4,VERTEX.y));
	shirt=COLOR;
	skin=mix(vec3(.62,.40,.28),vec3(.13,.07,.045),INSTANCE_CUSTOM.z);
	shade=NORMAL.y*.18+.78+NORMAL.z*.16;
}
void fragment() {
	float part=UV.x;
	vec3 c=part>.75?skin:(part>.25?skin*.18:shirt.rgb);
	ALBEDO=c*shade*1.15;
}
"""

const BOARDS="""
shader_type spatial;
render_mode unshaded, cull_disabled;
uniform sampler2D words : filter_linear_mipmap_anisotropic, repeat_enable, source_color;
uniform float clock;
uniform float around;
void fragment() {
	// A new page slides in now and then.
	float page=floor(clock/9.);
	float slide=smoothstep(0.,1.,min(1.,mod(clock,9.)));
	float u=UV.x*around+(page+slide)*.37;
	vec3 c=texture(words,vec2(u,UV.y)).rgb;
	ALBEDO=FRONT_FACING?c*1.08:vec3(.012,.018,.026);
}
"""

var fans:ShaderMaterial
var leds:ShaderMaterial
var near:Array=[]
var wide:float
var deep:float
var goals:Array=[]

func _init(pitch:Dictionary,events:Array):
	wide=pitch.x
	deep=pitch.z
	for e in events:
		if e.kind=="goal":
			goals.append([e.tick/120.,int(e.team)])

func _ready():
	grass()
	stands()
	boards()

func shaded(code:String)->ShaderMaterial:
	var out:=ShaderMaterial.new()
	out.shader=Shader.new()
	out.shader.code=code
	return out

func grass():
	var noise:=FastNoiseLite.new()
	noise.seed=4
	noise.frequency=0.045
	noise.fractal_octaves=5
	noise.fractal_gain=0.75
	var picture:=noise.get_seamless_image(512,512)
	picture.generate_mipmaps()
	var turf:=shaded(GRASS)
	turf.set_shader_parameter("blades",ImageTexture.create_from_image(picture))
	turf.set_shader_parameter("pitch",Vector2(wide,deep))
	var plane:=PlaneMesh.new()
	plane.size=Vector2(2*wide+22,2*deep+26)
	var node:=MeshInstance3D.new()
	node.mesh=plane
	node.material_override=turf
	node.cast_shadow=GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(node)

# Height of a row above the grass. The upper tier starts behind a ledge.
func rise(row:float)->float:
	return 1.3+row*0.44+(maxf(0.,row-19.)*0.12)+(2.2 if row>=20. else 0.)

func away(row:float)->float:
	return row*ROW

# One long side of a rectangle that grows with the distance from the pitch:
# start, end and the way out.
func edge(side:int,far:float)->Array:
	var x:=wide+10.5+far
	var z:=deep+8.5+far
	match side:
		0: return [Vector3(-x,0,z),Vector3(-x,0,-z),Vector3.LEFT]
		1: return [Vector3(-x,0,-z),Vector3(x,0,-z),Vector3.FORWARD]
		2: return [Vector3(x,0,z),Vector3(-x,0,z),Vector3.BACK]
	return [Vector3(x,0,-z),Vector3(x,0,z),Vector3.RIGHT]

func strip(tool:SurfaceTool,side:int,a:Vector2,b:Vector2,color:Color):
	var low:=edge(side,a.x)
	var high:=edge(side,b.x)
	var p:=[low[0]+Vector3.UP*a.y,low[1]+Vector3.UP*a.y,high[1]+Vector3.UP*b.y,high[0]+Vector3.UP*b.y]
	tool.set_color(color)
	for k in [0,1,2,0,2,3]:
		tool.add_vertex(p[k])

func stands():
	var paint:=StandardMaterial3D.new()
	paint.vertex_color_use_as_albedo=true
	paint.vertex_color_is_srgb=true
	paint.shading_mode=BaseMaterial3D.SHADING_MODE_UNSHADED
	paint.cull_mode=BaseMaterial3D.CULL_DISABLED
	fans=shaded(CROWD)
	var person:=spectator()
	var dice:=RandomNumberGenerator.new()
	dice.seed=11
	for side in 4:
		var tool:=SurfaceTool.new()
		tool.begin(Mesh.PRIMITIVE_TRIANGLES)
		strip(tool,side,Vector2(-0.4,0),Vector2(-0.4,rise(0)+0.2),Color("#27313d"))
		for tier in TIERS:
			for row in range(tier[0],tier[1]):
				var y:=rise(row)
				strip(tool,side,Vector2(away(row),y),Vector2(away(row+1),y),Color("#2b3542"))
				strip(tool,side,Vector2(away(row+1),y),Vector2(away(row+1),rise(row+1)),Color("#1d2631"))
		# Between the tiers: a dark passage with a bright rail above it.
		var top:=away(TIERS[0][1])
		strip(tool,side,Vector2(top,rise(18)),Vector2(away(21),rise(18)),Color("#10171f"))
		strip(tool,side,Vector2(away(21),rise(18)),Vector2(away(21),rise(21)-1.),Color("#0c1118"))
		strip(tool,side,Vector2(away(21)-0.1,rise(21)-1.),Vector2(away(21)-0.1,rise(21)+0.3),Color("#d8dfe6"))
		# Back wall and roof.
		strip(tool,side,Vector2(away(36),rise(36)),Vector2(away(36),rise(36)+6.5),Color("#151c25"))
		strip(tool,side,Vector2(away(36),rise(36)+6.5),Vector2(away(12),rise(36)+8.5),Color("#0d131a"))
		strip(tool,side,Vector2(away(12),rise(36)+8.5),Vector2(away(12),rise(36)+9.3),Color("#e9eef2"))
		var node:=MeshInstance3D.new()
		node.mesh=tool.commit()
		node.material_override=paint
		node.cast_shadow=GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
		add_child(node)
		var crowd:=seats(side,person,dice)
		add_child(crowd)
		if side==3:
			near=[node,crowd]

func seats(side:int,person:Mesh,dice:RandomNumberGenerator)->MultiMeshInstance3D:
	var spots:=[]
	for tier in TIERS:
		for row in range(tier[0],tier[1]):
			var line:=edge(side,away(row+0.35))
			var length:float=line[0].distance_to(line[1])
			var along:Vector3=(line[1]-line[0])/length
			for k in int(length/SEAT):
				var s:=(k+0.5)*SEAT
				# Stairs every twelve metres, and a few empty seats.
				if fposmod(s-length*0.5+0.6,12.)<1.2 or dice.randf()<0.05:
					continue
				spots.append([line[0]+along*(s+dice.randf_range(-0.07,0.07))+Vector3.UP*rise(row),line[2]])
	var many:=MultiMesh.new()
	many.transform_format=MultiMesh.TRANSFORM_3D
	many.use_colors=true
	many.use_custom_data=true
	many.mesh=person
	many.instance_count=spots.size()
	var plain:=[Color("#d9dce0"),Color("#20252d"),Color("#5b6470"),Color("#8a7a66"),Color("#27405f"),Color("#6b2f34"),Color("#b9a789"),Color("#3f5a45")]
	for k in spots.size():
		var at:Vector3=spots[k][0]
		var size:=dice.randf_range(0.9,1.08)
		var out:Vector3=spots[k][1]
		many.set_instance_transform(k,Transform3D(Basis(Vector3.UP.cross(-out),Vector3.UP,-out).scaled(Vector3.ONE*size),at))
		# Blue on one half, red on the other, mixed around the middle.
		var red:=dice.randf()>smoothstep(-14.,14.,at.z)
		var own:=dice.randf()<0.62
		var shirt:Color=plain[dice.randi()%plain.size()]
		if own:
			shirt=Color("#d9481f") if red else Color("#2b66d0")
			if dice.randf()<0.18:
				shirt=Color("#eef0f2")
		shirt=shirt.lightened(dice.randf()*0.12).darkened(dice.randf()*0.25)
		many.set_instance_color(k,shirt.srgb_to_linear())
		many.set_instance_custom_data(k,Color(dice.randf(),(1. if red else 0.) if own else 0.6,dice.randf()*dice.randf(),0.))
	var node:=MultiMeshInstance3D.new()
	node.multimesh=many
	node.material_override=fans
	node.cast_shadow=GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	return node

# A seated figure of a few triangles. UV.x tells shirt, hair and skin apart.
func spectator()->Mesh:
	var tool:=SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	block(tool,Vector3(0,0.42,0),Vector3(0.44,0.56,0.24),0.)
	block(tool,Vector3(0,0.82,0.01),Vector3(0.17,0.20,0.18),1.)
	block(tool,Vector3(0,0.92,-0.015),Vector3(0.19,0.10,0.20),0.5)
	return tool.commit()

func block(tool:SurfaceTool,at:Vector3,size:Vector3,part:float):
	# No back and no underside: nobody sees them.
	for way in [Vector3.BACK,Vector3.UP,Vector3.LEFT,Vector3.RIGHT]:
		var u:Vector3=Vector3.RIGHT if absf(way.x)<0.5 else Vector3.BACK
		var v:Vector3=way.cross(u)
		var p:=[]
		for c in [[-1,-1],[1,-1],[1,1],[-1,1]]:
			p.append(at+(way+u*c[0]+v*c[1])*size*0.5)
		tool.set_normal(way)
		tool.set_uv(Vector2(part,0))
		for k in [0,2,1,0,3,2]:
			tool.add_vertex(p[k])

func boards():
	# The words are drawn once, into a picture that repeats along the boards.
	var port:=SubViewport.new()
	port.size=Vector2i(4096,64)
	port.disable_3d=true
	port.render_target_update_mode=SubViewport.UPDATE_ONCE
	add_child(port)
	var colours:=[["#0b3b8f","#ffffff"],["#f2f4f5","#c8102e"],["#0f1720","#bbff65"],["#c8102e","#ffffff"],["#0f7a4a","#ffffff"],["#f7c600","#101820"]]
	for k in SLOGANS.size():
		var back:=ColorRect.new()
		back.position=Vector2(4096./6*k,0)
		back.size=Vector2(4096./6+1,64)
		back.color=Color(colours[k][0])
		port.add_child(back)
		var word:=Label.new()
		word.text=SLOGANS[k]
		word.size=back.size
		word.horizontal_alignment=HORIZONTAL_ALIGNMENT_CENTER
		word.vertical_alignment=VERTICAL_ALIGNMENT_CENTER
		word.add_theme_font_size_override("font_size",42)
		word.add_theme_color_override("font_color",Color(colours[k][1]))
		back.add_child(word)
	leds=shaded(BOARDS)
	leds.set_shader_parameter("words",port.get_texture())
	var x:=wide+7.2
	var z:=deep+5.6
	var corners:=[Vector3(-x,0,z),Vector3(-x,0,-z),Vector3(x,0,-z),Vector3(x,0,z)]
	var tool:=SurfaceTool.new()
	tool.begin(Mesh.PRIMITIVE_TRIANGLES)
	var far:=0.
	for k in 4:
		var a:Vector3=corners[k]
		var b:Vector3=corners[(k+1)%4]
		var to:=far+a.distance_to(b)
		var p:=[[a,far,1.],[b,to,1.],[b+Vector3.UP*BOARD,to,0.],[a+Vector3.UP*BOARD,far,0.]]
		for c in [0,2,1,0,3,2]:
			tool.set_uv(Vector2(p[c][1]/61.,p[c][2]))
			tool.add_vertex(p[c][0])
		far=to
	leds.set_shader_parameter("around",1.)
	var node:=MeshInstance3D.new()
	node.mesh=tool.commit()
	node.material_override=leds
	node.cast_shadow=GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	add_child(node)

# Called for every picture with the time of the match in seconds.
func show_at(clock:float,camera:Camera3D):
	var joy:=[0.,0.]
	for g in goals:
		var since:float=clock-g[0]
		if since>0. and since<11.:
			joy[g[1]]=maxf(joy[g[1]],smoothstep(0.,0.5,since)*(1.-smoothstep(7.,11.,since)))
	fans.set_shader_parameter("clock",clock)
	fans.set_shader_parameter("blue_joy",joy[0])
	fans.set_shader_parameter("red_joy",joy[1])
	leds.set_shader_parameter("clock",clock)
	# The stand behind the camera would only block the view.
	for part in near:
		part.visible=camera.position.x<wide+5. and camera.projection==Camera3D.PROJECTION_PERSPECTIVE
