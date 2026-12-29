extends RefCounted

# The running rig remains authoritative. Only use free frames *after* a
# completed descent. A cut, new jump, another action or a touch wins the slot.
const FLAT:=Vector3(1.,0.,1.)
const PALM_Y:=0.055
const Fall=preload("res://active_fall.gd")
const ROLL_FRAMES:=55

static func build(plan)->Array:
	var tracks:=[]
	for i in plan.moves.size():
		var track:={}
		tracks.append(track)
		if i%plan.count==0:
			continue
		for m in plan.moves[i]:
			if not m.has("flight"):
				continue
			var event:=landing(plan,i,m)
			if event.is_empty():
				continue
			for f in range(event.start,event.end):
				track[f]=event
	return tracks

static func hip(plan,i:int,f:int)->Vector3:
	return plan.vec(plan.frames[f].players[i].points[2])*FLAT

static func landing(plan,i:int,m:Dictionary)->Dictionary:
	var flight:Dictionary=m.flight
	var start:int=flight.end
	if not plan.frames[start].has("balance") or start+12>=plan.frames.size() or plan.cuts.has(start):
		return {}
	var balance:float=plan.frames[start].balance[i]
	var loss:float=plan.frames[flight.start].balance[i]-balance
	if loss<0.14 or balance>0.83 or plan.frames[start].players[i].points[2][1]>0.98:
		return {}
	# A landing itself produces a reaction, and the opponent ID can linger.
	# Require a fresh peak during flight, before the landing response.
	var force:=0.
	var direction:=Vector3.ZERO
	var previous:=0.
	for f in range(flight.start,start):
		var load:=0.
		for hit in plan.frames[f].get("reactions",[]):
			if hit.player!=i or hit.opponent==null:
				continue
			load=hit.load
			if f>flight.start and load>previous and load>force:
				force=load
				direction=(hip(plan,i,f)-hip(plan,int(hit.opponent),f)).normalized()
			break
		previous=load
	if force<0.14 or direction.is_zero_approx():
		return {}
	var end:=mini(start+ROLL_FRAMES+2,plan.frames.size()-1)
	for g in range(start,end+1):
		var p:Dictionary=plan.frames[g]
		var other=plan.current(i,g)
		if plan.cuts.has(g) or plan.pins[i].has(g) or p.owner==i or (other!=null and other!=m and other.clip!="transition") or (g>start and p.players[i].phase in ["rise","descend","down","dive_header","set"]):
			end=g-2
			break
	if end-start<11:
		return {}
	var velocity:=(hip(plan,i,start)-hip(plan,i,start-3))*10.
	var push:=(direction*force+velocity.limit_length(3.)*0.18).normalized()
	if push.is_zero_approx():
		return {}
	var front:Vector3=plan.vec(plan.frames[start+5].players[i].face)
	var left:=Vector3.UP.cross(front)
	var leg:=0 if left.dot(push)>=0. else 1
	var weight:=clampf(loss*0.62+force*0.38,0.,1.)
	var boot:Vector3=plan.vec(plan.frames[start+5].players[i].points[3+leg])
	var plant:=boot*FLAT+Vector3.UP*0.09+push*(0.09+0.12*weight)
	var event:={"plant":plant,"start":start,"end":mini(end,start+15),"leg":leg,"push":push,
		"force":force,"balance":balance,"weight":weight,"kind":"step"}
	if balance<0.18 and force>0.58 and end-start>=ROLL_FRAMES and _room_to_roll(plan,i,start):
		event.kind="roll"
		event.end=start+ROLL_FRAMES
		return event
	end=mini(end,start+26)
	# A very low centre of gravity and a free hand need more time and space
	# than a recovery step. Do not put a palm in another player's path.
	if balance>0.32 or force<0.42 or end-start<23 or velocity.length()>3.6:
		return event
	var pivot:=start+10
	var anchor:=hip(plan,i,pivot)
	var facing:Vector3=plan.vec(plan.frames[pivot].players[i].face)
	var score:=-INF
	for sign_x in [-1.,1.]:
		var way:Vector3=(facing*0.52+Vector3.UP.cross(facing)*sign_x*0.85).normalized()
		var aim:Vector3=anchor+way*0.51
		var space:=1.
		for f in range(pivot-3,pivot+5):
			for j in plan.moves.size():
				if j!=i:
					space=minf(space,hip(plan,j,f).distance_to(aim))
		var cost:float=space+way.dot(push)*0.35
		if space<0.42 or cost<=score:
			continue
		score=cost
		event.kind="brace"
		event.hand=0 if sign_x>0. else 1
		event.anchor=aim+Vector3.UP*PALM_Y
		event.way=way
		event.end=end
	return event

# Two-link IK with the pose's bend direction. Solve around the displaced
# hip/shoulder, preserving the bone lengths at every fractional replay time.
static func _bend(p:PackedVector3Array,start:int,length:float,pole:Vector3):
	var root:=p[start]
	var reach:=(p[start+2]-root).limit_length(2.*length-0.0005)
	var axis:=reach.normalized()
	var centre:=root+reach*0.5
	var radius:=sqrt(maxf(0.,length*length-reach.length_squared()*0.25))
	var bend:=pole.slide(axis).normalized()
	var up:=Vector3.UP.slide(axis)
	if bend.is_zero_approx():
		bend=up.normalized() if up.length_squared()>0.001 else Vector3.FORWARD
	# The viable knee/elbow positions form a circle. Stay on that circle
	# while lifting a deep bend off the ground, preserving both lengths.
	if centre.y+radius*bend.y<0.08 and up.length()>0.001:
		var lift:=clampf((0.08-centre.y)/(radius*up.length()),-1.,1.)
		var along:=axis.cross(up).normalized()
		var sign_x:=1. if along.dot(bend)>=0. else -1.
		bend=up.normalized()*lift+along*(sign_x*sqrt(maxf(0.,1.-lift*lift)))
	p[start+2]=root+reach
	p[start+1]=centre+bend*radius

static func apply(rig,plan,i:int,t:float,event:Dictionary):
	var age:float=t-event.start
	if age<=0. or t>=event.end:
		return
	if event.kind=="roll":
		_roll(rig,plan,i,t,event)
		return
	var brace:bool=event.kind=="brace"
	var finish:float=event.end-event.start
	var catch:=smoothstep(0.,5.,age)
	var release:=smoothstep(7.,minf(finish,15.),age)
	var step:=catch*(1.-release)
	var load:=smoothstep(0.,9.,age)*(1.-smoothstep(12.,finish,age)) if brace else step
	var p:=PackedVector3Array()
	var axes:Array[Basis]=[]
	for j in 16:
		var original:Transform3D=rig.get_bone_global_pose(j)
		p.append(original.origin)
		axes.append(original.basis)
	var original:=p.duplicate()
	var at:=p[0]
	var sink:=0.06+0.07*float(event.weight)
	if brace:
		sink=maxf(0.,at.y-0.35)
	var pelvis:Vector3=at-Vector3.UP*load*sink+event.push*step*0.04
	var angle:=0.09+0.18*float(event.weight)
	var lean:Vector3=event.push
	if brace:
		lean=event.way
		angle=1.17
	var aim:Vector3=Vector3.UP*cos(angle)+lean*sin(angle)
	var arc:=Quaternion((p[1]-at).normalized(),aim.normalized())
	var tilt:=Basis(Quaternion.IDENTITY.slerp(arc,load))
	for j in 10:
		p[j]=pelvis+tilt*(original[j]-at)
		axes[j]=tilt*axes[j]
	# Recover the weight with a short extra step on the deflected side.
	# The support boot continues to use its unmodified animation.
	for side in 2:
		var leg:=10+3*side
		p[leg]+=pelvis-at
		if side==event.leg:
			p[leg+2]+=event.push*step*(0.09+0.12*float(event.weight))
			p[leg+2].y+=(catch*(1.-catch)+release*(1.-release))*0.25
			var sole:=axes[leg+2]*Vector3(0.,rig.toe_y,0.11)
			var plant:=smoothstep(2.,5.,age)*(1.-smoothstep(6.,9.,age))
			p[leg+2]+=(event.plant-p[leg+2]-sole).limit_length(0.11)*plant
		var bend:=original[leg+1]-(original[leg]+original[leg+2])*0.5
		var old_axis:=(original[leg+2]-original[leg]).normalized()
		var new_axis:=(p[leg+2]-p[leg]).normalized()
		bend=Quaternion(old_axis,new_axis)*bend
		if brace:
			var out:=(original[leg]-at).normalized()
			bend+=out*(0.36*load)
		_bend(p,leg,rig.LIMB,bend)
		var arm:=4+3*side
		var elbow:=p[arm+1]-(p[arm]+p[arm+2])*0.5
		if brace and event.hand==side:
			var support:=smoothstep(1.,9.,age)*(1.-smoothstep(12.,21.,age))
			p[arm+2]=p[arm+2].lerp(event.anchor,support)
			elbow=elbow.lerp(Vector3.UP*0.17-event.way*0.23,support)
			rig.palms[side]=support*(1.-smoothstep(PALM_Y,0.15,p[arm+2].y))
		p[arm+2].y=maxf(PALM_Y,p[arm+2].y)
		if brace:
			_bend(p,arm,plan.motion[i].arm_length,elbow)
	for j in 16:
		if j in [4,5,7,8,10,11,13,14]:
			var rotation:=Quaternion(axes[j].y.normalized(),(p[j+1]-p[j]).normalized())
			axes[j]=Basis(rotation)*axes[j]
			rig.lengths[j]=p[j].distance_to(p[j+1])
		rig.bone(j,p[j],axes[j])
	rig.active=maxf(rig.active,maxf(step,load))

# The player's run cannot be halted by replay. Only fall where the actual
# path is slowing down, with clear turf during the shoulder roll and push-up.
static func _room_to_roll(plan,i:int,start:int)->bool:
	var origin:=hip(plan,i,start)
	for k in range(10,ROLL_FRAMES+1):
		var pos:=hip(plan,i,start+k)
		if pos.distance_to(origin)>2.55:
			return false
		if k>35:
			continue
		for j in plan.moves.size():
			if j!=i and hip(plan,j,start+k).distance_to(pos)<1.:
				return false
	return true

# Map the recorded trip's falling side to the collision direction, then
# match the facing of the get-up to the end of the roll. Keep both clips
# relative to the physical hip. Their ground contacts share one PBD solve.
static func _capture(rig,clip:String,time:float,base:Vector3,turn:float)->PackedVector3Array:
	var body:PackedVector3Array=rig.sample_clip(clip,time/rig.library[clip].duration)
	var rotation:=Basis(Vector3.UP,turn)
	var p:=PackedVector3Array()
	body[3]=body[3].lerp(body[4],0.5)
	for j in [0,1,2,3,5,6,7,8,9,10,11,12,13,15,16,17]:
		p.append(base+rotation*body[j]*rig.FIT)
	return p

static func _roll_path(rig,plan,i:int,event:Dictionary)->Dictionary:
	var first:int=event.start
	var fall:={"first":first,"at":first+2,"rest":first+25,"rise":first+28,
		"last":event.end,"recorded":plan.recorded}
	var turn:=Vector3.LEFT.signed_angle_to(event.push,Vector3.UP)
	var yaw:float=turn+plan.heading("soccer trip",1.58)-plan.heading("standing up",0.)
	var source:=[]
	for k in ROLL_FRAMES+1:
		var base:=hip(plan,i,first+k)
		var p:=_capture(rig,"soccer trip",lerpf(0.24,1.58,minf(k/25.,1.)),base,turn)
		if k>=24:
			var rise:=_capture(rig,"standing up",clampf((k-28.)/27.,0.,1.)*1.63,base,yaw)
			var w:=smoothstep(24.,30.,k)
			for j in 16:
				p[j]=p[j].lerp(rise[j],w)
		# Blend into the constraints, not through the final solved limbs.
		# This keeps shins and arms at their rest length during transitions.
		var blend:=smoothstep(0.,7.,k)*(1.-smoothstep(ROLL_FRAMES-10.,ROLL_FRAMES-2.,k))
		if blend<1.:
			var base_pose:=Fall.sample_target(rig,plan,i,first+k)
			for j in range(15,0,-1):
				if j<4:
					var a:=base_pose[j]-base_pose[j-1]
					p[j]=a.slerp(p[j]-p[j-1],blend)
				else:
					p[j]=base_pose[j].lerp(p[j],blend)
			p[0]=base_pose[0].lerp(p[0],blend)
			for j in range(1,4):
				p[j]=p[j-1]+p[j]
		source.append(p)
	fall.path=Fall.simulate(source,first,fall,event.push*event.force*2.)
	return fall

static func _roll(rig,plan,i:int,t:float,event:Dictionary):
	var alpha:=smoothstep(event.start,event.start+2.,t)*(1.-smoothstep(event.end-3.,event.end,t))
	var time:float=(t-event.start)*4.
	var k:=floori(time)
	var p:=PackedVector3Array()
	var axes:Array[Basis]=[]
	for j in 16:
		var old:Transform3D=rig.get_bone_global_pose(j)
		p.append(old.origin)
		axes.append(old.basis)
	if not event.has("fall") or event.fall.recorded!=plan.recorded:
		event.fall=_roll_path(rig,plan,i,event)
		# Resample the original cursor to restore clip/gait weights.
		Fall.sample_target(rig,plan,i,t)
	var path:Array=event.fall.path
	for j in 16:
		var pos:Vector3=path[k][j].lerp(path[k+1][j],time-k)
		pos=p[j].lerp(pos,alpha)
		if j in [12,15]:
			pos.y=maxf(pos.y,0.015-(axes[j]*Vector3(0.,rig.toe_y,0.11)).y)
		p[j]=pos
	for j in 16:
		if j not in [3,6,9,12,15]:
			var axis:=(p[j+1]-p[j]).normalized()
			rig.lengths[j]=p[j+1].distance_to(p[j])
			axes[j]=Basis(Quaternion(axes[j].y.normalized(),axis))*axes[j]
		if j in [0,1,2]:
			var spread:=p[10]-p[13] if j==0 else p[4]-p[7]
			var side:=spread.slide(axes[j].y).normalized()
			if not side.is_zero_approx():
				var frame:=Basis(side,axes[j].y,side.cross(axes[j].y))
				axes[j]=axes[j].slerp(frame,alpha)
		elif j==3:
			axes[j]=axes[j].slerp(axes[2],alpha)
		elif j in [6,9]:
			rig.palms[0 if j==6 else 1]=alpha*(1.-smoothstep(0.065,0.15,p[j].y))
		rig.bone(j,p[j],axes[j])
	rig.active=maxf(rig.active,alpha)
