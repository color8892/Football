extends "check_contact.gd"

# Validate the same mixed animation, contact pins and gallery selection used
# by match_pitch. A/B poses with the packet omitted prove the solver is visible.
func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var recorded:=args.has("--recorded")
	var shots:={}
	var samples:=0
	var contacts:=0
	var seeks:=0
	var arm_delta:=0.
	var knee_delta:=0.
	var arm_max:=0.
	var peak:=0.
	var lowest:=INF
	for path in args:
		if path.begins_with("--"):
			continue
		var hits:=load_case(path,recorded)
		require(plan.live.enabled and not plan.full.tracks.is_empty(),"Missing full physics mode")
		for shot in plan.full.gallery(plan,hits):
			var m:Dictionary=shot.move
			require(m.view.is_finite() and m.view.length()>0.99,"Invalid camera direction")
			require(m.first<=m.at and m.at<=m.last and m.last<plan.frames.size(),"Gallery bounds")
			for k in range(m.first+1,m.last+1):
				require(not plan.cuts.has(k),"Close-up crosses restart")
			shots[m.full]=shots.get(m.full,0)+1
		for i in plan.full.tracks.size():
			var track:Dictionary=plan.full.tracks[i]
			for f in track:
				# Examine each live reaction and a sample of free gait.
				if not plan.live.tracks[i].has(f) and (f+i)%11!=0:
					continue
				var blend:bool=track.has(f+1) and not plan.cuts.has(f+1)
				var t:float=f+0.5 if blend else float(f)
				var packet:PackedVector3Array=plan.full.sample(i,f,t-f)
				if blend:
					require(packet[5].is_equal_approx(track[f][5].lerp(track[f+1][5],0.5)),"Bad elbow interpolation")
				pose(i,t)
				var first:=bones()
				samples+=1
				for j in 16:
					lowest=minf(lowest,first[j].y)
					require(first[j].y>=0.,"Joint below pitch at %d/%d/%d"%[i,f,j])
				for j in [4,5,7,8]:
					arm_max=maxf(arm_max,first[j].distance_to(first[j+1]))
				if (f+i)%7==0:
					# A seek and a missing packet must not leave stale transforms.
					plan.full.tracks[i]={}
					pose(i,t)
					var neutral:=bones()
					plan.full.tracks[i]=track
					for j in [5,6,8,9]:
						arm_delta=maxf(arm_delta,neutral[j].distance_to(first[j]))
					for j in [11,14]:
						knee_delta=maxf(knee_delta,neutral[j].distance_to(first[j]))
					pose(i,0.)
					pose(i,t)
					require(first==bones(),"Full-body joints changed after seek")
					seeks+=1
		for hit in hits:
			var t:=Moves.impact_frame(hit)
			var j:=Moves.PARTS.find(hit.part)
			if t<0. or ceili(t)>=plan.frames.size() or plan.cuts.has(ceili(t)) or j<0:
				continue
			pose(int(hit.player),t)
			var gap:=maxf(rig.play_marker(j).distance_to(Moves.vec(hit.center)),
				plan.ball_at(floori(t),t-floorf(t)).distance_to(Moves.vec(hit.ball)))
			if gap>0.0001:
				require(false,"Contact mismatch %.6f m %s %s %.3f %s"%[gap,hit.action,hit.part,t,path])
			peak=maxf(peak,gap)
			contacts+=1
	for key in ["duel","jump","header"]:
		require(shots.has(key),"Missing "+key+" close-up")
	require(contacts>0 and seeks>5 and samples>50,"Insufficient full-body coverage")
	require(arm_max<0.32,"Arm overextension")
	require(arm_delta>0.01 and knee_delta>0.005,"Measured joints had no visible effect")
	print("FULL BODY recorded=",recorded," samples=",samples," seeks=",seeks," contacts=",contacts,
		" max_error_m=",peak," arm_m=",arm_max," arm_change_m=",arm_delta," knee_change_m=",knee_delta,
		" lowest_m=",lowest," gallery=",shots)
	quit(int(errors>0))
