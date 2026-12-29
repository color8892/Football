extends RefCounted

# Follow the first free swing after a shoulder impact. A recovery can be
# sampled at any replay time, including backwards through its planted phase.
const Pressure=preload("res://pressure.gd")
const BodyIK=preload("res://whole_body.gd")
const FLAT:=Vector3(1,0,1)
const LIMIT:=0.17

static func build(plan)->Array:
	var tracks:=[]
	var available:=PackedInt32Array()
	available.resize(2*plan.count)
	for i in plan.count*2:
		tracks.append({})
	for f in plan.frames.size():
		for hit in plan.frames[f].get("reactions",[]):
			var i:=int(hit.player)
			if hit.opponent==null or hit.load<0.24 or i%plan.count==0:
				continue
			# Reserve the weight-transfer interval too, even if the
			# swinging foot will not leave the turf for several frames.
			if f<available[i] or (f>0 and plan.motion[i].balance[f-1].y>=hit.load):
				continue
			var push:Vector3=plan.vec(hit.chest)*FLAT
			if push.length()<0.001:
				continue
			var step:=_choose(plan,i,f,push.normalized()*hit.load)
			if not step.is_empty():
				available[i]=step.end
				for g in range(step.start,step.end):
					tracks[i][g]=step
	return tracks

# Recorded strides can land several frames later than the physics gait.
# Reconstruct the two nominal shoe points only near a pending recovery.
static func _boots(plan,i:int,f:int)->PackedVector3Array:
	var p:Dictionary=plan.frames[f].players[i]
	var boots:=PackedVector3Array([plan.vec(p.points[3]),plan.vec(p.points[4])])
	if plan.recorded==null:
		return boots
	var free:float=(1.-plan.recorded.tied(f,f,0.,i).x)*(1.-plan.nearness(i,f))
	if free<=0.:
		return boots
	var stand:PackedVector3Array=plan.recorded.pose(f,f,0.,i)
	var face:Vector3=plan.vec(p.face)
	var turned:=Basis(Vector3.UP.cross(face),Vector3.UP,face)
	var base:Vector3=plan.vec(p.points[2])*FLAT
	for j in 2:
		var k:=13+4*j
		var forward:=(stand[k+1]-stand[k]).normalized()
		var up:=forward.cross(Vector3.UP.cross(forward).normalized())
		var to:=base+turned*(stand[k]+forward*0.11+up*0.015)
		boots[j]=boots[j].lerp(to,free)
	return boots

static func _choose(plan,i:int,f:int,impulse:Vector3)->Dictionary:
	var boots:Array[PackedVector3Array]=[]
	var first:=1
	for g in range(f,mini(f+29,plan.frames.size())):
		if plan.cuts.has(g) or plan.frames[g].players[i].phase in Pressure.RESTING or plan.current(i,g)!=null:
			break
		if plan.pins[i].has(g):
			if g>f+1:
				break
			first=g-f+4
		boots.append(_boots(plan,i,g))
	var best:={}
	var score:=-INF
	for j in 2:
		for land in range(first+4,mini(19,boots.size()-6)):
			if boots[land][j].y>0.10 or boots[land+1][j].y>0.10 or boots[land][j].distance_to(boots[land+1][j])>0.05:
				continue
			# Load the opposite foot before the swing, then catch the body
			# on the deflected side. Do not step across the supporting leg.
			var start:=maxi(first,land-9)
			while start<land-3 and maxf(boots[start][1-j].y,boots[start+1][1-j].y)>0.107:
				start+=1
			if land-start<4:
				continue
			var swing:=0.
			for k in range(start,land):
				swing=maxf(swing,boots[k][j].y)
			if swing<0.115 and plan.gaits[i][f+land][1]>0.8:
				continue
			var side:=Vector3.UP.cross(plan.vec(plan.frames[f+land].players[i].face))*(1.-2.*j)
			var direction:=impulse.normalized()
			var outward:=direction.dot(side)
			if outward< -0.5:
				continue
			var quality:=outward-0.04*land+minf(0.4,swing)
			if quality<=score:
				continue
			# A moving hip can travel about 30 cm over this foothold
			# before the heel must come up. Limit the stance accordingly.
			var hold:=clampi(floori(9./maxf(1.,plan.gaits[i][f+land][1])),1,6)
			var release:=land+1
			while release<mini(land+hold,boots.size()-6) and boots[release+1][j].distance_to(boots[land][j])<0.05:
				release+=1
			var delta:=(direction-side*minf(0.,outward))*(0.04+0.08*impulse.length())
			score=quality
			best={"leg":j,"impact":f,"start":f+start,"land":f+land,"release":f+release,
				"end":f+release+5,"impulse":impulse,"delta":delta,"anchor":boots[land][j]+delta}
	return best

static func adjust(tracks:Array,i:int,t:float,pelvis:Vector3,hips:Vector3,ankles:Array[Vector3],feet:Array[Basis],toe_y:float):
	if not tracks[i].has(int(t)):
		return
	var s:Dictionary=tracks[i][int(t)]
	var j:int=s.leg
	var advance:=smoothstep(s.start,s.land,t)
	var settle:=smoothstep(s.release,s.end,t)
	var foot:=Vector3(0.,toe_y,0.11)
	var boot:=ankles[j]+feet[j]*foot
	var stride:Vector3=s.delta*advance*(1.-settle)
	# Extra clearance while unweighted. Hold the new world-space plant,
	# then release it smoothly as the underlying gait resumes.
	var lift:=advance*(1.-advance)+settle*(1.-settle)
	stride.y=lift*(0.10+0.14*s.impulse.length())
	var lock:=smoothstep(s.land-2.,s.land,t)*(1.-smoothstep(s.release,s.release+2.,t))
	var socket:=pelvis+hips*(1.-2.*j)*0.095
	# Never pull the toe to a remote position just before a fast run
	# leaves the anchor. Only cancel small drift around the touchdown.
	var drift:Vector3=(s.anchor-boot-s.delta).limit_length(0.05)
	var target:=ankles[j]+(stride+drift*lock).limit_length(LIMIT)
	if advance==0.:
		return
	# Only roll the heel if both the old toe and the projected toe
	# remain reachable. Projection into this common sphere then cannot
	# enlarge the requested shoe displacement.
	var reach:=maxf(BodyIK.REACH,socket.distance_to(ankles[j]))
	var rolled:=BodyIK.roll(socket,target,feet[j])
	if socket.distance_to(boot-rolled*foot)>reach:
		rolled=feet[j]
	target+=feet[j]*foot-rolled*foot
	feet[j]=rolled
	ankles[j]=socket+(target-socket).limit_length(reach)
