extends RefCounted

# All times are 30 Hz replay cursors. Precompute the stance intervals in
# world space so a scrub, a reverse seek and a normal run give the same IK.
const BodyIK=preload("res://whole_body.gd")
const Pressure=preload("res://pressure.gd")
const FLAT:=Vector3(1.,0.,1.)
const MAX_HEIGHT:=0.119
const MAX_STEP:=0.035
const MAX_DRIFT:=0.075
const LEAD:=8

static func build(plan)->Array:
	var tracks:=[]
	for i in plan.moves.size():
		var track:=PackedVector3Array()
		if i%plan.count!=0:
			var n:int=plan.frames.size()
			track.resize(2*n)
			var boots:=PackedVector3Array()
			boots.resize(2*n)
			boots.fill(Vector3.UP)
			for f in n:
				if plan.cuts.has(f) or plan.cuts.has(f+1) or plan.pins[i].has(f) or plan.pins[i].has(f-1):
					continue
				if plan.frames[f].players[i].phase in Pressure.RESTING or plan.current(i,f)!=null:
					continue
				# Both endpoints of a fractional recovery sample belong to that step.
				if plan.recovery[i].has(f) or plan.recovery[i].has(f-1) or plan.air_landings[i].has(f) or plan.air_landings[i].has(f-1):
					continue
				# Use the same nominal marker as the recovery step, including
				# the recorded stride's phase and its blend to physics.
				var pair:PackedVector3Array=plan.Recovery._boots(plan,i,f)
				boots[2*f]=pair[0]
				boots[2*f+1]=pair[1]
			for j in 2:
				_plants(boots,track,j,n)
				_clearance(boots,track,j,n)
		tracks.append(track)
	return tracks

# Store (anchor.x, weight, anchor.z) for each boot. A passing swing
# can be low for one frame. Only plant on a sustained, slow contact.
static func _plants(boots:PackedVector3Array,track:PackedVector3Array,j:int,n:int):
	var start:=0
	while start<n:
		var initial:=boots[2*start+j]
		if initial.y>MAX_HEIGHT:
			start+=1
			continue
		var end:=start+1
		var sum:=initial
		while end<n:
			var point:=boots[2*end+j]
			if point.y>MAX_HEIGHT or point.distance_to(boots[2*end+j-2])>MAX_STEP or point.distance_to(initial)>MAX_DRIFT:
				break
			sum+=point
			end+=1
		if end-start>=3:
			var anchor:=sum/float(end-start)
			for f in range(start,end):
				anchor.y=smoothstep(0.,2.,minf(f-start+1.,end-f))
				track[2*f+j]=anchor
		start=end

# A free shoe moving quickly across the grass needs a little clearance
# during toe-off and touchdown. Encode lift in metres as a negative weight
# only on unplanted samples, away from any protected action.
static func _clearance(boots:PackedVector3Array,track:PackedVector3Array,j:int,n:int):
	for f in range(1,n-1):
		var k:=2*f+j
		if track[k].y>0. or boots[k].y>0.14 or boots[k-2].y>0.6 or boots[k+2].y>0.6:
			continue
		var speed:=((boots[k+2]-boots[k-2])*FLAT).length()*15.
		var rise:=0.022*smoothstep(0.55,2.1,speed)*(1.-smoothstep(0.09,0.14,boots[k].y))
		track[k]=Vector3.DOWN*rise

# Anticipate a controllable incoming pass, not the striker's backswing.
# Keep the arrival offset relative to the future hip to avoid reaching
# for a world position that the runner has not yet reached.
static func approach(plan,contacts:Array)->Array:
	var tracks:=[]
	for i in plan.moves.size():
		tracks.append({})
	for c in contacts:
		if c.action!="trap" or not c.part.ends_with("boot"):
			continue
		var i:=int(c.player)
		var t:float=plan.impact_frame(c)
		var f:=floori(t)
		if i%plan.count==0 or f<2 or f+1>=plan.frames.size() or plan.cuts.has(f+1):
			continue
		if plan.current(i,t)!=null:
			continue
		var first:=f
		for k in range(f-1,maxi(f-LEAD-1,-1),-1):
			if plan.cuts.has(k+1) or plan.pins[i].has(k) or plan.pins[i].has(k-1):
				break
			if plan.frames[k].players[i].phase in Pressure.RESTING or plan.current(i,k)!=null:
				break
			first=k
		if f-first<3:
			continue
		var a:Vector3=plan.vec(plan.frames[f].players[i].points[2])
		var b:Vector3=plan.vec(plan.frames[f+1].players[i].points[2])
		var center:Vector3=plan.vec(c.center)
		var target:=center-a.lerp(b,t-f)*FLAT
		var facing:Vector3=(plan.vec(c.ball)-center)*FLAT
		var entry:={"first":first,"t":t,"leg":plan.boot(c.part),"offset":target,"facing":facing.normalized()}
		for k in range(first,f):
			tracks[i][k]=entry
	return tracks

# Lowest point on the two ellipsoids used by player.gd for the boot
# and its sole. Flat on turf, the collision centre is at 85 mm.
static func bottom(boot:Basis)->float:
	var up:=Vector3(boot.x.y,boot.y.y,boot.z.y)
	var shell:=-0.015*up.y-(up*Vector3(0.0595,0.055,0.1355)).length()
	var sole:=-0.048*up.y-(up*Vector3(0.061,0.022,0.1365)).length()
	return 0.049*up.z+minf(shell,sole)

static func apply(plan,i:int,t:float,move,pelvis:Vector3,hips:Vector3,ankles:Array[Vector3],feet:Array[Basis],pinned:Array,toe_y:float,freedom:float):
	if move!=null or plan.foot_lock.is_empty():
		return
	var f:=floori(t)
	if plan.recovery[i].has(f) or plan.air_landings[i].has(f) or plan.pins[i].has(f):
		return
	var track:PackedVector3Array=plan.foot_lock[i]
	var g:=mini(f+1,plan.frames.size()-1)
	var foot:=Vector3(0.,toe_y,0.11)
	var arrival:Dictionary=plan.foot_approach[i].get(f,{})
	for j in 2:
		if pinned[j+3]>0.:
			continue
		var a:=track[2*f+j]
		var b:=track[2*g+j]
		var w:=lerpf(maxf(0.,a.y),maxf(0.,b.y),t-f)
		var rise:=lerpf(maxf(0.,-a.y),maxf(0.,-b.y),t-f)
		var socket:=pelvis+hips*(1.-2.*j)*0.095
		var boot:=feet[j]
		var toe:=ankles[j]+boot*foot
		var desired:=toe+Vector3.UP*rise
		if w>0.:
			var anchor:=a.lerp(b,t-f) if minf(a.y,b.y)>0. else (a if a.y>0. else b)
			var change:=((anchor-toe)*FLAT).limit_length(MAX_DRIFT)
			var rolled:=BodyIK.roll(socket,ankles[j]+change*w,boot)
			# A compliant sole absorbs part of the step vertically. A rigid
			# floor snap would interrupt toe-off when the boot starts rolling.
			change.y=0.55*clampf((rolled*foot).y-bottom(rolled)-toe.y,-0.04,0.04)
			desired+=change*w
		if w<1. and not arrival.is_empty() and arrival.leg==j:
			var dt:float=arrival.t-t
			var load:=smoothstep(arrival.first,arrival.first+4.,t)*smoothstep(1.,3.,dt)
			var reach:=load*smoothstep(0.095,0.15,toe.y)*(1.-w)
			var aim:Vector3=pelvis*FLAT+arrival.offset
			var yaw:float=(boot.z*FLAT).signed_angle_to(arrival.facing,Vector3.UP)
			feet[j]=Basis(Vector3.UP,clampf(yaw,-0.28,0.28)*reach)*boot
			desired+=(aim-toe).limit_length(0.055)*reach
		# With no free leg channel, keep the original physical marker and
		# pivot the receiving boot about it. Fade translation back in with
		# the recorded pose, including near a protected event.
		desired=toe.lerp(desired,smoothstep(0.,0.35,freedom))
		if desired==toe and boot==feet[j]:
			continue
		# Project only as much as the correction requires. An existing
		# overreach belongs to the whole-body solver, even at zero load.
		if freedom<=0.:
			ankles[j]=toe-feet[j]*foot
			continue
		var original:=toe-BodyIK.roll(socket,ankles[j],boot)*foot
		var limit:=maxf(BodyIK.REACH,original.distance_to(socket))
		feet[j]=BodyIK.roll(socket,desired-feet[j]*foot,feet[j])
		ankles[j]=socket+(desired-feet[j]*foot-socket).limit_length(limit)
