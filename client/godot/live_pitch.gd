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
const AMBER:=Color("#ffc15c")
const FLAT:=Vector3(1.,0.,1.)
var squad:Array[Actor]=[]
var camera:Camera3D
var stadium:Stadium
var ball:MeshInstance3D
var shade:MeshInstance3D
var marker:MeshInstance3D
var pointer:MeshInstance3D
var landing:MeshInstance3D
# Shown with F3: who follows the model, and where the ball comes down to head height.
var plan_shown:=false
var chosen:MeshInstance3D
var meeting:MeshInstance3D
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
var _overview_until:=-1
var _focus:=Vector3.ZERO
var _previous:=Vector3.ZERO
var _lead:=Vector3.ZERO
var _lines:Array[Transform3D]=[]

func setup(pitch:Dictionary):
	if _field!=null:
		_field.free()
		squad.clear()
	_last_tick=-1
	_overview_until=-1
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
	chosen=_ring(0.74,0.84,AMBER)
	meeting=_ring(0.42,0.52,AMBER)
	chosen.visible=false
	meeting.visible=false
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
	var balance:Array=frame.get("balance",[])
	var drives:Dictionary={}
	for drive in frame.get("drives",[]):
		drives[int(drive.player)]=drive.state
	for i in squad.size():
		var actor:=squad[i]
		var p:Dictionary=frame.players[i]
		actor.visible=absf(p.points[2][0])<_wide+6.
		if actor.visible:
			actor.stream(p,packets.get(i,[]),float(balance[i]) if i<balance.size() else 1.0,drives.get(i,""),tick)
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
	plan(state)
	if tick<_last_tick:
		_overview_until=-1
	for event in state.get("events",[]):
		if event.kind=="kickoff":
			# Establish both wings before the first receiver is selected.
			_overview_until=tick+84
	var attack:=float(state.get("attack_z",0.))
	var on_wing:bool=marker.visible and frame.get("owner")==selected and squad.size()==22 \
		and absf(ball.position.x)>0.42*_wide and ball.position.z*attack>_deep-35.
	_track(tick,runner,attack if on_wing else 0.)
	if stadium.is_node_ready():
		for event in state.get("events",[]):
			if event.kind=="goal" and event.get("team") in [0,1]:
				var goal:=[event.tick/120.,int(event.team)]
				if not stadium.goals.has(goal):
					stadium.goals.append(goal)
		stadium.show_at(tick/120.,camera)

func plan(state:Dictionary):
	var pair=state.get("pair")
	var on:bool=plan_shown and pair!=null and pair.on
	var who:=int(pair.runner) if on and pair.runner!=null else -1
	chosen.visible=who>=0 and who<squad.size() and squad[who].visible
	if chosen.visible:
		chosen.position=squad[who].get_bone_global_pose(0).origin*FLAT+Vector3.UP*0.034
	meeting.visible=on and pair.landing!=null
	if meeting.visible:
		meeting.position=Vector3(pair.landing[0],0.03,pair.landing[1])

# Fit the ball and selected player in the actual orthographic projection.
# Ground depth contributes less screen height than a high ball does.
func _plane(p:Vector3)->Vector2:
	return Vector2(p.x,p.dot(camera.basis.y))

# Closest centre that fits the two extremes. If the span exceeds the zoom
# limit, let the HUD mark the runner and keep the ball in the safe area.
static func _fit(center:Vector2,lo:Vector2,hi:Vector2,pad:Vector2)->Vector2:
	var minimum:=hi-pad
	var maximum:=lo+pad
	return Vector2(clampf(center.x,minimum.x,maximum.x) if minimum.x<=maximum.x else center.x,
		clampf(center.y,minimum.y,maximum.y) if minimum.y<=maximum.y else center.y)

func _track(tick:int,runner:Vector3,wing_attack:float):
	var spot:=ball.position*FLAT
	var delta:=spot-_previous
	var dt:=(tick-_last_tick)/120.
	var reset:=_last_tick<0 or dt<0. or dt>0.30 or delta.length()>7.
	if reset:
		_lead=Vector3.ZERO
	elif dt>0.:
		_lead=_lead.lerp((delta*0.18/dt).limit_length(3.2),1.-exp(-7.*dt))

	var viewport:=get_viewport().get_visible_rect().size
	var safe:=Vector2(0.43*viewport.x/viewport.y,0.35)
	var airborne:=_plane(ball.position)
	var ground:=_plane(spot)
	var low:=ground.min(_plane(runner))
	var high:=airborne.max(_plane(pointer.position if marker.visible else runner))
	# Before release the winger and the ball occupy nearly the same point.
	# Keep the far post and the central cutback lane visible for aiming.
	if wing_attack!=0.:
		var far_post:=_plane(Vector3(-signf(spot.x)*6.,2.4,wing_attack*_deep))
		var cutback:=_plane(Vector3(0.,0.,wing_attack*(_deep-18.)))
		low=low.min(far_post).min(cutback)
		high=high.max(far_post).max(cutback)
	var span:=high-low
	var reach:=(runner-spot).limit_length(18.)
	var base:=19.5+minf(8.,reach.length()*0.30+ball.position.y*0.4)
	var size:=minf(35.,maxf(base,maxf(span.x/safe.x,span.y/safe.y)*0.53))
	if tick<_overview_until:
		size=maxf(size,0.9*_wide)
	# A change of player can move the target by half a pitch in one tick.
	# Limit both the pan and the zoom; zoom in more slowly than we open out.
	if reset:
		camera.size=size
	else:
		var rate:=7. if size>camera.size else 3.5
		var zoom:=lerpf(camera.size,size,1.-exp(-rate*dt))
		camera.size=move_toward(camera.size,zoom,35.*dt)
	var aim:=spot+reach*0.36+_lead
	aim.x=clampf(aim.x,-_wide+4.,_wide-4.)
	aim.z=clampf(aim.z,-_deep+5.,_deep-5.)
	aim.y=0.6+clampf(ball.position.y*0.22,0.,2.)
	var desired:=_fit(_plane(aim),low,high,safe*size)
	var center:=desired
	if not reset:
		var current:=_plane(_focus)
		center=current.move_toward(current.lerp(desired,1.-exp(-9.*dt)),34.*dt)
	# The flight always takes priority, even during a switch or a restart.
	var pad:=safe*camera.size
	center=_fit(center,ground,airborne,pad)
	center=center.clamp(airborne-pad,airborne+pad)
	_focus=Vector3(center.x,0.6,(center.y-0.6*camera.basis.y.y)/camera.basis.y.z)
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
