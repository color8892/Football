extends RefCounted

# One replay track per outfielder. Angles, balance and physical joint
# deflections are cached by frame so any time can be sampled directly.
var look:=PackedVector2Array()       # yaw towards +X, pitch down
var balance:=PackedVector3Array()    # lateral acceleration, impact load, braking
var head:=PackedVector3Array()
var chest:=PackedVector3Array()
var height:float
var mass:float
var width:float
var arm_length:float

static func build(plan,events:Array)->Array:
	var tracks:=[]
	var scans:=[]
	for i in plan.count*2:
		var track:=new()
		tracks.append(track)
		scans.append({})
		track.height=1.70+float((i*11+3)%21)*0.01
		track.mass=68.+float((i*13+5)%19)
		track.width=0.19+0.0013*(track.mass-77.)
		track.arm_length=0.29*lerpf(1.,track.height/1.80,0.75)
		track.look.resize(plan.frames.size())
		track.balance.resize(plan.frames.size())
		track.head.resize(plan.frames.size())
		track.chest.resize(plan.frames.size())
	# A brief check of the receiver before releasing a pass. The event
	# log is used only for replay acting and never by the decision maker.
	for e in events:
		if e.kind not in ["pass","through","cross","cutback","one_two","long"] or e.target==null or e.player==null:
			continue
		var at:=floori(e.tick/4.)
		var i:=int(e.player)
		for f in range(at-1,maxi(-1,at-24),-1):
			if f>=plan.frames.size() or plan.cuts.has(f+1) or plan.frames[f].owner!=i:
				break
			scans[i][f]=[int(e.target),smoothstep(3.,10.,at-f)*(1.-smoothstep(14.,23.,at-f))]
	for f in plan.frames.size():
		for hit in plan.frames[f].get("reactions",[]):
			var track=tracks[int(hit.player)]
			track.head[f]=plan.vec(hit.head)
			track.chest[f]=plan.vec(hit.chest)
			track.balance[f]=Vector3(0,hit.load,0)
	for i in tracks.size():
		if i%plan.count!=0:
			tracks[i].prepare(plan,i,scans[i])
	return tracks

func prepare(plan,i:int,scans:Dictionary):
	var gaze:=Vector2.ZERO
	var previous:=Vector3.ZERO
	var speed:=Vector3.ZERO
	var start:=0
	# Height differences compress as the player bends to meet the ball.
	# Lock both sides of the exact impact, even if there is no event clip.
	var free:=PackedFloat32Array()
	free.resize(head.size())
	free.fill(1.)
	for f in plan.pins[i]:
		if plan.pins[i][f]&3:
			for g in range(maxi(f-6,0),mini(f+9,free.size())):
				free[g]=minf(free[g],smoothstep(1.,7.,absf(g-f-0.5)))
	for f in head.size():
		var frame:Dictionary=plan.frames[f]
		var p:Dictionary=frame.players[i]
		var hip:Vector3=plan.vec(p.points[2])
		var face:Vector3=plan.vec(p.face)
		var left:=Vector3.UP.cross(face)
		var focus:Vector3=plan.vec(frame.ball)
		var carry:bool=frame.owner==i
		if scans.has(f):
			var scan:Array=scans[f]
			focus=focus.lerp(plan.vec(frame.players[scan[0]].points[1]),scan[1])
		var to:Vector3=focus-plan.vec(p.points[0])
		var yaw:=atan2(to.dot(left),to.dot(face))
		# Do not snap between opposite shoulders when the ball passes behind.
		var view:=1.-smoothstep(1.85,PI,absf(yaw))
		var pitch:=atan2(-to.y,Vector2(to.x,to.z).length())
		var target:=Vector2(clampf(yaw,-0.93,0.93)*view,clampf(pitch,-0.52,0.44))
		if carry and not scans.has(f):
			target.x*=0.32
			target.y*=0.8
		if f==0 or plan.cuts.has(f):
			start=f
			gaze=target
			speed=Vector3.ZERO
			previous=hip
		# Limit head speed to avoid a one-frame look across the pitch.
		gaze+=(target-gaze).limit_length(0.45)*0.22
		look[f]=gaze
		var before:=speed
		speed=speed.lerp((hip-previous)*Vector3(30.,0.,30.),0.30)
		previous=hip
		var accel:=(speed-before)*3.
		var strength:=smoothstep(0.,5.,f-start)
		var brace:float=balance[f].y
		var steer:=clampf(accel.dot(left),-1.,1.)*strength
		var brake:=clampf(-accel.dot(before.normalized()),0.,1.)*strength
		balance[f]=Vector3(steer,brace,brake)
		var size:float=(height-1.80)*0.68
		if p.phase=="dive_header":
			free[f]=0.
		head[f]=(head[f]+Vector3.UP*size)*free[f]
		chest[f]=(chest[f]+Vector3.UP*(size*0.52))*free[f]

# Balance is expressed relative to the running body. The outside arm opens
# into turns, both arms spread under braking, and the loaded elbow bends.
static func counterweight(motion:Vector3,side:float,shoulder:Vector3,wrist:Vector3,
		lateral:Vector3,front:Vector3,up:Vector3)->Vector3:
	var outside:=maxf(0.,-side*motion.x)
	var brace:=motion.y
	var brake:=motion.z
	var open:=minf(0.22,0.14*outside+0.09*brake+0.17*brace)
	var lift:=up*(0.07*outside+0.08*brake+0.15*brace)
	var extension:=wrist-shoulder
	return shoulder+extension*(1.-0.12*brace)+lateral*side*open+lift+front*(0.06*brake+0.10*brace)
