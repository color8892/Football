extends "check_contact.gd"

const Landing=preload("res://air_landing.gd")
var steps:=0
var braces:=0
var rolls:=0
var skipped:=0
var max_touch:=0.
var max_shift:=0.
var max_drift:=0.
var max_leg:=0.
var max_arm:=0.
var max_step:=0.

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var recorded:=args.has("--recorded")
	for path in args:
		if path=="--recorded":
			continue
		var contacts:=load_case(path,recorded)
		for i in plan.moves.size():
			var track:Dictionary=plan.air_landings[i]
			for m in plan.moves[i]:
				if not m.has("flight"):
					continue
				var first:int=m.flight.end
				if not track.has(first):
					skipped+=1
					continue
				var e:Dictionary=track[first]
				test_event(i,e,track)
				interruptions(i,m,e)
		for c in contacts:
			if c.action=="header":
				pose(int(c.player),Moves.impact_frame(c))
				max_touch=maxf(max_touch,rig.play_marker(0).distance_to(Moves.vec(c.center)))
	require(steps>=2 and braces>0 and rolls>0 and skipped>0,"Need step, brace, roll and unaffected landings")
	require(max_touch<0.0001,"Landing moved a heading contact")
	require(max_drift<0.01,"Supporting hand slipped on the grass")
	require(max_leg<0.015 and max_arm<0.02,"Excessive change in limb length")
	require(max_step<0.20,"Abrupt landing at 120 Hz")
	print("AIR LANDING steps=",steps," braces=",braces," rolls=",rolls," unchanged=",skipped,
		" max step m=",max_step," ankle m=",max_shift," palm drift m=",max_drift,
		" leg error m=",max_leg," arm error m=",max_arm," header m=",max_touch," recorded=",recorded)
	quit(int(errors>0))

func interruptions(i:int,m:Dictionary,e:Dictionary):
	# No landing through a cut, a new touch or possession. Neutralise the
	# balance loss to verify even a close challenge can finish upright.
	var f:int=e.start+5
	plan.cuts[f]=true
	require(Landing.landing(plan,i,m).is_empty(),"Recovery crossed a cut")
	plan.cuts.erase(f)
	plan.pins[i][f]=1
	require(Landing.landing(plan,i,m).is_empty(),"Recovery crossed a contact")
	plan.pins[i].erase(f)
	var owner=plan.frames[f].owner
	plan.frames[f].owner=i
	require(Landing.landing(plan,i,m).is_empty(),"Recovery despite ball control")
	plan.frames[f].owner=owner
	plan.frames[e.start].balance[i]=1.
	require(Landing.landing(plan,i,m).is_empty(),"Stable player fell")
	plan.frames[e.start].balance[i]=e.balance
	if e.kind=="roll":
		plan.cuts[e.start+31]=true
		require(Landing.landing(plan,i,m).get("kind")!="roll","Insufficient time to roll")
		plan.cuts.erase(e.start+31)

func test_event(i:int,e:Dictionary,track:Dictionary):
	var start:int=e.start
	var finish:int=e.end
	var roll:bool=e.kind=="roll"
	var brace:bool=e.kind=="brace"
	var prev:=PackedVector3Array()
	var shift:=0.
	var change:=0.
	var palm_frames:=0
	var low:=2.
	var shoulder:=Vector2.ZERO
	var step:=0.
	# Deliberately seek into the movement before the first forward pass.
	var mid:=start+9.25
	pose(i,mid)
	var saved:=bones()
	for k in range(4*start,4*finish+1):
		var t:=0.25*k
		pose(i,t)
		var now:=bones()
		require(not plan.cuts.has(int(t)) and not plan.pins[i].has(int(t)),"Cut or touch during recovery")
		require(minf(rig.play_marker(3).y,rig.play_marker(4).y)>0.,"Boot underground")
		for j in 16:
			require(now[j].y>0.,"Bone below grass at %.2f"%t)
			if not prev.is_empty():
				step=maxf(step,now[j].distance_to(prev[j]))
		prev=now
		if t>start and t<finish:
			for j in [4,5,7,8,10,11,13,14]:
				var n:float=now[j].distance_to(now[j+1])
				if j>=10:
					max_leg=maxf(max_leg,absf(n-0.452))
				else:
					var length:float=0.29 if roll else plan.motion[i].arm_length
					max_arm=maxf(max_arm,absf(n-length))
		low=minf(low,now[1].y)
		if now[1].y<0.50:
			shoulder.x=minf(shoulder.x,now[4].y-now[7].y)
			shoulder.y=maxf(shoulder.y,now[4].y-now[7].y)
		if brace and t>=start+9 and t<=start+12:
			var palm:=now[6+3*int(e.hand)]
			max_drift=maxf(max_drift,palm.distance_to(e.anchor))
			if rig.palms[int(e.hand)]>0.95 and palm.y<0.065:
				palm_frames+=1
		plan.air_landings[i]={}
		pose(i,t)
		var base:=bones()
		plan.air_landings[i]=track
		shift=maxf(shift,base[0].y-now[0].y)
		if t==start or t==finish:
			require(now==base,"Recovery changed a boundary pose")
		if not roll:
			var swing:=12+3*int(e.leg)
			change=maxf(change,now[swing].distance_to(base[swing]))
			require(now[27-swing].distance_to(base[27-swing])<0.001,"Recovery pulled support foot")
	pose(i,mid)
	require(bones()==saved,"Seeking changed landing")
	max_step=maxf(max_step,step)
	max_shift=maxf(max_shift,change)
	if roll:
		rolls+=1
		require(shift>0.55 and low<0.26 and prev[0].y>0.8,"Roll missing ground or get-up")
		require(shoulder.x< -0.18 and shoulder.y>0.18,"Shoulders failed to roll over")
		print("AIR ROLL player=",i," first=",start," last=",finish," min chest m=",low," shoulder range=",shoulder," max step m=",step)
	elif brace:
		braces+=1
		require(shift>0.36 and palm_frames>=12,"No sustained hand support")
		print("AIR BRACE player=",i," first=",start," hip drop m=",shift," palm samples=",palm_frames)
	else:
		steps+=1
		require(shift>0.05 and change>0.07 and change<0.3,"Missing or excessive recovery step")
