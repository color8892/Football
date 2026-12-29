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
	var clip:="jog" if a.phase in ["run","dribble","rebound","race","carry","press","near","far","retreat","support","mark","overlap","cover","finish","show","contain","drive","spot","drop","cut","burst","break","shield","feint","beat","rush","check","turn","surge","charge","sweep","early"] else "idle"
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

# Mirror image of a captured frame: the other foot, the other side.
func mirrored(body:PackedVector3Array)->PackedVector3Array:
	var out:=body.duplicate()
	for i in body.size():
		var from:=i
		if i>=5 and i<=10:
			from=i+3 if i<8 else i-3
		elif i>=11:
			from=i+4 if i<15 else i-4
		out[i]=body[from]*Vector3(-1,1,1)
	return out

const Language=preload("res://body_language.gd")
const DuelPose=preload("res://duel_pose.gd")
const BodyIK=preload("res://whole_body.gd")
const Diving=preload("res://diving_header.gd")
const Pressure=preload("res://pressure.gd")
const Contest=preload("res://contest.gd")
const Aerial=preload("res://aerial.gd")
const FIT = 0.94
const KeeperAir=preload("res://keeper_air.gd")
const NeckTracking=preload("res://neck_tracking.gd")
const FullBody=preload("res://full_body.gd")
const ActiveFall=preload("res://active_fall.gd")
var palms:=Vector2.ZERO
const JOINT_COUNT = 19
const LIMB = 0.452

# One frame of a match. The physics decides where a player is and where the
# ball is met; the captured clip decides how the rest of the body moves.
func pose_match(a:Dictionary,b:Dictionary,u:float,cursor:float,plan,idx:int):
	var move=plan.current(idx,cursor)
	palms=Vector2.ZERO
	if move!=null and move.has("fall"):
		ActiveFall.prepare(self,plan,idx,move.fall)
	pose_target(a,b,u,cursor,plan,idx,move)
	if move!=null and move.has("keeper_air"):
		KeeperAir.apply(self,plan,idx,cursor,move)
	if move!=null and move.has("neck_track"):
		NeckTracking.apply(self,plan,move,cursor)
	if move!=null and move.has("fall"):
		ActiveFall.apply(self,plan,idx,cursor,move.fall)
	elif idx<plan.air_landings.size() and plan.air_landings[idx].has(int(cursor)):
		Aerial.Landing.apply(self,plan,idx,cursor,plan.air_landings[idx][int(cursor)])
	show_pieces()

func pose_target(a:Dictionary,b:Dictionary,u:float,cursor:float,plan,idx:int,move):
	var targets:Array[Vector3]=[]
	var contact:bool=u>0. and plan.impacts.has(int(cursor))
	for j in 7:
		var start:=vec(a.points[j])
		var end:=vec(b.points[j])
		targets.append(plan.marker_at(start,end,int(cursor),u,idx,j) if contact else start.lerp(end,u))
	var face:=vec(a.face).lerp(vec(b.face),u).normalized()
	var across:=Vector3.UP.cross(face)
	var turned:=Basis(across,Vector3.UP,face)
	var keeper:bool=idx%int(plan.count)==0
	# Outfield players run on recorded movement where the match was matched to
	# it. The physics takes over wherever the ball or an opponent is met.
	var drive:Vector3=plan.live.at(idx,cursor)
	var joints:PackedVector3Array=plan.full.sample(idx,int(cursor),u)
	if not joints.is_empty():
		drive.y=maxf(drive.y,plan.full.transfer(idx,int(cursor),u))
	var support:=Vector4.ZERO
	if plan.support!=null and not joints.is_empty() and (move==null or move.has("flight")):
		support=plan.support.at(idx,int(cursor),u)
		# Ease out of matched running before the last plant and back into
		# the matched stride only after the physical landing.
		drive.x=maxf(drive.x,support.x)
		drive.y=maxf(drive.y,maxf(support.y,support.z))
	var muscle:float=0. if joints.is_empty() else plan.full.influence(idx,int(cursor),u,drive)
	var recorded:bool=plan.recorded!=null and not keeper
	free_legs=0.
	free_trunk=0.
	var stand:PackedVector3Array
	if recorded:
		var f:=int(cursor)
		var g:=f if u<=0. else f+1
		stand=plan.recorded.pose(f,g,u,idx)
		var tied:Vector2=plan.recorded.tied(f,g,u,idx)
		var calm:float=1.-plan.nearness(idx,cursor)
		free_legs=(1.-tied.x)*calm*(1.-drive.y)
		free_trunk=(1.-tied.y)*calm*(1.-drive.x)
		var middle:=targets[2]*Vector3(1,0,1)
		for j in 3:
			var from:Vector3=[stand[3].lerp(stand[4],0.5),stand[1],stand[0]][j]
			targets[j]=targets[j].lerp(middle+turned*from,free_trunk)
		for j in JOINT_COUNT:
			stand[j]/=FIT
	else:
		stand=locomotion(plan,cursor,idx,keeper)
	if move!=null and move.has("plunge"):
		active=0.
		wary=0.
		Diving.pose(self,targets,face,move,cursor,stand)
		return
	var gait:Array=plan.gaits[idx][int(cursor)]
	var rush:float=gait[1]
	var heading:Vector3=face.rotated(Vector3.UP,gait[2])
	var body:=stand
	var w:=0.0
	var shift:=Vector3.ZERO
	var aerial:bool=move!=null and (move.has("flight") or move.has("look_in"))
	if move!=null:
		w=plan.weight(move,cursor)
		if aerial:
			body=Aerial.sample(self,move,cursor)
		else:
			body=sample_clip(move.clip,(move.key+(cursor-move.at)/30.*move.rate)/library[move.clip].duration)
		if move.mirror:
			body=mirrored(body)
		shift=move.shift*w
	active=w
	wary=plan.alert(idx,cursor) if keeper else 0.
	if move!=null and move.sink>0.:
		var low:=minf(body[14].y,body[18].y)*FIT-0.03
		shift.y=-clampf(low,0.,move.sink)
	var root:=vec(a.points[2]).lerp(vec(b.points[2]),u)*Vector3(1,0,1)+shift
	var pinned:Array=plan.grip(idx,cursor) if move!=null else [0.,0.,0.,0.,0.,0.,0.]
	var held:Array=pinned.duplicate() if move!=null else pinned
	# A keeper leaping to collect a cross has a ballistic root already.
	# Retain the clip's knee bend, but follow the actual torso and gloves.
	if keeper and move!=null and move.part>=5:
		var leap:=smoothstep(0.94,1.16,targets[2].y)
		var upper:=KeeperAir.weight(move.keeper_air,cursor) if move.has("keeper_air") else leap
		for j in [0,1,2,5,6]:
			held[j]=maxf(held[j],upper)
		for j in [3,4]:
			held[j]=maxf(held[j],0.65*leap)
	var tuck:=0.
	var pressure:=Pressure.at(plan.pressure,idx,cursor)*(1.-w)
	var pair:=DuelPose.at(plan.duels,idx,cursor)
	var track:Language=plan.motion[idx]
	var frame:=int(cursor)
	var next:=mini(frame+1,track.look.size()-1)
	var glance:=track.look[frame].lerp(track.look[next],u)*(1.-w)
	var motion:=track.balance[frame].lerp(track.balance[next],u)
	var freedom:=1.-w if move!=null and move.whole else 1.
	var width:=0.19 if keeper else lerpf(0.19,track.width,freedom)
	var arm_length:=0.29 if keeper else lerpf(0.29,track.arm_length,freedom)
	var recoil:=Vector3.ZERO
	if aerial:
		if move.has("flight"):
			tuck=Aerial.tuck(move.flight,cursor)
			# Old replays use the proximity estimate. Blend it out as the
			# measured shoulder impulse takes over.
			recoil=Contest.recoil(move.flight,cursor)*w*(1.-smoothstep(0.,0.24,motion.y))
			var drop:=(Aerial.sink(move.flight,cursor)+0.04*recoil.length()*smoothstep(move.flight.end-2.,move.flight.end+2.,cursor))*w
			for j in 3:
				targets[j].y-=drop*(1.-held[j])*(1.-support.w)
		root=targets[2]
	var clip:Array[Vector3]=[]
	var posed_by:=turned
	if move!=null and move.yaw!=0.:
		# Getting up ends in the direction the player faces.
		var left:=smoothstep(move.last-24.,move.last,cursor) if move.clip=="standing up" else 0.
		posed_by=turned*Basis(Vector3.UP,wrapf(move.yaw,-PI,PI)*(1.-left))
	for v in body:
		clip.append(root+posed_by*(v*FIT))
	# How closely each physics marker is held while a clip plays.
	if move!=null and not move.whole:
		for j in 2:
			if j!=move.leg:
				held[3+j]=maxf(held[3+j],1.-tuck)
		# The hips ride on legs that are still running.
		held[2]=1.
		held[1]=maxf(held[1],0.35)
		if aerial:
			held[0]=maxf(held[0],0.56)
			held[1]=maxf(held[1],0.55)
	if drive.x>0.:
		for k in 3:
			held[k]=maxf(held[k],drive.x)
		for k in [3,4]:
			held[k]=maxf(held[k],drive.y)
	var want:Array[Vector3]=[clip[3].lerp(clip[4],0.5),clip[1],clip[0],Vector3.ZERO,Vector3.ZERO,clip[7],clip[10]]
	# Show the sternum, then absorb the pace through the shoulders. Keep
	# the exact contact point and both planted boots on their markers.
	if move!=null and move.has("cushion"):
		var dt:float=cursor-move.impact
		var load:=smoothstep(-8.,-2.,dt)*(1.-smoothstep(-2.,1.,dt))
		var give:=smoothstep(-1.,4.,dt)*(1.-smoothstep(4.,11.,dt))
		var yield_back:float=move.cushion*give
		var bend:=face*(0.05*load-0.11*yield_back)
		want[1]=targets[1]+bend-Vector3.UP*0.05*yield_back
		want[0]=targets[0]+bend*0.85-face*0.06*load-Vector3.UP*0.08*yield_back
	# A pinned head or chest carries the rest of the trunk with it.
	for j in 3:
		if move!=null and not aerial and held[j]>0. and j==move.part:
			var pull:Vector3=(targets[j]-want[j])*held[j]
			for k in 3:
				if k!=j:
					want[k]+=pull*(0.8 if absi(k-j)==1 else 0.5)
	for j in 3:
		targets[j]=targets[j].lerp(want[j],w*(1.-held[j]))
	if not recoil.is_zero_approx():
		targets[0]+=recoil*0.135*(1.-held[0])
		targets[1]+=recoil*0.09*(1.-held[1])
	if move!=null and move.has("kick"):
		BodyIK.transfer(move,cursor,w,targets,clip,pinned)
	if not keeper:
		targets[0]+=track.head[frame].lerp(track.head[next],u)*freedom
		targets[1]+=track.chest[frame].lerp(track.chest[next],u)*freedom
	var swing:=turned*((stand[5]-stand[8])-(stand[5]-stand[8]).project(Vector3.RIGHT))
	var torso_axis:Vector3=(targets[0]-targets[2]).normalized()
	var pelvis:=across
	if recorded:
		pelvis=across.lerp(turned*(stand[11]-stand[15]).normalized(),free_trunk)
	var hips:=pelvis.lerp((clip[11]-clip[15]).normalized(),w if move!=null and move.whole else 0.0).slide(torso_axis).normalized()
	var response:=Vector4.ZERO
	var space:=0.
	if not keeper:
		var chain=plan.chains[idx]
		response=chain.at(cursor,move,w)
		space=chain.arm_space*smoothstep(0.5,4.8,rush)*(1.-w)
		hips=hips.rotated(torso_axis,response.x)
	var ankles:Array[Vector3]=[]
	var feet:Array[Basis]=[]
	for j in 2:
		var basis3:=turned
		# The heel comes up behind a runner, with the ball of the foot in place.
		var behind:=(targets[2]-targets[j+3]).dot(heading)+0.11
		var heel:=smoothstep(0.02,0.36,behind)*smoothstep(0.6,2.2,rush)
		basis3=Basis(across,0.85*heel)*turned
		var ankle:Vector3=targets[j+3]-basis3*Vector3(0,toe_y,0.11)
		if free_legs>0.:
			var from:=11+j*4
			var there:=root-shift+turned*(stand[from+2]*FIT)
			var point:=turned*(stand[from+3]-stand[from+2]).normalized()
			var right:=Vector3.UP.cross(point).normalized()
			ankle=ankle.lerp(there,free_legs)
			basis3=Basis(Quaternion(basis3.orthonormalized()).slerp(Quaternion(Basis(right,point.cross(right),point)),free_legs))
		var k:float=w*(1.-held[3+j])
		if k>0:
			var src:=11+j*4
			var toe:=(clip[src+3]-clip[src+2]).normalized()
			var free:Vector3=clip[src+2]+Vector3.DOWN*0.02
			free.y=maxf(free.y,0.075)
			ankle=ankle.lerp(free,k)
			# Captured feet point slightly down from ankle to toe.
			var ahead:=(toe+Vector3.UP*0.42).normalized()
			var right:=Vector3.UP.cross(ahead)
			right=(right if right.length()>0.2 else hips).normalized()
			basis3=Basis(Quaternion(turned).slerp(Quaternion(Basis(right,ahead.cross(right),ahead).orthonormalized()),k))
		ankles.append(ankle)
		feet.append(basis3)
	if not keeper and (move==null or not move.whole):
		var approach:float=plan.Warp.apply(plan.warps,idx,cursor,targets,hips,ankles,feet,pinned,toe_y,maxf(w,minf(free_trunk,free_legs)))
		hips=hips.rotated(Vector3.UP,approach)
		plan.FootLock.apply(plan,idx,cursor,move,targets[2],hips,ankles,feet,pinned,toe_y,free_legs)
		if support.y>0. or support.z>0.:
			plan.FlightSupport.plant(support,targets,ankles,feet,pinned,toe_y)
		BodyIK.solve(targets,hips,ankles,feet,pinned,maxf(free_trunk,w))
		torso_axis=(targets[0]-targets[2]).normalized()
		hips=hips.slide(torso_axis).normalized()
		plan.Recovery.adjust(plan.recovery,idx,cursor,targets[2],hips,ankles,feet,toe_y)
	elif w>0 and held[2]<1.:
		for j in 2:
			if held[3+j]>0.5:
				var to:=ankles[j]-targets[2]-hips*(1.-2.*j)*0.095
				targets[2]+=to-to.limit_length(0.895)
	var girdle:=(across+swing*0.5).normalized().lerp((clip[5]-clip[8]).normalized(),w)
	if muscle>0.:
		girdle=girdle.lerp((joints[4]-joints[7]).normalized(),muscle*0.65)
	var lateral:=girdle.slide(torso_axis).normalized()
	var twist:=-0.24*pressure.x+0.22*recoil.dot(across)
	twist+=float(pair.get("twist",0.))*(1.-w)+glance.x*0.12
	lateral=lateral.rotated(torso_axis,twist+response.y)
	var front:=lateral.cross(torso_axis).normalized()
	var hip_front:=hips.cross(torso_axis).normalized()
	var neck:Vector3=targets[0]-torso_axis*0.19
	if w>0 and not aerial:
		neck=neck.lerp(clip[2]+targets[0]-want[0],w*0.7)
	if muscle>0.:
		var neck_delta:=joints[2]-joints[3]+torso_axis*0.19
		neck=neck.lerp(targets[0]-torso_axis*0.19+neck_delta.limit_length(0.09),muscle)
	link(0,targets[2],targets[1],hip_front)
	link(1,targets[1],neck,front)
	link(2,neck,targets[0],front)
	var gaze:=front
	var up:=(targets[0]-neck).normalized()
	var skull:=Basis(up.cross(gaze).normalized(),up,up.cross(gaze).normalized().cross(up))
	if not keeper:
		skull*=Basis(Vector3.UP,glance.x*0.88)*Basis(Vector3.RIGHT,glance.y)
	if aerial and move.has("look_in"):
		skull*=Basis.IDENTITY.slerp(Aerial.neck_turn(move,cursor),w)
	bone(3,targets[0],skull)
	for j in 2:
		var x:=1.-2.*j
		var src:=5+3*j
		var shoulder:Vector3=targets[1]+lateral*width*x+torso_axis*0.02
		shoulder-=torso_axis*(0.04*pressure.x*x)
		# Outfield hands never touch the ball, so the arms are free to swing.
		var free:=root+turned*(stand[src+2]*FIT)
		var origin:=root+turned*(stand[src]*FIT)
		var loose:=shoulder+(free-origin)
		var bend:=turned*((stand[src+1]-stand[src]).normalized()-(stand[src+2]-stand[src]).normalized()*0.5)
		var wrist:Vector3=loose.lerp(targets[5+j],wary)
		if keeper:
			bend=bend.normalized().lerp((lateral*x*0.55-torso_axis).normalized(),wary)
		if w>0:
			var posed:=shoulder+(clip[src+2]-clip[src])
			if move.part>=5 and held[move.part]<1.:
				posed=posed.lerp(clip[src+2],0.5)
			var pull:float=maxf(held[5+j],held[6-j]*0.85 if move.part>=5 else 0.)
			wrist=wrist.lerp(posed.lerp(targets[5+j],pull),w)
			bend=bend.lerp((clip[src+1]-clip[src]).normalized()-(clip[src+2]-clip[src]).normalized()*0.5,w)
			wrist.y=maxf(wrist.y,0.07)
		if not keeper:
			# Lift on deceleration and trail the shoulder on a turn.
			wrist+=front*(x*response.z)+lateral*x*space+torso_axis*(0.044*response.w)
			bend+=lateral*x*space*3.
			var correction:=Language.counterweight(motion,x,shoulder,wrist,lateral,front,torso_axis)
			wrist=wrist.lerp(correction,1.-w if not aerial else 1.-w*0.55)
		if pressure.y>0.:
			var guard:=Pressure.arm(pressure,j,shoulder,wrist,bend,lateral,front,torso_axis)
			wrist=guard[0]
			bend=guard[1]
		if not pair.is_empty() and w<1.:
			var guided:=DuelPose.arm(pair,j,shoulder,wrist,bend,lateral,front,torso_axis,1.-w,arm_length)
			wrist=guided[0]
			bend=guided[1]
		if aerial and move.has("flight") and not move.flight.nearby.is_empty():
			wrist+=lateral*x*0.14*maxf(0.,x*recoil.dot(lateral))
			var arm_pose:=Contest.protect(plan,idx,move.flight,cursor,w,shoulder,wrist,bend,lateral*x,front)
			if arm_pose.size()>2:
				shoulder=arm_pose[2]
			wrist=arm_pose[0]
			bend=arm_pose[1]
		if drive.z>0.:
			wrist=wrist.lerp(targets[5+j],drive.z)
			var brace:=(1.-smoothstep(0.16,0.36,targets[2].y))*drive.z
			bend=bend.lerp(Vector3.UP*0.7+lateral*x*0.55-front*0.3,brace)
			palms[j]=brace*(1.-smoothstep(0.07,0.14,wrist.y))
		if muscle>0.:
			# Use measured offsets, never absolute positions from a stale
			# packet. Keep planted palms on the active solver's marker.
			var start:=4+3*j
			shoulder+=(joints[start]-joints[1]+targets[1]-shoulder).limit_length(0.09)*muscle
			shoulder.y=maxf(shoulder.y,0.075)
			var guide:=shoulder+(joints[start+2]-joints[start])
			wrist=wrist.lerp(guide,muscle*(1.-palms[j]))
			wrist.y=maxf(wrist.y,0.068)
			bend=FullBody.pole(bend,joints,start,muscle)
		if not (keeper and (w<=0 and wary>=1. or held[5+j]>=1.)):
			wrist=shoulder+(wrist-shoulder).limit_length(2.*arm_length-0.005)
		# When the elbow pole nearly coincides with the wrist axis, a
		# small counter-swing can flip the elbow. Retain a component
		# behind and outside the body through the singular region.
		if not keeper and not aerial:
			var axis:=(wrist-shoulder).normalized()
			var back:=(lateral*x*0.38-front).slide(axis)
			var pole:=bend.slide(axis)
			var guard:=(1.-smoothstep(0.18,0.42,pole.length()))*(1.-w)
			bend+=back*maxf(0.,0.21-pole.dot(back))*guard
		var elbow:=joint(shoulder,wrist,bend,arm_length)
		if drive.z>0. or muscle>0.:
			elbow=FullBody.above_pitch(elbow,shoulder,wrist,0.055)
		var arm:=4+3*j
		link(arm,shoulder,elbow,front)
		link(arm+1,elbow,wrist,front)
		bone(arm+2,wrist,Basis(Quaternion(Vector3.UP,(wrist-elbow).normalized())))
	for j in 2:
		var x:=1.-2.*j
		var src:=11+j*4
		var hip:Vector3=targets[2]+hips*x*0.095
		var ankle:Vector3=ankles[j]
		if w>0 and held[3+j]<1.:
			ankle=hip+(ankle-hip).limit_length(0.897)
		var still:=face+across*x*0.18+turned*(stand[src+1]-stand[src])*0.35
		if free_legs>0.:
			var bent:=turned*(stand[src+1]-(stand[src]+stand[src+2])*0.5)
			still=still.lerp(bent.normalized()+turned*(stand[src+3]-stand[src+2]).normalized()*0.4,free_legs)
		var knee_way:=clip[src+1]-(clip[src]+clip[src+2])*0.5
		var pole:=still.lerp(knee_way.normalized()+hip_front*0.15,w*(1.-held[3+j]) if move!=null else 0.)
		if muscle>0.:
			pole=FullBody.pole(pole,joints,10+3*j,muscle)
		var knee:=joint(hip,ankle,pole,LIMB)
		if muscle>0.:
			knee=FullBody.above_pitch(knee,hip,ankle,0.06)
		else:
			knee.y=maxf(knee.y,0.06)
		var leg:=10+3*j
		link(leg,hip,knee,face)
		link(leg+1,knee,ankle,face)
		bone(leg+2,ankle,feet[j])

func show_pieces():
	for item in pieces:
		item[1].transform=get_bone_global_pose(item[0])*Transform3D(Basis.from_scale(Vector3(1,lengths[item[0]],1)),Vector3.ZERO)*item[2]

# Without a part in the game: standing, walking or jogging, all from clips.
func pose_walk(at:Vector3,face:Vector3,speed:float,phase:float,time:float):
	var still:PackedVector3Array=sample_clip("offensive idle",fposmod(time/library["offensive idle"].duration,1.))
	# One phase in the stride for both, so that the legs agree while the pace changes.
	var fast:=smoothstep(2.1,3.,speed)
	phase=fposmod(phase,1.)
	var body:=blend(still,blend(sample_clip("walk",phase),sample_clip("jog",phase),fast),smoothstep(0.1,0.9,speed))
	var turned:=Basis(Vector3.UP.cross(face),Vector3.UP,face)
	var v:Array[Vector3]=[]
	for p in body:
		v.append(at+turned*(p*FIT))
	var skull:=v[3].lerp(v[4],0.5)
	var axis:=(skull-v[0]).normalized()
	var front:=(v[5]-v[8]).slide(axis).normalized().cross(axis).normalized()
	var hips:=(v[11]-v[15]).slide(axis).normalized().cross(axis).normalized()
	link(0,v[0],v[1],hips)
	link(1,v[1],v[2],front)
	link(2,v[2],skull,front)
	var up:=(skull-v[2]).normalized()
	bone(3,skull,Basis(up.cross(front).normalized(),up,up.cross(front).normalized().cross(up)))
	for j in 2:
		var s:=5+3*j
		var arm:=4+3*j
		link(arm,v[s],v[s+1],front)
		link(arm+1,v[s+1],v[s+2],front)
		bone(arm+2,v[s+2],Basis(Quaternion(Vector3.UP,(v[s+2]-v[s+1]).normalized())))
		s=11+4*j
		var leg:=10+3*j
		link(leg,v[s],v[s+1],face)
		link(leg+1,v[s+1],v[s+2],face)
		var ahead:=((v[s+3]-v[s+2]).normalized()+Vector3.UP*0.42).normalized()
		var right:=Vector3.UP.cross(ahead).normalized()
		bone(leg+2,v[s+2],Basis(right,ahead.cross(right),ahead))
	show_pieces()

var active:=0.0
var wary:=0.0
# How far the body follows recorded running instead of the physics markers.
var free_legs:=0.0
var free_trunk:=0.0

# Standing, or one of eight directions of travel, in step with the feet.
func locomotion(plan,cursor:float,idx:int,keeper:bool)->PackedVector3Array:
	var f:=int(cursor)
	var g:Array=plan.gaits[idx][f]
	var h:Array=plan.gaits[idx][mini(f+1,plan.frames.size()-1)]
	var u:=cursor-f if h[0]>=g[0] else 0.
	var travel:=lerpf(g[0],h[0],u)
	var speed:=lerpf(g[1],h[1],u)
	var angle:=lerp_angle(g[2],h[2],u)
	var still:String="offensive idle"
	var time:=cursor/30.+idx*0.83
	var idle:PackedVector3Array
	if keeper:
		# Relaxed while the play is far away, on the toes when it comes closer.
		var near:=vec(plan.frames[f].ball).distance_to(vec(plan.frames[f].players[idx].points[2]))
		var far:=smoothstep(28.,48.,near)
		still="goalkeeper idle (2)" if far>0.5 else "goalkeeper idle"
		idle=blend(sample_clip("goalkeeper idle",fposmod(time/library["goalkeeper idle"].duration,1.)),
			sample_clip("goalkeeper idle (2)",fposmod(time/library["goalkeeper idle (2)"].duration,1.)),far)
	else:
		idle=sample_clip(still,fposmod(time/library[still].duration,1.))
	var run:=smoothstep(0.25,1.4,speed)
	plan.used[still]=plan.used.get(still,0)+int(run<0.5)
	if run<=0:
		return idle
	# The feet complete a cycle every 1.65 metres.
	var phase:=travel*3.8/TAU-0.25
	var octant:=fposmod(angle/TAU*8.,8.)
	var one:=int(octant)%8
	var two:=(one+1)%8
	var mix:=smoothstep(0.35,0.65,octant-floorf(octant))
	var moving:PackedVector3Array
	# Keepers shuffle sideways and only turn into a run for longer ways.
	var side:=0.
	if keeper:
		side=1.-smoothstep(0.55,1.0,absf(absf(angle)-PI/2))
	if side>=1.:
		var clip:="goalkeeper sidestep" if angle>0 else "goalkeeper sidestep (2)"
		moving=sample_clip(clip,fposmod(phase+plan.offsets[clip],1.))
		plan.used[clip]=plan.used.get(clip,0)+int(run>0.5)
	else:
		var x:String=plan.WAYS[one]
		var y:String=plan.WAYS[two]
		moving=blend(sample_clip(x,fposmod(phase+plan.offsets[x],1.)),sample_clip(y,fposmod(phase+plan.offsets[y],1.)),mix)
		var main:=x if mix<0.5 else y
		plan.used[main]=plan.used.get(main,0)+int(run>0.5)
		var fast:=smoothstep(3.6,5.6,speed)*(1.-smoothstep(0.5,1.,absf(angle)))
		if fast>0:
			moving=blend(moving,sample_clip("run",fposmod(phase+plan.offsets.run,1.)),fast)
		if side>0.:
			var step:="goalkeeper sidestep" if angle>0 else "goalkeeper sidestep (2)"
			moving=blend(moving,sample_clip(step,fposmod(phase+plan.offsets[step],1.)),side)
	return blend(idle,moving,run)
