extends "check_contact.gd"

# Each arm contributes its worst overlap with the other player's upper
# body at that instant. Include shoulder-to-elbow and elbow-to-wrist.
func clearance(a:PackedVector3Array,b:PackedVector3Array)->Vector3i:
	var result:=Vector3i.ZERO
	for arm in [4,7]:
		var depth:=0.
		for k in [arm,arm+1]:
			for other in [4,5,7,8,0]:
				var pair:=Geometry3D.get_closest_points_between_segments(a[k],a[k+1],b[other],b[other+1])
				var limit:=0.235 if other==0 else 0.11
				depth=maxf(depth,limit-pair[0].distance_to(pair[1]))
			var p:=Geometry3D.get_closest_point_to_segment(b[3],a[k],a[k+1])
			depth=maxf(depth,0.185-p.distance_to(b[3]))
		result+=Vector3i(int(depth>0.),int(depth>0.035),roundi(depth*1000.))
	return result

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var contacts:=load_case(args[0],args.has("--recorded"))
	var old:=Vector3i.ZERO
	var now:=Vector3i.ZERO
	var frames:=0
	var opponents:=0
	var before:=Vector3i.ZERO
	var after:=Vector3i.ZERO
	var peak:=0.
	var step:=0.
	var last:={}
	var shrug:=0.
	for k in range(2*plan.frames.size()-1):
		var t:=k*0.5
		var base:={}
		var paired:={}
		for i in plan.moves.size():
			var m=plan.current(i,t)
			if m==null or not m.has("flight") or t<m.flight.start or t>m.flight.end:
				continue
			pose(i,t)
			var p:=bones()
			paired[i]=p
			var track:Array=m.flight.pairs
			m.flight.pairs=[]
			pose(i,t)
			var q:=bones()
			m.flight.pairs=track
			base[i]=q
			for b in [0,1,3,12,15]:
				require(p[b].distance_to(q[b])<0.0001,"Aerial duel moved a contact marker")
			for arm in [4,7]:
				shrug=maxf(shrug,p[arm].distance_to(q[arm]))
				peak=maxf(peak,p[arm+2].distance_to(q[arm+2]))
				if last.has(i):
					for b in [arm,arm+1,arm+2]:
						step=maxf(step,p[b].distance_to(last[i][b]))
				var length:float=plan.motion[i].arm_length
				for b in [arm,arm+1]:
					require(absf(p[b].distance_to(p[b+1])-length)<0.0001,"Arm reach changed")
		for i in paired:
			for j in paired:
				if j<=i or paired[i][0].distance_to(paired[j][0])>1.3:
					continue
				frames+=1
				var raw:=clearance(base[i],base[j])+clearance(base[j],base[i])
				var guarded:=clearance(paired[i],paired[j])+clearance(paired[j],paired[i])
				old+=raw
				now+=guarded
				if i<plan.count and j>=plan.count:
					opponents+=1
					before+=raw
					after+=guarded
			pose(i,t)
			require(paired[i]==bones(),"Seek or player ordering changed the pose")
		last=paired
	var gap:=0.
	var headers:=0
	for c in contacts:
		if c.action=="header":
			var t:=Moves.impact_frame(c)
			pose(int(c.player),t)
			gap=maxf(gap,rig.play_marker(0).distance_to(Moves.vec(c.center)))
			headers+=1
	print("AIR PAIR frames=",frames," (overlaps, >35mm, total mm) ",old," -> ",now," shoulder m=",shrug," wrist m=",peak," step m=",step," header m=",gap)
	print("AIR OPPONENTS frames=",opponents," ",before," -> ",after," recorded=",args.has("--recorded"))
	require(opponents>50 and after.y<before.y and after.z<before.z,"No improvement against opponents")
	require(shrug>0.01 and shrug<0.0401 and step<0.20,"Abrupt arm correction or shoulder out of range")
	require(headers==4 and gap<0.0001,"Header moved away from the ball")
	require(frames>50 and peak>0.04 and now.x*2<old.x and now.y<old.y and now.z*2<old.z,"No reduction in aerial collisions")
	quit(int(errors>0))
