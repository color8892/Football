extends RefCounted

# The match skeleton uses +Z as gaze, +X towards the player's left.
# Preserve the old clip on replays without measured heading data. The
# additional motion is evaluated at the replay cursor, never integrated.
static func prepare(plan,contacts:Array):
	var headers:={}
	for c in contacts:
		if c.action!="header" or not c.has("heading"):
			continue
		var at:float=plan.impact_frame(c)
		headers[roundi(at)]=true
		var move=plan.current(int(c.player),at)
		if move==null or not move.has("impact") or absf(move.impact-at)>0.001:
			continue
		move.neck_track={
			"face":plan.vec(plan.frames[int(at)].players[int(c.player)].face).normalized(),
			"incoming":-plan.vec(c.before).normalized(),
			"outgoing":plan.vec(c.after).normalized(),
			"drive":clampf(c.heading.drive_mps/7.,0.,1.),
			"align":clampf(c.heading.alignment,0.,1.),
			"timing":clampf(c.heading.timing,0.,1.),
		}
	if headers.is_empty():
		return
	# Only challengers in flight at an actual header track the ball.
	# A miss adds no strike motion, even on a repeated seek.
	for moves in plan.moves:
		for m in moves:
			if m.clip!="jump" or not m.has("flight"):
				continue
			for frame in range(m.flight.start,m.flight.end+1):
				if headers.has(frame):
					m.neck_track={}
					break

static func look(local:Vector3)->Vector2:
	# As a cross passes behind a player its azimuth wraps. Release the
	# turn instead of snapping from one shoulder to the other.
	var yaw:=atan2(local.x,maxf(0.59,local.z))
	var view:=smoothstep(-1.,-0.08,local.z)
	var flat:=Vector2(local.x,local.z).length()
	var pitch:=atan2(-local.y,flat)
	return Vector2(0.91*yaw*view,clampf(pitch,-0.52,0.4))

static func apply(rig,plan,m:Dictionary,t:float):
	var d:float=t-m.get("impact",m.at)
	var weight:=smoothstep(-16.,-7.,d)*(1.-smoothstep(6.,14.,d))
	weight*=smoothstep(0.,5.,minf(t-m.first,m.last-t))
	if weight<=0.:
		return
	var track:Dictionary=m.neck_track
	var head:Transform3D=rig.get_bone_global_pose(3)
	var neck:Transform3D=rig.get_bone_global_pose(2)
	var base:=neck.basis.orthonormalized()
	var f:=floori(t)
	var dive:=m.has("plunge")
	if dive:
		# The diving clip already lifts the chin while the torso pitches
		# forward. Use that lift, removing the generic contact nod only.
		var nod:=lerpf(-0.12,0.22,smoothstep(-3.,3.,d))*(1.-smoothstep(3.,8.,d))
		base=head.basis*Basis(Vector3.RIGHT,-nod)
	elif not track.is_empty():
		# Shoulder rotation in the takeoff and swing clips can be faster
		# than the observed runner heading. Stabilise the visual reference.
		var face:Vector3=track.face
		var hold:=0.58*smoothstep(-0.3,0.25,face.dot(track.incoming))
		var anchor:=Basis(Vector3.UP.cross(face),Vector3.UP,face)
		var gap:=base.get_rotation_quaternion().angle_to(anchor.get_rotation_quaternion())
		base=base.slerp(anchor,hold*(1.-smoothstep(2.45,PI,gap)))
	var ball:Vector3=plan.ball_at(f,t-f)
	var delta:=ball-head.origin
	var aim:=look(base.transposed()*delta.normalized())
	if track.is_empty():
		# Only follow a missed ball while it remains comfortably in view.
		weight*=0.54*smoothstep(1.05,2.6,delta.length())*(1.-smoothstep(0.,5.,d))
	else:
		# At contact the ball centre is only 22.5 cm from the head. Use
		# the two measured velocities rather than chasing the ball through
		# this singularity. Change direction more slowly on a glancing blow.
		var before:=look(base.transposed()*track.incoming)
		var after:=look(base.transposed()*track.outgoing)
		var power:float=track.drive
		var follow:=smoothstep(-2.,7.-power,d)
		var meet:=smoothstep(-7.,-2.,d)*(1.-smoothstep(4.,13.,d))
		var directed:=before+(after-before).limit_length(0.8)*follow
		aim=aim.lerp(directed,meet)
		var load:=smoothstep(-10.,-3.,d)*(1.-smoothstep(-3.,1.,d))
		var snap:=smoothstep(-2.,3.,d)*(1.-smoothstep(3.,10.,d))
		aim.y+=(-0.12*load+0.30*snap)*(0.47+0.53*power)
		aim.x*=lerpf(1.,0.52,meet*(1.-track.align*track.timing))
		aim.y=clampf(aim.y,-0.59,0.59)
		if dive:
			aim*=0.52
	var facing:=base*Basis(Vector3.UP,aim.x)*Basis(Vector3.RIGHT,aim.y)
	if not dive:
		var angle:=neck.basis.get_rotation_quaternion().angle_to(facing.get_rotation_quaternion())
		if angle>1.19:
			facing=neck.basis.orthonormalized().slerp(facing.orthonormalized(),1.19/angle)
	# Share axial twist between the neck and skull. Both the 19 cm neck
	# segment and the swept head centre stay exactly where the solver put them.
	rig.bone(2,neck.origin,neck.basis*Basis(Vector3.UP,weight*aim.x*0.42))
	rig.bone(3,head.origin,head.basis.orthonormalized().slerp(facing.orthonormalized(),weight).orthonormalized())
