extends "check_contact.gd"

const Language=preload("res://body_language.gd")

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var recorded:=args.has("--recorded")
	load_case(args[0],recorded)
	check_tracks()
	check_balance()
	var contacts:=load_case(args[1],recorded)
	check_landing(contacts)
	if errors==0:
		print("BODY OK recorded=",recorded)
	quit(int(errors>0))

func check_tracks():
	var tracking:=Language.build(plan,[])
	var scans:=0
	var reactions:=0
	var peak:=0.
	var slew:=0.
	for i in plan.motion.size():
		var track:Language=plan.motion[i]
		if i%plan.count==0:
			continue
		for f in track.look.size():
			var eye:=track.look[f]
			require(eye.is_finite() and absf(eye.x)<=0.931 and absf(eye.y)<=0.521,"Head rotation limit")
			if f>0 and not plan.cuts.has(f):
				slew=maxf(slew,eye.distance_to(track.look[f-1]))
			if plan.frames[f].owner==i and eye.distance_to(tracking[i].look[f])>0.15:
				scans+=1
			if track.balance[f].y>0.:
				reactions+=1
				var deflection:=track.head[f]*Vector3(1.,0.,1.)
				peak=maxf(peak,deflection.length())
	require(slew<0.101 and scans>10,"No controlled check of the receiver")
	require(reactions>100 and peak>0.08 and peak<0.29,"Missing or excessive body response")
	var tall:Language=plan.motion[5]
	var short_player:Language=plan.motion[15]
	require(is_equal_approx(tall.height,1.86) and tall.mass==81 and is_equal_approx(short_player.height,1.70) and short_player.mass==78,"Replay profile mismatch")
	print("TRACKS reactions=",reactions," peak horizontal head m=",peak," gaze step rad=",slew," scan frames=",scans)

func check_balance():
	var wrist:=0.
	var turn:=0.
	var shift:=0.
	for i in plan.motion.size():
		if i%plan.count==0:
			continue
		var track:Language=plan.motion[i]
		for f in range(2,track.look.size()-1,5):
			if plan.current(i,f)!=null or plan.cuts.has(f+1):
				continue
			var load:=track.balance[f]
			if load.length()<0.60:
				continue
			var look:=track.look[f]
			pose(i,f)
			var active:=bones()
			var facing:Basis=rig.get_bone_global_pose(3).basis
			track.balance[f]=Vector3.ZERO
			pose(i,f)
			var idle:=bones()
			for k in [6,9]:
				wrist=maxf(wrist,idle[k].distance_to(active[k]))
			track.balance[f]=load
			track.look[f]=Vector2.ZERO
			pose(i,f)
			var forward:Basis=rig.get_bone_global_pose(3).basis
			turn=maxf(turn,facing.z.angle_to(forward.z))
			for k in [0,1,3,12,15]:
				shift=maxf(shift,active[k].distance_to(rig.get_bone_global_pose(k).origin))
			track.look[f]=look
			pose(i,f+0.5)
			pose(i,f)
			require(bones()==active and rig.get_bone_global_pose(3).basis==facing,"Seeking changed body pose")
	require(wrist>0.08 and turn>0.40 and shift<0.0001,"Balancing or gaze broke constraints")
	print("BALANCE peak wrist m=",wrist," gaze rad=",turn," marker shift m=",shift)

func check_landing(contacts:Array):
	var peak:=0.
	var responses:=0
	for f in plan.frames.size():
		for hit in plan.frames[f].get("reactions",[]):
			if hit.opponent!=null or hit.load<0.25:
				continue
			var i:=int(hit.player)
			var track:Language=plan.motion[i]
			pose(i,f)
			var p:=bones()
			var offset:=track.head[f]
			track.head[f]=offset-Moves.vec(hit.head)
			pose(i,f)
			var displacement:=p[3]-bones()[3]
			require(displacement.distance_to(Moves.vec(hit.head))<0.0001,"Landing impulse missing from skeleton")
			peak=maxf(peak,displacement.length())
			track.head[f]=offset
			responses+=1
	var error:=0.
	var count:=0
	for c in contacts:
		if c.action!="header":
			continue
		var t:=Moves.impact_frame(c)
		pose(int(c.player),t)
		error=maxf(error,rig.play_marker(0).distance_to(Moves.vec(c.center)))
		count+=1
	require(responses>0 and peak>0.01,"No landing response on skeleton")
	require(count==4 and error<0.0001,"Header drifted at impact")
	print("LANDING samples=",responses," peak offset m=",peak," headers=",count," contact error m=",error)
