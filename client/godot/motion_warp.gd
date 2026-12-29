extends RefCounted

# Replay-time approach correction. Store sparse windows so that slow playback
# and seeking use the same predicted stride as forward playback. World metres.
const FLAT:=Vector3(1,0,1)
const LEAD:=19
const RELEASE:=2.

static func build(plan,contacts:Array)->Array:
	var tracks:=[]
	var available:=[]
	for i in plan.moves.size():
		tracks.append({})
		available.append(0)
	for hit in contacts:
		var i:=int(hit.player)
		var part:int=plan.PARTS.find(hit.part)
		if i%plan.count==0 or part not in [0,1,3,4]:
			continue
		if hit.action!="trap" and hit.action not in plan.STRIKES:
			continue
		var at:float=plan.impact_frame(hit)
		if at<0. or ceili(at)>=plan.frames.size():
			continue
		var move=plan.current(i,at)
		# Jumping players must finish their adjustment on the grass. Once
		# airborne neither the takeoff point nor the flight may be changed.
		var jump:bool=move!=null and move.has("flight")
		var goal:float=move.flight.start if jump else at
		var end:=floori(goal)
		var first:=maxi(available[i],end-LEAD)
		available[i]=ceili(at)+1
		for f in range(ceili(at),first,-1):
			if plan.cuts.has(f):
				first=f
				break
		if end-first<7:
			continue
		var a:Dictionary=plan.frames[first].players[i]
		var b:Dictionary=plan.frames[first+3].players[i]
		var finish:Dictionary=plan.frames[end].players[i]
		var face:Vector3=plan.vec(finish.face)*FLAT
		var hip:Vector3=plan.vec(a.points[2])*FLAT
		var step:Vector3=(plan.vec(b.points[2])*FLAT-hip)/3.
		var aim:Vector3=plan.vec(hit.center)*FLAT
		if jump:
			aim=plan.vec(finish.points[2])*FLAT
		elif part>=3:
			# Leave room in front and to the side for the striking boot.
			aim-=face*0.32+Vector3.UP.cross(face)*(0.13 if part==3 else -0.13)
		else:
			aim-=face*0.10
		# Error between the requested meeting position and coasting at the
		# current speed. A short ball shortens the stride, a long one extends it.
		var miss:=(aim-hip-step*(goal-first)).limit_length(0.45)
		var forward:Vector3=plan.vec(a.face)*FLAT
		var yaw:=clampf(forward.signed_angle_to(face,Vector3.UP)*0.32,-0.19,0.19)
		var window:={"start":first,"end":goal-RELEASE,"miss":miss,"yaw":yaw,
			"action":hit.action,"pins":plan.pins[i]}
		for f in range(first,ceili(window.end)):
			tracks[i][f]=window
	return tracks

# A contact can constrain either bounding frame and its successor.
# Ease out before that interval and back in afterwards, even between clips
# where plan.grip is not sampled by the player.
static func clearance(pins:Dictionary,t:float,mask:int)->float:
	var f:=floori(t)
	var weight:=1.
	for k in range(f-3,f+3):
		if pins.get(k,0) & mask:
			weight=minf(weight,smoothstep(0.,2.,maxf(k-t,t-k-2.)))
	return weight

static func apply(warps:Array,i:int,t:float,targets:Array,hips:Vector3,ankles:Array,feet:Array,pinned:Array,toe_y:float,freedom:=1.)->float:
	var f:=floori(t)
	if freedom<=0. or i>=warps.size() or not warps[i].has(f):
		return 0.
	var w:Dictionary=warps[i][f]
	var phase:=clampf(inverse_lerp(w.start,w.end,t),0.,1.)
	# Zero value and derivative at both boundaries, including a cut.
	var load:=freedom*16.*phase*phase*(1.-phase)*(1.-phase)
	# Consecutive dribbling contacts can lie within a cross's approach.
	# Keep the touched markers exact even in the gaps between clips.
	load*=clearance(w.pins,t,7)
	if load<=0.:
		return 0.
	var delta:Vector3=w.miss*load
	var yaw:float=w.yaw*load
	var shift:=delta*0.09+Vector3.DOWN*delta.length()*0.045
	for k in 3:
		targets[k]+=shift*(1.-pinned[k])
	for j in 2:
		var toe:Vector3=ankles[j]+feet[j]*Vector3(0,toe_y,0.11)
		var swing:=smoothstep(0.14,0.25,toe.y)*minf(1.-pinned[3+j],clearance(w.pins,t,1<<(3+j)))
		# Reach with the free leg about its hip. Leave the support boot to
		# the plant solver and the final two frames to contact IK.
		var arc:Vector3=(toe-targets[2]-hips*(0.095 if j==0 else -0.095))*FLAT
		var correction:Vector3=delta*0.14+arc.rotated(Vector3.UP,yaw*0.5)-arc
		ankles[j]+=correction.limit_length(0.07)*swing
	return yaw
