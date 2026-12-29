extends "check_contact.gd"

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var recorded:=args.has("--recorded")
	var states:={}
	var contacts:=0
	var peak:=0.
	var lowest:=INF
	var palms:=0
	var seeks:=0
	var stretch:=0.
	for path in args:
		if path.begins_with("--"):
			continue
		var hits:=load_case(path,recorded)
		require(plan.live.enabled,"Missing active body mode")
		for i in plan.live.tracks.size():
			for f in plan.live.tracks[i]:
				var s:Dictionary=plan.live.tracks[i][f]
				states[s.state]=states.get(s.state,0)+1
				if s.state not in ["fall","rise","brace","air","step"]:
					continue
				var t:float=f+0.5 if f+1<plan.frames.size() and not plan.cuts.has(f+1) else float(f)
				pose(i,t)
				var first:=bones()
				for j in [4,5,7,8]:
					stretch=maxf(stretch,first[j].distance_to(first[j+1])-plan.motion[i].arm_length)
				for j in 16:
					require(first[j].y>=0.,"Joint below pitch at %d/%d/%d"%[i,f,j])
				if s.state=="brace":
					lowest=minf(lowest,first[0].y)
					palms+=int(minf(first[6].y,first[9].y)<0.095)
				if f%7==0:
					pose(i,0.)
					pose(i,t)
					require(first==bones(),"Body pose changed after seek")
					seeks+=1
		for hit in hits:
			var t:=Moves.impact_frame(hit)
			var j:=Moves.PARTS.find(hit.part)
			if t<0. or ceili(t)>=plan.frames.size() or plan.cuts.has(ceili(t)) or j<0:
				continue
			pose(int(hit.player),t)
			var error:float=rig.play_marker(j).distance_to(Moves.vec(hit.center))
			if error>0.0001:
				require(false,"Contact mismatch %.5f m %s %s %.3f %s"%[error,hit.action,hit.part,t,path])
			peak=maxf(error,peak)
			contacts+=1
	for k in ["step","fall","brace","rise","air"]:
		require(states.get(k,0)>0,"Missing state "+k)
	require(contacts>10 and seeks>20,"Too little coverage")
	require(lowest<0.30 and palms>=3,"Missing low hip or palm support")
	require(stretch<0.02,"Excessive arm stretch")
	print("ACTIVE RIG recorded=",recorded," states=",states," contacts=",contacts," error_m=",peak," hip_m=",lowest," palms=",palms," seeks=",seeks," arm_stretch_m=",stretch)
	quit(int(errors>0))
