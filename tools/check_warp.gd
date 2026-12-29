extends "check_aerial.gd"

func check_step():
	# Isolate the approach from downstream IK: the planted boot is immutable,
	# and the swing leg and hips must follow a shorter or longer ball.
	var feet:=[Basis.IDENTITY,Basis.IDENTITY]
	var start:=[Vector3(0.1,0.07,0.),Vector3(-0.1,0.28,0.)]
	for direction in [-1.,1.]:
		var w:={"start":0.,"end":16.,"miss":Vector3.BACK*0.4*direction,"yaw":direction*0.12,"pins":{}}
		var table:=[{8:w}]
		var pins:=[0.,0.,0.,0.,0.,0.,0.]
		var ankles:=start.duplicate()
		var body:=[Vector3.UP*1.6,Vector3.UP*1.3,Vector3.UP*0.9]
		var yaw:float=Moves.Warp.apply(table,0,8.,body,Vector3.RIGHT,ankles,feet,pins,0.015,1.)
		require(ankles[0]==start[0],"Planted foot moved")
		require(ankles[1].z*direction>0.04 and body[2].z*direction>0.03,"Stride did not follow the ball")
		require(yaw*direction>0.10 and body[2].y<0.9,"Missing hip rotation or loading")
		ankles=start.duplicate()
		pins[4]=1.
		Moves.Warp.apply(table,0,8.,body,Vector3.RIGHT,ankles,feet,pins,0.015,1.)
		require(ankles==start,"Moved an airborne contact pin")

# Compare actual post-IK skeletons with the same clips, recording and pins.
func check():
	check_step()
	var args:=OS.get_cmdline_user_args()
	var data:Dictionary=JSON.parse_string(FileAccess.get_file_as_string(args[0]))
	var bank:Dictionary=FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	root.add_child(rig)
	rig.setup(bank,true)
	plan=Moves.new(data,bank,Moves.restarts_at(data))
	if args.has("--recorded"):
		plan.recorded=Recorded.open(args[0]+".pose",data,FileAccess.get_file_as_bytes(args[0]).size())
		require(plan.recorded!=null,"Missing matched running")
	var warps:Array=plan.warps
	var windows:={}
	var peak:=0.
	var stride:=0.
	var count:=0
	for i in warps.size():
		for f in warps[i]:
			var w:Dictionary=warps[i][f]
			if f==w.start:
				windows[w.action]=windows.get(w.action,0)+1
			require(f==w.start or not plan.cuts.has(f),"Warp crosses a cut")
			for t in [float(f),f+0.5]:
				plan.warps=[]
				pose(i,t)
				var boot:=[rig.play_marker(3),rig.play_marker(4)]
				var hip:Vector3=rig.play_marker(2)
				plan.warps=warps
				pose(i,t)
				var diff:float=hip.distance_to(rig.play_marker(2))
				require(diff<0.10,"Large pelvis correction %.5f"%diff)
				if t==w.start or t>=w.end:
					require(diff<0.00001,"Warp discontinuity")
				peak=maxf(peak,diff)
				count+=int(diff>0.001)
				for j in 2:
					var toe:Vector3=rig.play_marker(3+j)
					stride=maxf(stride,toe.distance_to(boot[j]))
					require(toe.is_finite() and toe.y>0.,"Invalid boot")
				var posed:Transform3D=rig.get_bone_global_pose(0)
				pose(i,0.)
				pose(i,t)
				require(posed.is_equal_approx(rig.get_bone_global_pose(0)),"Seek changed approach")
	var hits:=0
	var worst:=0.
	for hit in data.outcome.contacts:
		var t:=Moves.impact_frame(hit)
		if t<=floorf(t) or t<0. or ceili(t)>=plan.frames.size() or plan.cuts.has(ceili(t)):
			continue
		if hit.action not in Moves.STRIKES and not hit.part.ends_with("boot"):
			continue
		pose(int(hit.player),t)
		var actual:Vector3=rig.play_marker(Moves.PARTS.find(hit.part))
		worst=maxf(worst,actual.distance_to(Moves.vec(hit.center)))
		hits+=1
	require(count>0 and peak>0.002,"No measurable approach")
	require(stride>0.0001 and stride<0.08,"Invalid stride %.5f"%stride)
	require(hits>0 and worst<0.0001,"Contact error %.6f"%worst)
	print("WARP windows=",windows," changed_60Hz=",count," peak_m=",peak," stride_m=",stride," hits=",hits," error_m=",worst)
	quit(int(errors>0))
