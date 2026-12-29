extends RefCounted

# Position based dynamics (PBD) in world metres. Drives follow the trip,
# roll and get-up. The ground and supporting hands can move the whole chain.
# Cache only the short down interval, independent of draw rate and seek order.
const DT:=1./120.
const FLOOR:=[0.16,0.176,0.112,0.141,0.092,0.067,0.054,0.092,0.067,0.054,0.102,0.081,0.084,0.102,0.081,0.084]
const MASS:=[12.,18.,2.,5.,2.,1.5,0.6,2.,1.5,0.6,5.,6.,1.,5.,6.,1.]
# Tree segments plus shoulder and pelvic crossbars. Third component is
# rest length in metres. Torso segments follow the reference spine length.
const LINKS:=[
	[0,1,0.],[1,2,0.],[2,3,0.],[1,4,0.191],[1,7,0.191],[4,7,0.38],
	[0,10,0.095],[0,13,0.095],[10,13,0.19],
	[4,5,0.29],[5,6,0.29],[7,8,0.29],[8,9,0.29],
	[10,11,0.452],[11,12,0.452],[13,14,0.452],[14,15,0.452]]
const FLAT:=Vector3(1,0,1)

static func sample_target(rig,plan,i:int,t:float)->PackedVector3Array:
	var f:=floori(t)
	var g:=mini(f+1,plan.frames.size()-1)
	var u:=0. if plan.cuts.has(g) else t-f
	rig.pose_target(plan.frames[f].players[i],plan.frames[g].players[i],u,t,plan,i,plan.current(i,t))
	var joints:=PackedVector3Array()
	for j in 16:
		joints.append(rig.get_bone_global_pose(j).origin)
	return joints

static func prepare(rig,plan,i:int,fall:Dictionary):
	if fall.has("path") and fall.recorded==plan.recorded:
		return
	var first:float=fall.first
	var count:=ceili(fall.last-first)+1
	var source:=[]
	for f in count:
		source.append(sample_target(rig,plan,i,minf(first+f,fall.last)))
	var entry:int=fall.at
	var start:=maxi(0,entry-3)
	while start<entry and plan.cuts.has(start+1):
		start+=1
	var now:=reference_hip(plan,entry,i)
	var speed:=((now-reference_hip(plan,start,i))*30./maxi(1,entry-start)).limit_length(8.)
	var push:=Vector3.ZERO
	# A sliding tackle can knock a stationary player over. Use the relative
	# velocity of the closest opponent, limited to an approaching contact.
	var nearest:=1.5
	for j in plan.count*2:
		if (j<plan.count)==(i<plan.count):
			continue
		var other:=reference_hip(plan,entry,j)
		var separation:=now-other
		if separation.length()>=nearest:
			continue
		nearest=separation.length()
		var relative:Vector3=(other-reference_hip(plan,start,j))*30./maxi(1,entry-start)-speed
		var normal:=separation.normalized()
		push=normal*clampf(relative.dot(normal),0.,6.)
	var impulse:=speed*0.45+push*0.55
	fall.impulse=impulse
	fall.recorded=plan.recorded
	fall.path=simulate(source,first,fall,impulse)

static func reference_hip(plan,f:int,i:int)->Vector3:
	return plan.vec(plan.frames[f].players[i].points[2])*FLAT

static func contacts(source:Array,first:float,fall:Dictionary)->Array:
	var hands:=[]
	# Lead with the hand closest to the turf as the shoulder drops. Let
	# go again before the roll, then plant for the push back to standing.
	for k in range(1,mini(source.size(),ceili(fall.rest-first))):
		var p:PackedVector3Array=source[k]
		if p[1].y>0.48:
			continue
		var hand:=6 if p[6].y<p[9].y else 9
		var anchor:Vector3=p[hand].lerp(p[hand-2],0.46)*FLAT+Vector3.UP*FLOOR[hand]
		hands.append({"id":hand,"anchor":anchor,"on":first+k-1,"off":first+k+3})
		break
	if fall.rise>fall.rest:
		var settled:PackedVector3Array=source[clampi(roundi(fall.rest-first),0,source.size()-1)]
		for hand in [6,9]:
			var anchor:Vector3=settled[hand]*FLAT+Vector3.UP*FLOOR[hand]
			hands.append({"id":hand,"anchor":anchor,"on":fall.rest,"off":fall.rise+10.})
	return hands

static func simulate(source:Array,first:float,fall:Dictionary,impulse:Vector3)->Array:
	var p:PackedVector3Array=source[0].duplicate()
	var prev:=p.duplicate()
	var path:=[p.duplicate()]
	var hands:=contacts(source,first,fall)
	var target:=p.duplicate()
	var lengths:=PackedFloat32Array()
	for edge in LINKS:
		lengths.append(edge[2])
	for tick in range(1,(source.size()-1)*4+1):
		var t:=first+tick*0.25
		var k:=floori((tick-1)*0.25)
		var u:=tick*0.25-k
		var a:PackedVector3Array=source[k]
		var b:PackedVector3Array=source[k+1]
		var entering:=tick==maxi(1,ceili((fall.at-first)*4.))
		var drive:=smoothstep(fall.rise,fall.rise+14.,t)
		for j in 16:
			target[j]=a[j].lerp(b[j],u)
			var velocity:Vector3=(p[j]-prev[j])/DT
			if entering:
				velocity+=impulse*(0.35 if j>=10 else 1.0)
			var desired:Vector3=(b[j]-a[j])*30.
			var spring:=lerpf(380.,720.,drive)
			var force:Vector3=(target[j]-p[j])*spring+(desired.limit_length(7.)*0.77-velocity)*31.
			prev[j]=p[j]
			p[j]+=velocity.limit_length(9.)*DT+(force+Vector3.DOWN*9.81)*DT*DT
		for j in 3:
			lengths[j]=target[j].distance_to(target[j+1])
		for h in hands:
			var weight:=smoothstep(h.on-7.,h.on,t)*(1.-smoothstep(h.off,h.off+4.,t))
			if weight<=0.:
				continue
			var wrist:int=h.id
			var shoulder:=p[wrist-2]
			var support:Vector3=shoulder+(h.anchor-shoulder).limit_length(0.57)
			p[wrist]+=(support-p[wrist]).limit_length(0.049)*weight
		# Inverse mass projection shares impulses across the whole body.
		for iteration in 6:
			for n in LINKS.size():
				var edge:Array=LINKS[n]
				var x:int=edge[0]
				var y:int=edge[1]
				var delta:=p[y]-p[x]
				var displacement:=delta-delta.normalized()*lengths[n]
				var ratio:float=MASS[y]/(MASS[x]+MASS[y])
				p[x]+=displacement*ratio
				p[y]-=displacement*(1.-ratio)
			for j in 16:
				if p[j].y<FLOOR[j]:
					var point:=p[j]
					point.y=FLOOR[j]
					var friction:=0.82 if j in [6,9,12,15] else 0.38
					var slide:Vector3=(point-prev[j])*FLAT
					p[j]=point-slide.limit_length((point.y-p[j].y)*friction)
		path.append(p.duplicate())
	return path

static func apply(rig,plan,i:int,t:float,fall:Dictionary):
	var time:float=(t-fall.first)*4.
	var k:=clampi(floori(time),0,fall.path.size()-2)
	var a:PackedVector3Array=fall.path[k]
	var b:PackedVector3Array=fall.path[k+1]
	var mix:=1.-smoothstep(fall.last-5.,fall.last,t)
	# A touch always takes priority over a fall, including its subframe.
	for f in range(floori(t)-5,floori(t)+6):
		if plan.pins[i].has(f):
			mix*=smoothstep(1.,5.,absf(t-f-0.5))
	if mix<=0.:
		return
	var positions:=PackedVector3Array()
	var axes:Array[Basis]=[]
	for j in 16:
		var original:Transform3D=rig.get_bone_global_pose(j)
		axes.append(original.basis)
		var point:=original.origin.lerp(a[j].lerp(b[j],time-k),mix)
		if j in [12,15]:
			point.y=maxf(point.y,0.014-(original.basis*Vector3(0,rig.toe_y,0.11)).y)
		positions.append(point)
	for j in 16:
		var basis:=axes[j]
		if j not in [3,6,9,12,15]:
			var along:=positions[j+1]-positions[j]
			rig.lengths[j]=along.length()
			if along.length_squared()>0.000001:
				basis=Basis(Quaternion(basis.y.normalized(),along.normalized()))*basis
		if j in [6,9]:
			rig.palms[0 if j==6 else 1]=mix*(1.-smoothstep(0.065,0.15,positions[j].y))
		rig.bone(j,positions[j],basis)
