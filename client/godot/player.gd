extends Skeleton3D

# The baked channels are model-space joint positions, +Z forward. The replay
# clock, not wall time, drives every sample, including seeks and slow motion.
const NAMES = ["Hips","Chest","Neck","Head","LeftArm","LeftForeArm","LeftHand",
	"RightArm","RightForeArm","RightHand","LeftThigh","LeftShin","LeftBoot",
	"RightThigh","RightShin","RightBoot"]
const PARENTS = [-1,0,1,2,1,4,5,1,7,8,0,10,11,0,13,14]
const NAVY = Color("#152338")
const WHITE = Color("#fcfcf0")
const SKIN = Color("#c48153")
const HAIR = Color("#291e24")
var library: Dictionary
var lengths := []
var pieces := []
var skull_mesh: MeshInstance3D
var sole_meshes := []
var paths := []
var takeoff: float
var landing: float
var strike: float
var stature: float
var defending: bool
var shot_side := 0.0
var kick_delay := 0.0
var toe_y := 0.015
var weights := Vector4.ZERO


func trim_color()->Color:
	return Color("#80e2ff") if defending else Color("#ffe388")

func setup(bank: Dictionary, blue: bool):
	library = bank
	defending = blue
	for i in NAMES.size():
		lengths.append(1.0)
		add_bone(NAMES[i])
		set_bone_parent(i,PARENTS[i])
	var shirt := Color("#3986ff") if blue else Color("#ff5922")
	var trim := trim_color()
	# Each piece has a rigid bone binding. Long bones use unit length along Y.
	tube(0,0.15,0.19,0.95,0.46,shirt,0.69)
	tube(0,0.195,0.158,0.35,0.04,NAVY,0.74)
	tube(1,0.22,0.085,1.0,0.44,shirt,0.62)
	tube(1,0.19,0.17,0.14,0.29,trim,0.69)
	tube(2,0.067,0.061,1.1,0.48,SKIN)
	oval(3,Vector3.ZERO,Vector3(0.196,0.23,0.21),SKIN)
	oval(3,Vector3(0,0.064,-0.012),Vector3(0.212,0.126,0.211),HAIR)
	oval(3,Vector3(0,-0.006,0.099),Vector3(0.036,0.044,0.034),SKIN)
	for i in [4,7]:
		tube(i,0.077,0.048,1.03,0.5,SKIN)
		tube(i,0.094,0.072,0.60,0.22,shirt)
		tube(i,0.076,0.075,0.10,0.51,trim)
		tube(i+1,0.053,0.032,1.05,0.49,SKIN)
		oval(i+2,Vector3(0,0.04,0),Vector3(0.081,0.148,0.076),SKIN)
	for i in [10,13]:
		tube(i,0.102,0.065,1.04,0.50,SKIN)
		tube(i,0.113,0.097,0.58,0.21,NAVY)
		tube(i,0.099,0.098,0.045,0.49,trim)
		tube(i+1,0.066,0.041,1.04,0.49,WHITE)
		tube(i+1,0.068,0.064,0.12,0.12,shirt)
		oval(i+2,Vector3(0,-0.015,0.049),Vector3(0.119,0.11,0.271),NAVY)
		oval(i+2,Vector3(0,-0.048,0.049),Vector3(0.122,0.044,0.273),trim)

func piece(id:int, shape:PrimitiveMesh, pos:Vector3, size:Vector3, color:Color):
	var m := MeshInstance3D.new()
	m.mesh=shape
	var mat := StandardMaterial3D.new()
	mat.albedo_color=color
	mat.shading_mode=BaseMaterial3D.SHADING_MODE_UNSHADED
	m.material_override=mat
	add_child(m)
	pieces.append([id,m,Transform3D(Basis.from_scale(size),pos)])
	if id==3 and pos==Vector3.ZERO:
		skull_mesh=m
	if id in [12,15] and color==trim_color():
		sole_meshes.append(m)

func oval(id:int,pos:Vector3,size:Vector3,color:Color):
	var sphere := SphereMesh.new()
	sphere.radial_segments=12
	sphere.rings=7
	piece(id,sphere,pos,size,color)

func tube(id:int,bottom:float,top:float,length:float,center:float,color:Color,depth:=1.0):
	var cylinder := CylinderMesh.new()
	cylinder.height=length
	cylinder.top_radius=top
	cylinder.bottom_radius=bottom
	cylinder.radial_segments=12
	piece(id,cylinder,Vector3.UP*center,Vector3(1,1,depth),color)

func vec(a:Array)->Vector3:
	return Vector3(a[0],a[1],a[2])

func toe_position(side:int)->Vector3:
	return get_bone_global_pose(12+side*3)*Vector3(0,toe_y,0.11)

func bind_ground(data:Dictionary,idx:int):
	shot_side=0.0
	if data.ground.has("timing_ms") and not defending:
		shot_side=(-1.0 if data.ground.right else 1.0)*clampf(data.ground.swing/20.,0.0,1.0)
	kick_delay=data.ground.get("timing_ms",0)*0.001
	stature=1.0
	takeoff=5.0
	landing=6.0
	strike=5.5
	var travel:=0.0
	var previous:=vec(data.frames[0].players[idx].feet)
	for frame in data.frames:
		var p=frame.players[idx]
		var feet:=vec(p.feet)
		travel+=feet.distance_to(previous)
		previous=feet
		var guard:=0.0
		if frame.players.size()==2:
			var gap:=feet.distance_to(vec(frame.players[1-idx].feet))
			guard=(1.-smoothstep(0.54,1.04,gap))*(0.8 if defending else data.ground.get("brace",0.5))
		paths.append({"feet":feet,"speed":vec(p.velocity).length(),"distance":travel,
			"face":vec(p.face),"balance":p.balance,"brace":guard,"toes":p.toes})

func bind_clip(data:Dictionary):
	paths.clear()
	toe_y=-0.025 if data.has("ground") and data.ground.has("swing") else 0.015
	var idx := int(defending)
	if data.has("ground"):
		bind_ground(data,idx)
		return
	var duel:bool=data.outcome.has("duel")
	var spec:Dictionary=data.cross.duel.players[idx] if duel else data.cross
	var stats:Dictionary=data.outcome.duel.jumps[idx] if duel else {}
	stature=spec.get("height",1.80)/1.80
	takeoff=spec.jump_ms*0.001
	var air:float=2.0*stats.get("takeoff_speed",spec.get("jump_speed",3.3))/9.81
	landing=takeoff+air
	strike=takeoff+air*0.5
	if duel:
		for touch in data.outcome.duel.touches:
			if touch.part=="head" and (touch.player=="defender")==defending:
				strike=touch.impact.time_s
				break
	elif data.outcome.get("impact")!=null:
		strike=data.outcome.impact.time_s
	var forward := Vector3.BACK if defending else Vector3.FORWARD
	var distance := 0.0
	var facing := forward
	var previous := Vector3.ZERO
	var pressure := 0.0
	var pace: float = spec.get("run",0.0)
	for i in data.frames.size():
		var f:Dictionary=data.frames[i]
		var t:float=float(i)/data.hz-takeoff
		var feet:=Vector3(0,maxf(0,4.905*t*(air-t)),f.get("base_z",0.32))
		var balance:=1.0
		var brace:=0.0
		if duel:
			var p:Dictionary=f.players[idx]
			feet=vec(p.feet)
			balance=p.balance
			var gap := (feet-vec(f.players[1-idx].feet))*Vector3(1,0,1)
			brace=(1.-smoothstep(0.54,1.04,gap.length()))*(0.45+0.55*spec.brace)
		var step := (feet-previous)*Vector3(1,0,1) if i>0 else Vector3.ZERO
		distance+=step.length()
		var speed:float=step.length()*data.hz
		if i>0:
			pace=lerpf(pace,speed,0.30)
		var approach:=smoothstep(0.5,2.2,speed)*(1.-smoothstep(-0.26,0.0,t))
		var desired := forward.lerp(step.normalized(),approach)
		if desired.length()>0.01:
			facing=facing.rotated(Vector3.UP,clampf(facing.signed_angle_to(desired.normalized(),Vector3.UP),-0.085,0.085))
		pressure=lerpf(pressure,brace,0.15)
		paths.append({"feet":feet,"speed":pace,"distance":distance,"face":facing,"brace":pressure,"balance":balance})
		previous=feet

func sample_clip(key:String, phase:float)->PackedVector3Array:
	var frames:Array=library[key].samples
	var f:=clampf(phase,0,1)*(frames.size()-1)
	return blend(frames[int(f)],frames[mini(int(f)+1,frames.size()-1)],f-int(f))

func blend(a:PackedVector3Array,b:PackedVector3Array,w:float)->PackedVector3Array:
	var out:=a.duplicate()
	for i in a.size():
		out[i]=a[i].lerp(b[i],w)
	return out

func bone(id:int, start:Vector3, axes:Basis):
	var world:=Transform3D(axes,start)
	var parent:=get_bone_parent(id)
	set_bone_pose(id,world if parent<0 else get_bone_global_pose(parent).affine_inverse()*world)

func link(id:int,start:Vector3,finish:Vector3,face:Vector3):
	var direction:=finish-start
	var x:=direction.cross(face).normalized()
	if x.length_squared()<0.5:
		x=direction.cross(Vector3.UP).normalized()
	lengths[id]=direction.length()
	bone(id,start,Basis(x,direction.normalized(),x.cross(direction.normalized())))

# Analytic two-link solve with a mocap pole vector. No previous-frame state.
func joint(start:Vector3,end:Vector3,pole:Vector3,length:float)->Vector3:
	var axis:=(end-start).normalized()
	var bend:=(pole-axis*axis.dot(pole)).normalized()
	return (start+end)*0.5+bend*sqrt(maxf(0.0001,length*length-start.distance_squared_to(end)*0.25))

func pose(cursor:float, hz:float, center:Vector3):
	var i:=int(cursor)
	var a:Dictionary=paths[i]
	var b:Dictionary=paths[mini(i+1,paths.size()-1)]
	var u:=cursor-i
	var feet:Vector3=a.feet.lerp(b.feet,u)
	var t:=cursor/hz
	var travel:=lerpf(a.distance,b.distance,u)
	var speed:=lerpf(a.speed,b.speed,u)
	var contact:=lerpf(a.brace,b.brace,u)
	var loss:=1.-lerpf(a.balance,b.balance,u)
	var face:Vector3=a.face.lerp(b.face,u).normalized()
	var right:=Vector3.UP.cross(face)
	var basis3:=Basis(right,Vector3.UP,face)
	var airborne:=smoothstep(takeoff-0.24,takeoff,t)*(1.-smoothstep(landing,landing+0.32,t))
	var strike_w:=smoothstep(strike-0.22,strike-0.04,t)*(1.-smoothstep(strike+0.06,strike+0.27,t))
	var run:=smoothstep(0.14,1.9,speed)*(1.-airborne)
	weights=Vector4(run,contact,airborne,strike_w)
	var slow:=sample_clip("jog",fposmod(travel/library.jog.stride,1.0))
	var fast:=sample_clip("run",fposmod(travel/library.run.stride,1.0))
	var stride:=blend(slow,fast,smoothstep(2.4,4.1,speed))
	var body:=blend(sample_clip("idle",t/library.idle.duration),stride,run)
	# Remap the captured launch and landing to the actual ballistic interval.
	var jt:=remap(t,takeoff,landing,0.74,1.30)
	if t<takeoff:
		jt=0.74+(t-takeoff)*1.7
	elif t>landing:
		jt=1.30+(t-landing)*1.6
	var jump:=sample_clip("jump",jt/library.jump.duration)
	var header:=sample_clip("header",(0.91+(t-strike)*1.7)/library.header.duration)
	body=blend(body,jump,airborne)
	for k in range(1,11):
		body[k]=(body[k]-body[0]).lerp(header[k]-header[0],strike_w*0.72)+body[0]
	var crouch:=smoothstep(takeoff-0.24,takeoff-0.085,t)*(1.-smoothstep(takeoff-0.085,takeoff,t))
	var absorb:=smoothstep(landing-0.055,landing+0.07,t)*(1.-smoothstep(landing+0.07,landing+0.32,t))
	var tuck:=smoothstep(0.0,0.26,feet.y)
	var wide:=contact*(1.-tuck)
	var hip:=feet+Vector3.UP*stature*(0.92-0.065*wide-0.105*crouch-0.13*absorb-0.045*loss+clampf(body[0].y-0.96,-0.05,0.03)*0.65)
	# Preserve the physics targets by lowering the pelvis within leg reach.
	var anchors:Array[Vector3]=[]
	if a.has("toes"):
		for j in 2:
			var toe:=vec(a.toes[j]).lerp(vec(b.toes[j]),u)
			var target:=toe-face*0.11-Vector3.UP*toe_y
			anchors.append(target)
			var delta:=target-hip-right*(1.-2.*j)*0.095
			hip.y=minf(hip.y,target.y+sqrt(maxf(0.,0.89**2-delta.x**2-delta.z**2)))
	var kick:=0.0
	var rotation_y:=0.0
	if toe_y<0 and not defending:
		var swing_time:=t-kick_delay
		kick=smoothstep(0.22,0.55,swing_time)*(1.-smoothstep(0.69,1.03,swing_time))
		# Counter-rotate the shoulders through the plant, then unwind.
		rotation_y=shot_side*kick*lerpf(-0.29,0.35,smoothstep(0.46,0.74,swing_time))
	var shoulders:=Basis(Vector3.UP,rotation_y)*basis3
	var chest:=hip.lerp(center,0.59)+basis3*Vector3(body[1].x-body[0].x,0,body[1].z-body[0].z)*0.48
	chest+=face*0.05*kick
	chest-=face*(0.045*wide+0.055*loss)
	var neck:=chest.lerp(center,0.58)
	link(0,hip,chest,face)
	link(1,chest,neck,face)
	link(2,neck,center,face)
	var head_axis:Vector3=(body[4]-body[3]).normalized()
	var pitch:=atan2(head_axis.z,head_axis.y)+0.42*strike_w*tanh((t-strike)*18.)
	var twist:=clampf((center-feet).dot(right)*2.6,-0.65,0.65)
	bone(3,center,basis3*Basis(Vector3.UP,twist)*Basis(Vector3.RIGHT,pitch))
	var soles:=[maxf(0,body[13].y-body[0].y+0.85),maxf(0,body[17].y-body[0].y+0.85)]
	var support:=minf(soles[0],soles[1])
	for side in 2:
		var sign_x:=1.0-side*2.
		var arm:=4+side*3
		var src:=5+side*3
		var shoulder:=chest+shoulders.x*sign_x*0.19*stature+Vector3.UP*0.045
		var upper:=shoulders*(body[src+1]-body[src]).normalized()
		var lower:=shoulders*(body[src+2]-body[src+1]).normalized()
		var guard:=maxf(wide*(1.-strike_w*0.6),kick*0.78)
		var elbow:=shoulder+upper.lerp((right*sign_x-face*0.45-Vector3.UP*0.5).normalized(),guard).normalized()*0.30*stature
		var wrist:=elbow+lower.lerp((face+Vector3.UP*0.35).normalized(),guard).normalized()*0.26*stature
		link(arm,shoulder,elbow,face)
		link(arm+1,elbow,wrist,face)
		bone(arm+2,wrist,Basis(Quaternion(Vector3.UP,(wrist-elbow).normalized())))
		var leg:=10+side*3
		src=11+side*4
		var socket:=hip+right*sign_x*0.095*stature
		var local:=body[src+2]-body[0]
		var lift:float=lerpf((soles[side]-support)*run,clampf(soles[side],0,0.38),tuck)
		var lateral:=sign_x*(0.145+wide*0.105)+local.x*0.25
		var ankle:=feet+basis3*Vector3(lateral,0,clampf(local.z,-0.42,0.42))*stature+Vector3.UP*(0.070+lift*stature)
		# Shorten an overextended stride horizontally, never stretch the shin.
		var reach:=sqrt(maxf(0,pow(0.903*stature,2)-pow(socket.y-ankle.y,2)))
		var horizontal:=((ankle-socket)*Vector3(1,0,1)).limit_length(reach)
		ankle=Vector3(socket.x+horizontal.x,ankle.y,socket.z+horizontal.z)
		if not anchors.is_empty():
			ankle=anchors[side]
		var pole:Vector3=(body[src+1]-body[src]).normalized()
		var knee:=joint(socket,ankle,face+right*sign_x*(0.15+wide*0.45)+basis3*pole*0.25,0.452*stature)
		link(leg,socket,knee,face)
		link(leg+1,knee,ankle,face)
		bone(leg+2,ankle,basis3 if not anchors.is_empty() else basis3*Basis(Vector3.UP,sign_x*0.12))
	for p in pieces:
		p[1].transform=get_bone_global_pose(p[0])*Transform3D(Basis.from_scale(Vector3(1,lengths[p[0]],1)),Vector3.ZERO)*p[2]

var metrics := {}
var previous := []

func reset_metrics():
	metrics={"head_error":0.0,"ground_error":0.0,"min_sole":10.0,"max_step":0.0,"max_leg":0.0,"run_stride":0.0,"stance":0.0,
		"run":0,"brace":0,"flight":0,"landing":0,"head_swing":0.0,"knee_bend":0.0,"tuck":0.0}
	previous=[]

func measure(i:int,hz:float,expected:Vector3)->bool:
	var joints:=[]
	for id in get_bone_count():
		var xf:=get_bone_global_pose(id)
		if not xf.is_finite() or absf(xf.basis.determinant()-1.0)>0.001:
			push_error("Invalid bone "+get_bone_name(id))
			return false
		joints.append(xf.origin)
		if not previous.is_empty():
			metrics.max_step=maxf(metrics.max_step,xf.origin.distance_to(previous[id]))
	previous=joints
	metrics.head_error=maxf(metrics.head_error,expected.distance_to(joints[3]))
	var floor_y:float=paths[i].feet.y
	if skull_mesh.position.distance_to(expected)>0.00001 or sole_meshes.size()!=2:
		return false
	var lowest:=INF
	for sole in sole_meshes:
		var bottom:Vector3=sole.transform*Vector3(0,-0.5,0)
		lowest=minf(lowest,bottom.y)
	metrics.min_sole=minf(metrics.min_sole,lowest)
	if floor_y<0.0001:
		metrics.ground_error=maxf(metrics.ground_error,absf(lowest))
	if weights.x>0.55:
		metrics.run+=1
		metrics.run_stride=maxf(metrics.run_stride,absf((joints[12]-joints[15]).dot(paths[i].face)))
	if weights.y>0.5 and floor_y==0:
		metrics.brace+=1
		metrics.stance=maxf(metrics.stance,absf((joints[12]-joints[15]).dot(Vector3.UP.cross(paths[i].face))))
	if floor_y>0.05:
		metrics.flight+=1
		metrics.tuck=maxf(metrics.tuck,lowest-floor_y)
	var time:=i/hz
	if time>landing and time<landing+0.22:
		metrics.landing+=1
		metrics.knee_bend=maxf(metrics.knee_bend,0.92*stature-joints[0].y)
	if absf(time-strike)<0.13:
		var facing:Vector3=paths[i].face
		var tilt:=get_bone_global_pose(3).basis.y.dot(facing)
		if not metrics.has("first_tilt"):
			metrics.first_tilt=tilt
		metrics.head_swing=maxf(metrics.head_swing,absf(tilt-metrics.first_tilt))
	for id in [10,11,13,14]:
		metrics.max_leg=maxf(metrics.max_leg,lengths[id]/stature)
	return true

# Version 3 keeps the collision centres in world space, including through falls.
# The marker order must match ground/play::PARTS.
func play_marker(index:int)->Vector3:
	if index in [3,4]:
		return toe_position(index-3)
	return get_bone_global_pose([3,1,0,12,15,6,9][index]).origin

func pose_play(a:Dictionary,b:Dictionary,u:float,time:float):
	var targets:Array[Vector3]=[]
	for j in 7:
		targets.append(vec(a.points[j]).lerp(vec(b.points[j]),u))
	var face:=vec(a.face).lerp(vec(b.face),u).normalized()
	var across:=Vector3.UP.cross(face)
	var torso_axis:Vector3=(targets[0]-targets[2]).normalized()
	var lateral:=across.slide(torso_axis).normalized()
	var front:=lateral.cross(torso_axis).normalized()
	var neck:Vector3=targets[0]-torso_axis*0.19
	link(0,targets[2],targets[1],front)
	link(1,targets[1],neck,front)
	link(2,neck,targets[0],front)
	bone(3,targets[0],Basis(lateral,torso_axis,front))
	var clip:="jog" if a.phase in ["run","dribble","rebound","race","carry","press","near","far","retreat","support","mark","overlap","cover","finish","show","contain","drive","spot","drop","cut","burst"] else "idle"
	var phase:=fposmod(time/library[clip].duration,1.)
	if a.phase in ["rise","descend","land"]:
		clip="jump"
		phase=0.56 if a.phase=="rise" else (0.73 if a.phase=="descend" else 0.86)
	var body:=sample_clip(clip,phase)
	toe_y=0.015 if a.boot>0.05 else -0.025
	for j in 2:
		var x:=1.-2.*j
		var shoulder:Vector3=targets[1]+lateral*0.19*x
		var wrist:Vector3=targets[5+j]
		var elbow:=joint(shoulder,wrist,lateral*x-torso_axis*0.46,0.32)
		var arm:=4+3*j
		link(arm,shoulder,elbow,front)
		link(arm+1,elbow,wrist,front)
		bone(arm+2,wrist,Basis(Quaternion(Vector3.UP,(wrist-elbow).normalized())))
		var hip:Vector3=targets[2]+across*x*0.095
		var boot_basis:=Basis(across,Vector3.UP,face)
		var ankle:Vector3=targets[j+3]-boot_basis*Vector3(0,toe_y,0.11)
		var src:=11+j*4
		var pole:=face+across*x*0.18+boot_basis*(body[src+1]-body[src])*0.35
		pole+=Vector3.UP*0.95*(1.0-smoothstep(0.25,0.85,hip.y))
		var knee:=joint(hip,ankle,pole,0.452)
		var leg:=10+3*j
		link(leg,hip,knee,face)
		link(leg+1,knee,ankle,face)
		bone(leg+2,ankle,boot_basis)
	for item in pieces:
		item[1].transform=get_bone_global_pose(item[0])*Transform3D(Basis.from_scale(Vector3(1,lengths[item[0]],1)),Vector3.ZERO)*item[2]
