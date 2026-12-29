extends RefCounted

# A jump has two independent clocks. The feet follow takeoff/apex/landing,
# while the upper body meets the ball at the contact tick, even on the way down.
# All times in the plan are absolute replay frames (30 Hz).
const Contest=preload("res://contest.gd")
const Landing=preload("res://air_landing.gd")
const UP := 0.76
const TOP := 1.01
const DOWN := 1.30

static func plan_jumps(plan):
	for i in plan.moves.size():
		if i%plan.count==0:
			continue
		var f:=0
		while f<plan.frames.size():
			if plan.frames[f].players[i].phase!="rise":
				f+=1
				continue
			var start:=f
			var peak:=f
			while f<plan.frames.size() and (f==start or not plan.cuts.has(f)):
				var p:Dictionary=plan.frames[f].players[i]
				if p.phase not in ["rise","descend"]:
					break
				if p.points[2][1]>plan.frames[peak].players[i].points[2][1]:
					peak=f
				f+=1
			if peak<=start or f-peak<2:
				continue
			# The last 'descend' frame can already be back at ground level.
			var end:=f-1
			if plan.frames[end].players[i].points[2][1]>0.97 and f<plan.frames.size() and not plan.cuts.has(f):
				end=f
			var flight:={"start":start,"peak":peak,"end":end}
			var feet:Array=plan.frames[start].players[i].points
			# The jump recording pushes off the right foot. Match the lower
			# boot at launch so the free knee continues the approach stride.
			flight.mirror=feet[3][1]<feet[4][1]
			Contest.prepare(plan,i,flight)
			var hit:=false
			for m in plan.moves[i]:
				if m.clip.begins_with("header ") and m.at>=start-1 and m.at<=end+1:
					m.flight=flight
					hit=true
					break
			# Also show the challenger's jump. Do not steal an existing
			# tackle, save or other contact to do it.
			if not hit and plan.add(i,"jump",peak*4,{"start":TOP-(peak-start+8)/30.,"end":TOP+(end-peak+10)/30.}):
				plan.moves[i].back().flight=flight

	Contest.pair_flights(plan)

static func seconds(f:Dictionary,t:float)->float:
	if t<f.start:
		return UP+(t-f.start)*0.052
	if t<f.peak:
		return remap(t,f.start,f.peak,UP,TOP)
	if t<f.end:
		return remap(t,f.peak,f.end,TOP,DOWN)
	return DOWN+(t-f.end)*0.041

# Plant on the physical boots at both ends. In flight take the tucked knee
# from the jump and retain part of the player's running stride.
static func tuck(f:Dictionary,t:float)->float:
	return 0.70*smoothstep(f.start,f.peak,t)*(1.-smoothstep(f.peak,f.end,t))

static func sink(f:Dictionary,t:float)->float:
	var load:=smoothstep(f.start-8.,f.start-3.,t)*(1.-smoothstep(f.start-3.,f.start,t))
	var land:=smoothstep(f.end-1.,f.end+3.,t)*(1.-smoothstep(f.end+3.,f.end+10.,t))
	return 0.075*load+0.095*land

static func strike(t:float)->float:
	return smoothstep(-9.,-2.,t)*(1.-smoothstep(2.,9.,t))

# Keep the recorded poses relative to the pelvis. The vertical displacement
# of the recording must never be added to the physical flight a second time.
static func sample(rig,m:Dictionary,t:float)->PackedVector3Array:
	var d:float=t-m.get("impact",m.at)
	var body:PackedVector3Array
	if m.has("flight"):
		body=rig.sample_clip("jump",seconds(m.flight,t)/rig.library.jump.duration)
		if m.flight.mirror:
			body=rig.mirrored(body)
	var hit:=strike(d) if m.part==0 else 0.
	if body.is_empty() or hit>0.:
		var header:PackedVector3Array=rig.sample_clip(m.clip,(m.key+d/30.*m.rate)/rig.library[m.clip].duration)
		if body.is_empty():
			body=header
		else:
			for j in range(1,11):
				body[j]=body[j].lerp(header[j]-header[0]+body[0],hit)
	# Keep a jumping player's chest upright enough to challenge for a ball.
	# The source jump tucks the entire body, including the head.
	var hip:=body[0]
	for j in body.size():
		body[j]-=hip
		if j>0 and j<5:
			body[j].z*=0.55
	return body

# Track the incoming ball, then follow the exit direction. A miss has no nod.
static func neck_turn(m:Dictionary,t:float)->Basis:
	var d:float=t-m.impact
	var follow:=smoothstep(-3.,4.,d)
	var yaw:=lerpf(m.look_in,m.look_out,follow)
	var pitch:=lerpf(-0.24,0.32,follow)
	var amount:=strike(d)
	return Basis(Vector3.UP,yaw*amount)*Basis(Vector3.RIGHT,pitch*amount)
