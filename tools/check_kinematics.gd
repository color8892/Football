extends "check_aerial.gd"

# Measure the final skeleton after the gait, event clip, contact pins and IK.
# Use contiguous 30 Hz samples, and the exact fractional time for ball touches.
var slide:=0.
var plants:=0
var steps:=0
var long_legs:=0
var worst_reach:=0.
var wrists:=PackedFloat32Array()
var ankles:=PackedFloat32Array()
var knees:=PackedFloat32Array()

func check_runner(i:int):
	var last:=PackedVector3Array()
	var prior:=PackedVector3Array()
	for f in plan.frames.size():
		pose(i,f)
		var now:=PackedVector3Array()
		for k in 16:
			var bone:Transform3D=rig.get_bone_global_pose(k)
			require(bone.is_finite() and absf(bone.basis.determinant()-1.)<0.002,"Invalid bone %d / %d / %d"%[i,f,k])
			now.append(bone.origin)
		for j in 2:
			now.append(rig.play_marker(3+j))
		if plan.cuts.has(f):
			last.clear()
			prior.clear()
		for j in 2:
			var leg:=10+3*j
			var toe:=16+j
			var reach:=now[leg].distance_to(now[leg+2])
			long_legs+=int(reach>0.905)
			worst_reach=maxf(worst_reach,reach)
			require(now[toe].y>=-0.0001,"Boot below grass")
			steps+=1
			if not last.is_empty() and maxf(last[toe].y,now[toe].y)<0.095:
				slide+=((now[toe]-last[toe])*Vector3(1,0,1)).length()*30.
				plants+=1
			if not prior.is_empty():
				var wrist:=6+3*j
				knees.append((now[leg+1]-2.*last[leg+1]+prior[leg+1]).length()*900.)
				ankles.append((now[leg+2]-2.*last[leg+2]+prior[leg+2]).length()*900.)
				wrists.append((now[wrist]-2.*last[wrist]+prior[wrist]).length()*900.)
		prior=last
		last=now

func p99(samples:PackedFloat32Array)->float:
	samples.sort()
	return samples[floori(0.99*samples.size())]

func support_test():
	var tests:=0
	var total:=0.
	for i in plan.moves.size():
		for m in plan.moves[i]:
			if not m.has("kick"):
				continue
			var kick:Dictionary=m.kick
			var t:float=kick.at-2.
			if t<=m.first or plan.weight(m,t)<0.5:
				continue
			var support:int=4-m.leg
			pose(i,t)
			var planted:float=rig.play_marker(support).distance_to(kick.anchor)
			var hip:Vector3=rig.play_marker(2)
			m.erase("kick")
			pose(i,t)
			var free:float=rig.play_marker(support).distance_to(kick.anchor)
			var shift:=hip.distance_to(rig.play_marker(2))
			m.kick=kick
			if free>0.005 and free<0.12:
				require(planted<=free+0.001,"Lost the support point")
				require(shift<0.10,"Excessive weight transfer")
				total+=free-planted
				tests+=1
	require(tests>0 and total>0.01,"No measurable weight transfer onto the support boot")
	print("SUPPORT n=",tests," mean correction_m=",total/maxi(tests,1))

func check():
	var args:=OS.get_cmdline_user_args()
	var data:Dictionary=JSON.parse_string(FileAccess.get_file_as_string(args[0]))
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	plan=Moves.new(data,rig.library,Moves.restarts_at(data))
	if args.has("--recorded"):
		plan.recorded=Recorded.open(args[0]+".pose",data,FileAccess.get_file_as_bytes(args[0]).size())
		require(plan.recorded!=null,"Missing recorded gait")
	for i in plan.moves.size():
		if i%plan.count!=0:
			check_runner(i)
	var error:=0.
	var contacts:=0
	for c in data.outcome.contacts:
		if not c.part.ends_with("boot"):
			continue
		var t:=Moves.impact_frame(c)
		var f:=floori(t)
		if t<=f or f<0 or f+1>=plan.frames.size() or plan.cuts.has(f+1):
			continue
		var i:=int(c.player)
		pose(i,t)
		var part:=Moves.PARTS.find(c.part)
		var boot:Vector3=rig.play_marker(part)
		var gap:=maxf(boot.distance_to(Moves.vec(c.center)),plan.ball_at(f,t-f).distance_to(Moves.vec(c.ball)))
		error=maxf(error,gap)
		contacts+=1
		var knee:Transform3D=rig.get_bone_global_pose(11+(part-3)*3)
		pose(i,0.)
		pose(i,t)
		require(boot.is_equal_approx(rig.play_marker(part)) and knee.is_equal_approx(rig.get_bone_global_pose(11+(part-3)*3)),"Pose changed after seek")
	require(contacts>0 and error<0.0001,"Boot or ball differs from the sweep by %.6f m"%error)
	if args.has("--pressure"):
		# Fixed seed acceptance on the sixty-second counter/balanced fixture.
		require(steps==72040 and contacts>250,"Wrong test replay")
		require(worst_reach<0.93 and long_legs<10,"Overextended legs")
		require(plants>18000,"Insufficient ground contact")
		if plan.recorded!=null:
			require(slide/maxi(plants,1)<0.15,"Excessive foot drift")
			require(p99(ankles)<140. and p99(wrists)<70. and p99(knees)<145.,"Abrupt gait changes")
		support_test()
	print("RIG recorded=",plan.recorded!=null," samples=",steps," plants=",plants," slip_m_s=",slide/maxi(plants,1)," stretched=",long_legs," max_leg_m=",worst_reach," wrist_p99=",p99(wrists)," ankle_p99=",p99(ankles)," knee_p99=",p99(knees)," contacts=",contacts," error_m=",error)
	quit(int(errors>0))
