extends RefCounted

# A causal response sampled at replay rate. x/y are pelvis and shoulder
# yaw (radians), z is reciprocal arm swing (m), w is braking load. Bake
# the response once so fractional playback and seeking have no history.
var samples:=PackedVector4Array()
var arm_space:float
var drive:float

func prepare(plan,i:int,height:float,mass:float):
	var reach:=clampf((height-1.8)/0.10,-1.,1.)
	var build:=clampf((mass-77.)/9.,-1.,1.)
	arm_space=0.024*build
	drive=1.+0.18*reach-0.13*build
	var follow:=0.60-0.09*build-0.05*reach
	var lag:=0.52-0.08*reach
	var state:=Vector4.ZERO
	var facing:=Vector3.ZERO
	samples.resize(plan.frames.size())
	for f in samples.size():
		var p:Dictionary=plan.frames[f].players[i]
		var face:Vector3=plan.vec(p.face)
		if f==0 or plan.cuts.has(f):
			facing=face
			state=Vector4.ZERO
		var speed:float=plan.gaits[i][f][1]
		var run:=smoothstep(0.5,4.8,speed)
		# Local +X is the left hip. Positive yaw puts it behind the right
		# hip. Use actual fore-aft separation so a shuffle isn't a sprint.
		var lead:Vector3=plan.vec(p.points[3])-plan.vec(p.points[4])
		var ahead:=lead.dot(face)
		if plan.recorded!=null and run>0.:
			var free:float=(1.-plan.recorded.tied(f,f,0.,i).x)*(1.-plan.nearness(i,f))
			ahead=lerpf(ahead,plan.recorded.stride_lead(f,i),free)
		var stride:=clampf(ahead/0.52,-1.,1.)*run
		var turn:=clampf(facing.signed_angle_to(face,Vector3.UP)*6.,-1.,1.)*smoothstep(0.4,2.,speed)
		facing=face
		var load:Vector3=plan.motion[i].balance[f]
		var hip:=clampf(-0.092*drive*stride+0.064*turn,-0.12,0.12)
		# Propagate the previous segment's response, not this frame's
		# target. The shoulder girdle counter-rotates, then the arms follow.
		state.z=lerpf(state.z,-state.y*0.59,lag)
		state.y=lerpf(state.y,-state.x*0.98,follow)
		state.x=lerpf(state.x,hip,0.77)
		state.w=lerpf(state.w,load.z,follow)
		samples[f]=state

func at(t:float,move,w:float)->Vector4:
	var f:=int(t)
	var a:=samples[f].lerp(samples[mini(f+1,samples.size()-1)],t-f)*(1.-w)
	# During a grounded strike, load the kicking hip back, then drive it
	# through the ball. The counter-swing reaches its peak after contact.
	if move!=null and move.has("kick"):
		var dt:float=t-move.kick.at
		var side:float=1.-2.*move.leg
		var hip:=strike(dt)*side*w*drive
		var shoulder:=strike(dt-1.5)*side*w*drive
		var arm:=strike(dt-3.)*side*w*drive
		a+=Vector4(0.080*hip,-0.105*shoulder,0.070*arm,0.)
	return a

static func strike(dt:float)->float:
	return smoothstep(-8.,-4.,dt)-2.*smoothstep(-4.,1.,dt)+smoothstep(1.,9.,dt)
