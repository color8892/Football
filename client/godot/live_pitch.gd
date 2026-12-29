extends Node3D

# Live view of the current fixed-step sample. No replay parsing, future
# trajectory or event plan is needed. All positions are metres.
const Actor=preload("res://live_actor.gd")
# The stadium hides its fourth stand behind the replay camera. Order
# the edges so the near stand is behind our goal (+Z) instead of +X.
class Stadium:
	extends "res://stadium.gd"

	func edge(side:int,far:float)->Array:
		return super.edge((side+3)%4,far)

const CHALK:=Color("#edf5e7")
const GREEN:=Color("#c6ff4a")
const INK:=Color("#092030")
const FLAT:=Vector3(1.,0.,1.)
var squad:Array[Actor]=[]
var camera:Camera3D
var stadium:Stadium
var ball:MeshInstance3D
var shade:MeshInstance3D
var marker:MeshInstance3D
var pointer:MeshInstance3D
var landing:MeshInstance3D
# Dark panels around the twelve vertices of an icosahedron.
# The pitch uses a distant camera, so leave most of the ball white.
const PANELS="""
shader_type spatial;
render_mode unshaded;
varying vec3 local;
void vertex(){ local = NORMAL; }
void fragment(){
	vec3 p = abs(normalize(local));
	vec3 a = p * 0.525731 + p.yzx * 0.850651;
	float panel = max(max(a.x,a.y),a.z);
	float edge = clamp(fwidth(panel),0.005,0.055);
	vec3 bright = vec3(1.0,0.99,0.94);
	ALBEDO = mix(bright,vec3(0.02,0.06,0.13),smoothstep(0.962-edge,0.962+edge,panel));
}
"""
var _field:Node3D
var _wide:float
var _deep:float
var _last_tick:=-1
var _focus:=Vector3.ZERO
var _previous:=Vector3.ZERO
var _lead:=Vector3.ZERO
var _lines:Array[Transform3D]=[]

func setup(pitch:Dictionary):
	if _field!=null:
		_field.free()
		squad.clear()
	_last_tick=-1
	_wide=float(pitch.x)
	_deep=float(pitch.z)
	var n:=int(pitch.n)
	_field=Node3D.new()
	add_child(_field)
	camera=Camera3D.new()
	camera.projection=Camera3D.PROJECTION_ORTHOGONAL
	camera.size=21.
	camera.position=Vector3(0.,27.,32.)
	camera.rotation.x=-atan2(27.,32.)
	_field.add_child(camera)
	camera.current=true
	stadium=Stadium.new(pitch,[])
	_field.add_child(stadium)
	_pitch()
	_light()
	var scene:PackedScene
	if FileAccess.file_exists("res://player.scn") and not OS.get_cmdline_user_args().has("--simple"):
		scene=load("res://player.scn")
	for i in n*2:
		var actor:=Actor.new()
		actor.name="Player%d"%i
		_field.add_child(actor)
		actor.dress(scene,i<n,i%n==0,i%n)
		actor.shadow=_blob(actor,0.36)
		squad.append(actor)
		actor.visible=false
	# The small ground ring shows horizontal position through a high ball.
	var globe:=SphereMesh.new()
	globe.radius=0.11
	globe.height=0.22
	ball=_mesh(_field,globe,Color.WHITE)
	ball.material_override=stadium.shaded(PANELS)
	shade=_blob(_field,0.16)
	landing=_ring(0.31,0.34,CHALK)
	marker=_ring(0.55,0.64,GREEN)
	var cone:=CylinderMesh.new()
	cone.top_radius=0.17
	cone.bottom_radius=0.
	cone.height=0.32
	cone.radial_segments=4
	pointer=_mesh(_field,cone,GREEN)
	pointer.rotation.y=PI/4.
	_field.visible=false

func present(state:Dictionary):
	var frame:Dictionary=state.frame
	if frame.players.size()!=squad.size():
		push_error("Live pitch team size changed. Call setup before presenting the new game.")
		return
	_field.visible=true
	var tick:=int(state.tick)
	var selected:=int(state.selected) if state.get("selected")!=null else -1
	var packets:Dictionary={}
	for sample in frame.get("skeletons",[]):
		packets[int(sample.player)]=sample.points
	for i in squad.size():
		var actor:=squad[i]
		var p:Dictionary=frame.players[i]
		actor.visible=absf(p.points[2][0])<_wide+6.
		if actor.visible:
			actor.stream(p,packets.get(i,[]))
	ball.position=_v(frame.ball)
	if state.has("ball_rotation"):
		var q:Array=state.ball_rotation
		ball.basis=Basis(Quaternion(q[0],q[1],q[2],q[3]).normalized())
	shade.position=ball.position*FLAT+Vector3.UP*0.024
	landing.visible=ball.position.y>0.55
	landing.position=shade.position
	var runner:=ball.position*FLAT
	marker.visible=selected>=0 and selected<squad.size() and squad[selected].visible
	pointer.visible=marker.visible
	if marker.visible:
		var actor:=squad[selected]
		runner=actor.get_bone_global_pose(0).origin*FLAT
		marker.position=runner+Vector3.UP*0.038
		pointer.position=actor.get_bone_global_pose(3).origin+Vector3.UP*0.49
	_track(tick,runner)
	if stadium.is_node_ready():
		for event in state.get("events",[]):
			if event.kind=="goal" and event.get("team") in [0,1]:
				var goal:=[event.tick/120.,int(event.team)]
				if not stadium.goals.has(goal):
					stadium.goals.append(goal)
		stadium.show_at(tick/120.,camera)

# Exponential smoothing at physics time, with no camera roll or yaw.
# Snap to the new scene on a restart and cap the lead at fast crosses.
func _track(tick:int,runner:Vector3):
	var spot:=ball.position*FLAT
	var delta:=spot-_previous
	var dt:=(tick-_last_tick)/120.
	var reset:=_last_tick<0 or dt<0. or dt>0.30 or delta.length()>7.
	if reset:
		_lead=Vector3.ZERO
	elif dt>0.:
		_lead=_lead.lerp((delta*0.18/dt).limit_length(3.2),1.-exp(-7.*dt))
	var reach:=(runner-spot).limit_length(18.)
	var aim:=spot+reach*0.36+_lead
	aim.x=clampf(aim.x,-_wide+4.,_wide-4.)
	aim.z=clampf(aim.z,-_deep+5.,_deep-5.)
	aim.y=0.6+clampf(ball.position.y*0.22,0.,2.)
	_focus=_focus.lerp(aim,1. if reset else 1.-exp(-9.*dt))
	var size:=19.5+minf(9.,reach.length()*0.38+ball.position.y*0.4)
	camera.size=lerpf(camera.size,size,1. if reset else 1.-exp(-4.*dt))
	camera.position=_focus+Vector3(0.,27.,32.)
	_previous=spot
	_last_tick=tick

static func _v(p:Array)->Vector3:
	return Vector3(p[0],p[1],p[2])

func _mesh(parent:Node3D,shape:Mesh,tint:Color)->MeshInstance3D:
	var node:=MeshInstance3D.new()
	node.mesh=shape
	var material:=StandardMaterial3D.new()
	material.shading_mode=BaseMaterial3D.SHADING_MODE_UNSHADED
	material.albedo_color=tint
	if tint.a<1.:
		material.transparency=BaseMaterial3D.TRANSPARENCY_ALPHA
	node.material_override=material
	node.cast_shadow=GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	parent.add_child(node)
	return node

func _blob(parent:Node3D,radius:float)->MeshInstance3D:
	var blob:=SphereMesh.new()
	blob.radius=radius
	blob.height=radius*2.
	blob.rings=4
	blob.radial_segments=16
	var node:=_mesh(parent,blob,Color(0.01,0.045,0.04,0.48))
	node.scale.y=0.02
	return node

func _ring(inner:float,outer:float,tint:Color)->MeshInstance3D:
	var hoop:=TorusMesh.new()
	hoop.inner_radius=inner
	hoop.outer_radius=outer
	hoop.rings=40
	hoop.ring_segments=6
	var node:=_mesh(_field,hoop,tint)
	node.scale.y=0.18
	return node

func _light():
	var sun:=DirectionalLight3D.new()
	sun.rotation=Vector3(-0.99,0.72,0.)
	sun.light_energy=1.15
	sun.light_color=Color("#fff3db")
	sun.shadow_enabled=true
	sun.directional_shadow_max_distance=70.
	_field.add_child(sun)
	var air:=WorldEnvironment.new()
	air.environment=Environment.new()
	air.environment.background_mode=Environment.BG_COLOR
	air.environment.background_color=INK
	air.environment.ambient_light_source=Environment.AMBIENT_SOURCE_COLOR
	air.environment.ambient_light_color=Color("#d4e6fa")
	air.environment.ambient_light_energy=0.74
	_field.add_child(air)

# Batch all chalk, posts and net strands into a single static draw.
func _bar(center:Vector3,size:Vector3,angle:=0.):
	_lines.append(Transform3D(Basis(Vector3.UP,angle)*Basis.from_scale(size),center))

func _arc(center:Vector3,radius:float,mid:float,half:float):
	var count:=maxi(7,ceili(2.*half*radius/0.58))
	for i in count:
		var a:=mid-half+2.*half*(i+0.5)/count
		_bar(center+Vector3(cos(a),0.,sin(a))*radius,Vector3(0.10,0.02,2.*radius*tan(half/count)+0.015),-a)

func _pitch():
	_bar(Vector3.ZERO,Vector3(2.*_wide,0.02,0.10))
	_bar(Vector3.ZERO,Vector3(0.22,0.02,0.22))
	_arc(Vector3.ZERO,9.15,0.,PI)
	var area:=Vector2(13.,12.) if _wide<30. else Vector2(20.16,16.5)
	for d in [-1.,1.]:
		var z:float=d*_deep
		_bar(Vector3(0.,0.,z),Vector3(2.*_wide,0.02,0.1))
		_bar(Vector3(_wide*d,0.,0.),Vector3(0.1,0.02,2.*_deep))
		var spot:=Vector3(0.,0.,z-d*11.)
		_bar(spot,Vector3(0.22,0.02,0.22))
		_arc(spot,9.15,-d*PI/2.,acos((area.y-11.)/9.15))
		for rect in [area,Vector2(9.16,5.5)]:
			_bar(Vector3(0.,0.,z-d*rect.y),Vector3(2.*rect.x,0.02,0.1))
			for s in [-1.,1.]:
				_bar(Vector3(rect.x*s,0.,z-d*rect.y*0.5),Vector3(0.1,0.02,rect.y))
		for s in [-1.,1.]:
			_arc(Vector3(_wide*s,0.,z),1.,atan2(-d,-s),PI/4.)
			_bar(Vector3(s*3.71,1.22,z),Vector3(0.1,2.44,0.1))
			for j in 6:
				_bar(Vector3(s*3.71,1.22,z+d*(j+1)*0.25),Vector3(0.02,2.44,0.02))
			for j in 9:
				_bar(Vector3(s*3.71,j*0.305,z+d*0.75),Vector3(0.02,0.02,1.5))
		_bar(Vector3(0.,2.49,z),Vector3(7.52,0.1,0.1))
		for j in 23:
			_bar(Vector3((j-11)*0.335,1.22,z+d*1.5),Vector3(0.02,2.44,0.02))
			_bar(Vector3((j-11)*0.335,2.44,z+d*0.75),Vector3(0.02,0.02,1.5))
		for j in 9:
			_bar(Vector3(0.,j*0.305,z+d*1.5),Vector3(7.42,0.02,0.02))
	var batch:=MultiMesh.new()
	batch.transform_format=MultiMesh.TRANSFORM_3D
	var unit:=BoxMesh.new()
	var paint:=StandardMaterial3D.new()
	paint.shading_mode=BaseMaterial3D.SHADING_MODE_UNSHADED
	paint.albedo_color=CHALK
	unit.material=paint
	batch.mesh=unit
	batch.instance_count=_lines.size()
	for i in _lines.size():
		batch.set_instance_transform(i,_lines[i])
	var chalk:=MultiMeshInstance3D.new()
	chalk.multimesh=batch
	chalk.cast_shadow=GeometryInstance3D.SHADOW_CASTING_SETTING_OFF
	_field.add_child(chalk)
	_lines.clear()
