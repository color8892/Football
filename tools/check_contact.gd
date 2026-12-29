extends "check_aerial.gd"

func load_case(path:String,recorded:bool)->Array:
	var data:Dictionary=JSON.parse_string(FileAccess.get_file_as_string(path))
	plan=Moves.new(data,rig.library,Moves.restarts_at(data))
	if recorded:
		plan.recorded=Recorded.open(path+".pose",data,FileAccess.get_file_as_bytes(path).size())
		require(plan.recorded!=null,"Missing .pose file for "+path)
	return data.outcome.contacts

func bones()->PackedVector3Array:
	var out:=PackedVector3Array()
	for j in 16:
		var xf:Transform3D=rig.get_bone_global_pose(j)
		require(xf.is_finite() and absf(xf.basis.determinant()-1.)<0.001,"Invalid bone %d"%j)
		out.append(xf.origin)
	return out

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var recorded:=args.has("--recorded")
	load_case(args[0],recorded)
	check_shield()
	load_case(args[1],recorded)
	check_crowd()
	var contacts:=load_case(args[2],recorded)
	check_dive(contacts)
	if errors==0:
		print("CONTACT MOTION OK recorded=",recorded)
	quit(int(errors>0))

func check_shield():
	var samples:=0
	var change:=0.
	var peak:=0.
	for i in plan.moves.size():
		var track:PackedVector3Array=plan.pressure[i]
		for f in track.size():
			if plan.cuts.has(f) or plan.cuts.has(f+1) or i%plan.count==0:
				require(track[f]==Vector3.ZERO,"Pressure through a cut or on the keeper")
			if track[f].y<0.65 or plan.frames[f].players[i].phase!="shield" or plan.current(i,f)!=null:
				continue
			samples+=1
			pose(i,f)
			var with_pressure:=bones()
			peak=maxf(peak,track[f].y)
			var old:=track[f]
			track[f]=Vector3.ZERO
			pose(i,f)
			var neutral:=bones()
			track[f]=old
			for j in [6,9]:
				change=maxf(change,with_pressure[j].distance_to(neutral[j]))
			for j in [0,1,3,12,15]:
				require(neutral[j].distance_to(with_pressure[j])<0.0001,"Pressure moved a physics anchor")
			pose(i,f)
			require(with_pressure==bones(),"Pressure changed after seeking")
	require(samples>5 and change>0.06,"No clear shield")
	print("SHIELD samples=",samples," peak=",peak," max wrist change=",change)

# A capsule for the torso and a sphere for the head, measured against both
# segments of each arm. This is a proxy for intersections, not a skin test.
func overlap(i:int,f:int,at:PackedVector3Array)->Vector3i:
	var tally:=Vector3i.ZERO
	var people:Array=plan.frames[f].players
	for other in people.size():
		var p:Array=people[other].points
		var hip:=Moves.vec(p[2])
		if other==i or at[0].distance_to(hip)>1.3:
			continue
		var head:=Moves.vec(p[0])
		var chest:=Moves.vec(p[1])
		for arm in [4,7]:
			var depth:=0.
			for k in [arm,arm+1]:
				var pair:=Geometry3D.get_closest_points_between_segments(at[k],at[k+1],hip,chest)
				depth=maxf(depth,0.235-pair[0].distance_to(pair[1]))
				var near:=Geometry3D.get_closest_point_to_segment(head,at[k],at[k+1])
				depth=maxf(depth,0.185-head.distance_to(near))
			tally+=Vector3i(1,int(depth>0.),int(depth>0.06))
	return tally

func check_crowd():
	var old:=Vector3i.ZERO
	var now:=Vector3i.ZERO
	var reactions:=0
	for i in plan.moves.size():
		for m in plan.moves[i]:
			if not m.has("flight"):
				continue
			var flight:Dictionary=m.flight
			if flight.push.length()>0.1:
				reactions+=1
				require(rig.Contest.recoil(flight,flight.end+9.).is_zero_approx(),"Did not recover")
			for f in range(flight.start,flight.end+1):
				pose(i,f)
				now+=overlap(i,f,bones())
				var nearby:Array=flight.nearby
				var push:Vector3=flight.push
				flight.nearby=[]
				flight.push=Vector3.ZERO
				pose(i,f)
				old+=overlap(i,f,bones())
				flight.nearby=nearby
				flight.push=push
	require(reactions>0 and old.x==now.x and now.y*2<old.y and now.z<old.z,"Arm clearance did not improve")
	print("CONTEST reactions=",reactions," (samples, overlaps, >6cm) ",old," -> ",now)

func check_dive(contacts:Array):
	var dives:=0
	var hits:=0
	var gap:=0.
	var step:=0.
	for i in plan.moves.size():
		for m in plan.moves[i]:
			if not m.has("plunge"):
				continue
			dives+=1
			var planted:=false
			var last:=PackedVector3Array()
			for n in range(m.first*2,m.last*2+1):
				var t:=n*0.5
				pose(i,t)
				var now:=bones()
				if not last.is_empty():
					for bone in 16:
						step=maxf(step,last[bone].distance_to(now[bone]))
				last=now
				if now[0].y<0.25 and maxf(now[6].y,now[9].y)<0.15:
					planted=true
				for j in [3,5,6,8,9,11,12,14,15]:
					require(now[j].y>0.02,"Joint below ground")
			require(planted and last[0].y>0.87,"Failed to land and recover")
	for c in contacts:
		if c.action!="header":
			continue
		hits+=1
		var t:=Moves.impact_frame(c)
		var i:=int(c.player)
		pose(i,t)
		var head:Vector3=rig.play_marker(0)
		var ball:Vector3=plan.ball_at(int(t),t-int(t))
		require(head.y<1.0 and absf(head.distance_to(ball)-0.225)<0.0001,"Not a low forehead contact")
		gap=maxf(gap,maxf(head.distance_to(Moves.vec(c.center)),ball.distance_to(Moves.vec(c.ball))))
		pose(i,t+12.)
		pose(i,t)
		require(rig.play_marker(0).is_equal_approx(head),"Diving header changed after seeking")
	require(dives==4 and hits==4 and gap<0.0001 and step<0.25,"Invalid dive sequence")
	print("DIVE dives=",dives," hits=",hits," max error=",gap," max step at 60 Hz=",step)
