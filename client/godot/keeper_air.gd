extends RefCounted

# The save clip supplies the run-up and body rotation. Bind the glove action
# and the weight transfer to actual airborne frames, never to standing saves.
static func prepare(plan,i:int,hit:Dictionary,move:Dictionary,contacts:Array):
	var at:float=plan.impact_frame(hit)
	var f:=floori(at)
	if f<0 or f+1>=plan.frames.size() or plan.frames[f].players[i].phase not in ["rise","descend"]:
		return
	var start:=f
	while start>0 and not plan.cuts.has(start) and plan.frames[start-1].players[i].phase in ["rise","descend"]:
		start-=1
	var end:=f
	while end<plan.frames.size()-1 and not plan.cuts.has(end+1) and plan.frames[end+1].players[i].phase in ["rise","descend"]:
		end+=1
	var chest:=Vector3.ZERO
	for k in 2:
		chest+=plan.vec(plan.frames[f+k].players[i].points[1])*(at-f if k else f+1.-at)
	# A second contact can precede the end of the keeper's save clip.
	# Leave room to return to the original markers before that touch.
	var first:float=move.first
	var last:float=move.last
	for other in contacts:
		if other.player!=i or other.tick==hit.tick:
			continue
		var mark:float=plan.impact_frame(other)
		if mark<at:
			first=maxf(first,mark)
		else:
			last=minf(last,mark)
			break
	move.keeper_air={"at":at,"start":start,"end":end,"catch":hit.action=="catch",
		"first":first,"last":last,"offset":plan.vec(hit.center)-chest,"out":plan.vec(hit.after).normalized()}

# A 22 cm vertical rise can take just two frames. Crossfade by flight
# time instead of by height so the head and gloves do not snap on ascent.
static func weight(air:Dictionary,t:float)->float:
	var rise:=smoothstep(air.start-2.,minf(air.at,air.start+4.),t)
	var descent:=1.-smoothstep(maxf(air.at,air.end-5.),air.end+1.,t)
	return rise*descent

static func pulse(t:float,first:float,peak:float,last:float)->float:
	return smoothstep(first,peak,t)*(1.-smoothstep(peak,last,t))

static func apply(rig,plan,i:int,t:float,m:Dictionary):
	var air:Dictionary=m.keeper_air
	var dt:float=t-air.at
	var fade:float=plan.weight(m,t)*smoothstep(air.first,air.first+5.,t)*(1.-smoothstep(air.last-5.,air.last,t))
	var guard:=smoothstep(-7.,-1.,dt)*(1.-smoothstep(air.end+5.,air.end+15.,t))
	var load:=pulse(t,air.start-7.,air.start-2.,air.start+2.)
	var land:=pulse(t,air.end-3.,air.end+2.5,air.end+10.)
	var dip:=fade*smoothstep(0.,2.,absf(dt))*(0.055*load+(0.062 if air.catch else 0.041)*land)
	var reach:=fade*guard
	if dip<=0. and reach<=0.:
		return
	var root:Transform3D=rig.get_bone_global_pose(0)
	var f:=int(t)
	var f2:=mini(f+1,plan.frames.size()-1)
	var now:Vector3=plan.vec(plan.frames[f].players[i].face)
	var following:Vector3=plan.vec(plan.frames[f2].players[i].face)
	var face:=now.lerp(following,t-f).normalized()
	var lateral:=Vector3.UP.cross(face)
	var shift:Vector3=Vector3.DOWN*dip
	# Re-solve both knees with the original boot transforms. The jump height
	# and any horizontal momentum still come directly from the match.
	if dip>0.:
		rig.bone(0,root.origin+shift,root.basis)
		for leg in [10,13]:
			var hip:Vector3=rig.get_bone_global_pose(leg).origin
			var old:Vector3=rig.get_bone_global_pose(leg+1).origin
			var foot:Transform3D=rig.get_bone_global_pose(leg+2)
			foot.origin-=shift
			var knee:Vector3=rig.joint(hip,foot.origin,old-hip+face*0.16,0.452)
			knee=old.lerp(knee,smoothstep(0.,0.015,dip))
			rig.link(leg,hip,knee,face)
			rig.link(leg+1,knee,foot.origin,face)
			rig.bone(leg+2,foot.origin,foot.basis)
	if reach<=0.:
		return
	var chest:Vector3=rig.get_bone_global_pose(1).origin
	var ball:Vector3=plan.ball_at(int(t),t-floorf(t))
	for j in 2:
		var arm:=4+3*j
		var side:=lateral*(1.-2.*j)
		var shoulder:Vector3=rig.get_bone_global_pose(arm).origin
		var elbow:Vector3=rig.get_bone_global_pose(arm+1).origin
		var hand:Transform3D=rig.get_bone_global_pose(arm+2)
		var wrist:=hand.origin
		# Keep the sampled glove centres on both sides of the contact tick,
		# as well as the exact fractional impact. The clip can start its
		# follow-through once those samples have passed.
		var release:=smoothstep(floorf(m.at)+1.,floorf(m.at)+3.,t)
		# The simulation starts recovering the glove immediately. Start the
		# visual follow-through where it actually touched the ball instead.
		if m.part==5+j and dt>0.:
			wrist=wrist.lerp(chest+air.offset,reach*smoothstep(0.,0.5,dt)*(1.-smoothstep(2.,4.,dt)))
		var wanted:=wrist
		if air.catch:
			# Both palms close around the ball, then the elbows yield and
			# secure the ball against the sternum as the keeper comes down.
			var secure:=chest+face*0.33+side*0.14+Vector3.DOWN*0.065
			var cup:=ball-face*0.10+side*0.15+Vector3.DOWN*0.07
			wanted=cup.lerp(secure,smoothstep(2.,10.,dt))
			wanted=wrist.lerp(wanted,smoothstep(0.,2.,dt))
		elif m.part==5+j:
			# Continue the fist along the exit direction for a short time.
			# The glove passes through the swept contact before following.
			var thrust:Vector3=chest+air.offset+air.out*0.32*smoothstep(0.,4.,dt)
			var ready:=chest+face*0.29+side*0.18
			wanted=thrust.lerp(ready,smoothstep(3.,12.,dt))
			wanted=wrist.lerp(wanted,smoothstep(0.,1.5,dt))
		else:
			# The spare hand braces to the side instead of catching empty air.
			wanted=chest+face*0.29+side*0.43+Vector3.UP*(0.25-0.32*smoothstep(0.,8.,dt))
		var limit:=shoulder+(wanted-shoulder).limit_length(0.577)
		if m.part==5+j:
			limit=limit.lerp(wrist,1.-smoothstep(0.,1.5,absf(dt)))
		wrist=wrist.lerp(limit,reach)
		# The original clip can overreach as the keeper leaves the ground.
		# Keep the impact hand exact, even if its contact is at full stretch.
		var solve:=smoothstep(-7.,-6.,dt)*(1.-smoothstep(air.end+11.,air.end+15.,t))
		if m.part==5+j:
			solve*=smoothstep(0.,1.5,absf(dt))
		wrist=wrist.lerp(shoulder+(wrist-shoulder).limit_length(0.579),solve*fade)
		if m.part==5+j and t>=floorf(air.at):
			wrist=(hand.origin-shift).lerp(wrist,release)
		# A raised scapula supplies the last few centimetres of reach at
		# full extension without either stretching the arm or moving the ball.
		var extension:=wrist-shoulder
		shoulder+=(extension-extension.limit_length(0.579)).limit_length(0.065)*(1.-smoothstep(1.5,4.,absf(dt)))*fade
		# Blend the elbow's pole before solving so the forearm length
		# stays constant throughout the transition from the save clip.
		var previous:Vector3=elbow-shoulder.lerp(hand.origin,0.5)
		var pole:=previous.normalized().lerp((side*0.65-face*0.32-Vector3.UP).normalized(),reach)
		elbow=rig.joint(shoulder,wrist,pole,0.29)
		rig.link(arm,shoulder,elbow,face)
		rig.link(arm+1,elbow,wrist,face)
		rig.bone(arm+2,wrist,Basis(Quaternion(Vector3.UP,(wrist-elbow).normalized())))
