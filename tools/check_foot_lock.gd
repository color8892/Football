extends "check_contact.gd"

# Use the same replay, other motion layers, and samples on both sides of
# the comparison. Classify quiet steps from the uncorrected rig alone.
const Lock=preload("res://foot_lock.gd")
var slip:=Vector2.ZERO
var hover:=Vector2.ZERO
var ground:=Vector2.ZERO
var plants:=0
var low_speed:=Vector2.ZERO
var low_count:=Vector2i.ZERO
var turns:=0
var peak_turn:=0.
var guided:=0
var advance:=0.
var worst:=0.
var max_shift:=0.

func check_runner(i:int):
	var tracks:Array=plan.foot_lock
	var previous:=[]
	var check_at:=-1.
	for f in plan.frames.size():
		plan.foot_lock=[]
		pose(i,f)
		var base:=[rig.get_bone_global_pose(12),rig.get_bone_global_pose(15)]
		plan.foot_lock=tracks
		pose(i,f)
		if plan.cuts.has(f):
			previous.clear()
		var now:=[]
		for j in 2:
			var old:Transform3D=base[j]
			var after:Transform3D=rig.get_bone_global_pose(12+3*j)
			var toe:=old*Vector3(0,rig.toe_y,0.11)
			var new_toe:Vector3=rig.play_marker(3+j)
			max_shift=maxf(max_shift,toe.distance_to(new_toe))
			if rig.free_legs<=0.:
				require(new_toe.distance_to(toe)<0.0001,"Moved a physical foot anchor")
			if plan.cuts.has(f) or plan.pins[i].has(f) or plan.current(i,f)!=null or plan.recovery[i].has(f) or plan.air_landings[i].has(f):
				require(old.is_equal_approx(after),"Moved a reserved foot")
			now.append([toe,new_toe])
			if previous.is_empty():
				continue
			# Also retain A40's low-boot metric, including fast touches
			# and swing-throughs, with independent counts on each side.
			for k in 2:
				if maxf(previous[j][k].y,now[j][k].y)<0.095:
					low_count[k]+=1
					low_speed[k]+=((previous[j][k]-now[j][k])*Lock.FLAT).length()*30.
			var prior:Vector3=previous[j][0]
			if maxf(prior.y,toe.y)>0.119 or prior.distance_to(toe)>0.035:
				continue
			plants+=1
			if check_at<0. and toe.distance_to(new_toe)>0.003:
				check_at=f-0.5
			slip+=Vector2(((prior-toe)*Lock.FLAT).length(),((previous[j][1]-new_toe)*Lock.FLAT).length())*30.
			var heights:=Vector2(old.origin.y+Lock.bottom(old.basis),after.origin.y+Lock.bottom(after.basis))
			hover+=heights.max(Vector2.ZERO)
			ground+=heights.abs()
		previous=now
	if check_at>=0.:
		pose(i,check_at)
		var expected:=bones()
		pose(i,0.)
		pose(i,check_at)
		require(expected==bones(),"Seek changed planted foot")
	sample_arrivals(i)

func sample_arrivals(i:int):
	var track:Dictionary=plan.foot_approach[i]
	for f in track:
		var t:float=f+0.5
		var window:Dictionary=track[f]
		var j:int=window.leg
		plan.foot_approach[i]={}
		pose(i,t)
		var plain:Vector3=rig.play_marker(3+j)
		var axis:Vector3=rig.get_bone_global_pose(12+3*j).basis.z
		var target:Vector3=rig.play_marker(2)*Lock.FLAT+window.offset
		plan.foot_approach[i]=track
		pose(i,t)
		var toe:Vector3=rig.play_marker(3+j)
		var angle:=axis.angle_to(rig.get_bone_global_pose(12+3*j).basis.z)
		if angle>0.01:
			turns+=1
			peak_turn=maxf(peak_turn,angle)
		if rig.free_legs<=0.:
			require(plain.distance_to(toe)<0.0001,"Anticipation moved a physical marker")
		if plain.distance_to(toe)<0.001:
			continue
		var active:=bones()
		pose(i,0.)
		pose(i,t)
		require(bones()==active,"Seek changed predictive IK")
		require(plain.distance_to(toe)<0.057,"Excessive predictive step")
		advance+=plain.distance_to(target)-toe.distance_to(target)
		guided+=1

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var contacts:=load_case(args[0],args.has("--recorded"))
	require(is_equal_approx(Lock.bottom(Basis.IDENTITY),-0.07),"Wrong neutral sole height")
	for i in plan.moves.size():
		if i%plan.count!=0:
			check_runner(i)
	var hits:=0
	for c in contacts:
		if not c.part.ends_with("boot"):
			continue
		var t:=Moves.impact_frame(c)
		var f:=floori(t)
		if t<=f or f<0 or f+1>=plan.frames.size() or plan.cuts.has(f+1):
			continue
		pose(int(c.player),t)
		var toe:Vector3=rig.play_marker(Moves.PARTS.find(c.part))
		worst=maxf(worst,toe.distance_to(Moves.vec(c.center)))
		hits+=1
	require(hits>0 and worst<0.0001,"Lost a subframe contact")
	require(turns>0 and peak_turn<0.35,"Missing or excessive predictive foot rotation")
	var low_mean:=low_speed/Vector2(low_count.max(Vector2i.ONE))
	if plan.recorded!=null:
		require(plants>100 and slip.y<slip.x,"No reduction in drift")
		require(ground.y<ground.x and hover.y<hover.x,"Worse grounding")
		require(max_shift<0.09,"Excessive marker displacement")
		require(guided>0 and advance>0.,"No measurable preparation for reception")
		require(low_mean.y<low_mean.x,"More slip when including fast swings")
	else:
		require(max_shift<0.0001 and guided==0,"Changed a physical trajectory")
	print("RECEIVE yaw_samples=",turns," peak_deg=",rad_to_deg(peak_turn))
	print("LOW BOOTS samples=",low_count," before/after slip_m_s=",low_mean)
	print("FOOT LOCK recorded=",plan.recorded!=null," samples=",plants," before/after slip_m_s=",slip/maxi(1,plants)," hover_m=",hover/maxi(1,plants)," abs_height_m=",ground/maxi(1,plants)," max_offset_m=",max_shift," guided=",guided," mean_advance_m=",advance/maxi(1,guided)," contacts=",hits," error_m=",worst)
	quit(int(errors>0))
