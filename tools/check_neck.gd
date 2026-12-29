extends SceneTree

# Compare the same skeleton, move and subframe with and without tracking.
const Moves=preload("res://moves.gd")
const Rig=preload("res://player.gd")
const Recorded=preload("res://recorded.gd")
var rig=Rig.new()
var plan
var errors:=0
var headers:=0
var misses:=0
var peak:=0.
var max_gap:=0.
var before_total:=0.
var after_total:=0.
var samples:=0

func require(ok:bool,reason:String):
	if not ok:
		errors+=1
		if errors<10:
			push_error(reason)

func pose(i:int,t:float)->Transform3D:
	var f:=floori(t)
	var u:=t-f
	var g:=mini(f+1,plan.frames.size()-1)
	rig.pose_match(plan.frames[f].players[i],plan.frames[g].players[i],u,t,plan,i)
	return rig.get_bone_global_pose(3)

func check_move(i:int,m:Dictionary):
	var t:float=m.get("impact",m.at)
	var key:Dictionary=m.neck_track
	var first:=ceili(maxf(t-16.,m.first)*4.)
	var last:=floori(minf(t+(5. if key.is_empty() else 14.),m.last)*4.)
	var previous:Quaternion
	var twist:=0.
	for k in range(first,last+1):
		var cursor:=k*0.25
		m.erase("neck_track")
		var plain:=pose(i,cursor)
		var nape:Transform3D=rig.get_bone_global_pose(2)
		m.neck_track=key
		var head:=pose(i,cursor)
		var neck:Transform3D=rig.get_bone_global_pose(2)
		require(head.origin.distance_to(plain.origin)<0.0001,"Head marker changed")
		require(nape.origin.distance_to(neck.origin)<0.0001,"Neck marker changed")
		for bone in [head,neck]:
			require(bone.is_finite() and absf(bone.basis.determinant()-1.)<0.0001,"Invalid head or neck")
		twist=maxf(twist,nape.basis.z.angle_to(neck.basis.z))
		# Measure the angle to the actual ball 100-267 ms before contact.
		if not key.is_empty() and cursor>=t-8. and cursor<=t-3.:
			var ball:Vector3=plan.ball_at(int(cursor),fposmod(cursor,1.))
			var target:Vector3=(ball-head.origin).normalized()
			before_total+=plain.basis.z.angle_to(target)
			after_total+=head.basis.z.angle_to(target)
			samples+=1
		var orientation:=head.basis.get_rotation_quaternion()
		if k>first:
			peak=maxf(peak,previous.angle_to(orientation))
		previous=orientation
	if key.is_empty():
		require(m.clip=="jump" and not m.has("impact"),"Added a strike to a missed jump")
		misses+=1
	else:
		require(twist>0.01,"Neck never turned")
		var a:=pose(i,t-3.)
		var b:=pose(i,t+4.)
		require(a.basis.z.angle_to(b.basis.z)>0.14,"No follow-through")

func _initialize():
	call_deferred("check")

func check():
	var args:=OS.get_cmdline_user_args()
	var bank:Dictionary=FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	root.add_child(rig)
	rig.setup(bank,true)
	for path in args:
		if path.begins_with("--"):
			continue
		var data:Dictionary=JSON.parse_string(FileAccess.get_file_as_string(path))
		plan=Moves.new(data,bank,Moves.restarts_at(data))
		if args.has("--recorded"):
			plan.recorded=Recorded.open(path+".pose",data,FileAccess.get_file_as_bytes(path).size())
			require(plan.recorded!=null,"Missing matched gait in "+path)
		for i in plan.moves.size():
			for move in plan.moves[i]:
				if move.has("neck_track") and move.neck_track.is_empty():
					check_move(i,move)
		for c in data.outcome.contacts:
			if c.action!="header" or not c.has("heading"):
				continue
			var t:=Moves.impact_frame(c)
			var i:=int(c.player)
			var m=plan.current(i,t)
			require(m!=null and m.has("neck_track"),"Missing measured header at "+path)
			if m==null or not m.has("neck_track"):
				continue
			headers+=1
			var at:=pose(i,t)
			var gap:=at.origin.distance_to(Moves.vec(c.center))
			max_gap=maxf(max_gap,gap)
			require(gap<0.0001,"Head missed contact")
			check_move(i,m)
			require(pose(i,t).is_equal_approx(at),"Seeking changes the pose")
	require(headers>0 and samples>0,"No headers tested")
	require(after_total<before_total,"No improvement in gaze at the incoming ball")
	require(peak<deg_to_rad(6.),"Abrupt turn at 120 Hz")
	print("NECK headers=",headers," misses=",misses," samples=",samples," step_deg=",rad_to_deg(peak),
		" approach_deg=",rad_to_deg(before_total/maxi(samples,1))," -> ",rad_to_deg(after_total/maxi(samples,1)),
		" error_m=",max_gap," recorded=",args.has("--recorded"))
	quit(int(errors>0))
