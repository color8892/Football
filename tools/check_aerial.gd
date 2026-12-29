extends SceneTree

# Sample the actual match skeleton, including fractional slow-motion cursors.
const Moves=preload("res://moves.gd")
const Rig=preload("res://player.gd")
const Recorded=preload("res://recorded.gd")
var rig=Rig.new()
var plan
var errors:=0

func require(ok:bool,reason:String):
	if not ok:
		errors+=1
		if errors<8:
			push_error(reason)

func pose(i:int,t:float):
	var f:=int(t)
	var next:=mini(f+1,plan.frames.size()-1)
	var u:=0. if plan.cuts.has(next) else t-f
	rig.pose_match(plan.frames[f].players[i],plan.frames[next].players[i],u,f+u,plan,i)

func _initialize():
	call_deferred("check")

func check_open_play(data:Dictionary):
	var a:Dictionary=data.outcome.aerials[0]
	var i:=int(a.player)
	var t:float=a.meet/4.
	var m=plan.current(i,t)
	require(m!=null and m.has("impact"),"Missing live reception "+a.choice)
	if m==null or not m.has("impact"):
		return
	require(absf(m.impact-t)<1.5,"Unexpected contact time")
	match a.choice:
		"stand":
			require(m.has("look_in") and not m.has("flight"),"Expected standing header")
		"jump":
			require(m.has("look_in") and m.has("flight"),"Expected jumping header")
		"chest":
			require(m.has("cushion"),"Expected chest cushion")
		"dive":
			require(m.has("plunge") and m.last-m.first>=57,"Incomplete dive and recovery")
		_:
			require(false,"Unknown approach")
	for k in range(ceili(m.first*2.),floori(m.last*2.)+1):
		pose(i,k*0.5)
		for bone in 16:
			var xf:Transform3D=rig.get_bone_global_pose(bone)
			require(xf.is_finite() and absf(xf.basis.determinant()-1.)<0.001,"Invalid reception bone")
	print("OPEN PLAY ",a.choice," player ",i," clip ",m.clip)

func check():
	var args:=OS.get_cmdline_user_args()
	var data:Dictionary=JSON.parse_string(FileAccess.get_file_as_string(args[0]))
	var bank:Dictionary=FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	root.add_child(rig)
	rig.setup(bank,true)
	plan=Moves.new(data,bank,Moves.restarts_at(data))
	if args.has("--recorded"):
		plan.recorded=Recorded.open(args[0]+".pose",data,FileAccess.get_file_as_bytes(args[0]).size())
		require(plan.recorded!=null,"Missing matched running")
	if args.has("--open-play"):
		check_open_play(data)
	if args.has("--contacts"):
		var tested:={}
		var worst:=0.
		for c in data.outcome.contacts:
			if c.action not in Moves.STRIKES:
				continue
			var t:=Moves.impact_frame(c)
			var f:=int(t)
			if t<=f or f+1>=data.frames.size() or plan.cuts.has(f+1):
				continue
			pose(int(c.player),t)
			var body:Vector3=rig.play_marker(Moves.PARTS.find(c.part))
			var gap:=maxf(body.distance_to(Moves.vec(c.center)),plan.ball_at(f,t-f).distance_to(Moves.vec(c.ball)))
			require(gap<0.0001,"Missed %s at %.3f by %.5f m"%[c.action,t,gap])
			tested[c.action]=tested.get(c.action,0)+1
			worst=maxf(worst,gap)
		require(not tested.is_empty(),"No subframe contacts")
		print("CONTACTS ",tested," max error ",worst)
		quit(int(errors>0))
		return
	var jumps:=0
	var misses:=0
	var headers:=0
	var landings:=0
	var highest_tuck:=0.
	var max_gap:=0.
	var old_gap:=0.
	for i in plan.moves.size():
		for m in plan.moves[i]:
			if not m.has("flight"):
				continue
			jumps+=1
			misses+=int(m.clip=="jump")
			var f:Dictionary=m.flight
			for k in range(ceili(m.first*2.),floori(m.last*2.)+1):
				var t:=k*0.5
				require(not plan.cuts.has(int(t)) or int(t)==int(m.first),"Jump crosses restart")
				pose(i,t)
				for bone in 16:
					var xf:Transform3D=rig.get_bone_global_pose(bone)
					require(xf.is_finite() and absf(xf.basis.determinant()-1.)<0.001,"Invalid bone %d at %.2f"%[bone,t])
				require(minf(rig.play_marker(3).y,rig.play_marker(4).y)>0.,"Boot below grass")
				var spine:float=rig.play_marker(2).distance_to(rig.play_marker(0))
				require(spine>0.49 and spine<0.94,"Torso length %.3f at %.2f"%[spine,t])
			if f.peak>m.first and f.peak<m.last:
				pose(i,f.peak)
				var feet:Array=plan.frames[f.peak].players[i].points
				for j in 2:
					highest_tuck=maxf(highest_tuck,rig.play_marker(3+j).y-feet[3+j][1])
			if f.end+5<m.last:
				pose(i,f.end+3)
				var hip:float=plan.frames[f.end+3].players[i].points[2][1]
				if hip-rig.play_marker(2).y>0.04:
					landings+=1
	for c in data.outcome.contacts:
		if c.action!="header":
			continue
		headers+=1
		var t:=Moves.impact_frame(c)
		var f:=int(t)
		var u:=t-f
		var i:=int(c.player)
		var hit:=Moves.vec(c.ball)
		var previous:=Moves.vec(data.frames[f].ball).lerp(Moves.vec(data.frames[f+1].ball),u)
		old_gap=maxf(old_gap,previous.distance_to(hit))
		max_gap=maxf(max_gap,plan.ball_at(f,u).distance_to(hit))
		pose(i,t)
		max_gap=maxf(max_gap,rig.play_marker(0).distance_to(Moves.vec(c.center)))
		var head:Transform3D=rig.get_bone_global_pose(3)
		pose(i,t-3.)
		var before:Transform3D=rig.get_bone_global_pose(3)
		pose(i,t+4.)
		var after:Transform3D=rig.get_bone_global_pose(3)
		require(before.basis.z.angle_to(after.basis.z)>0.14,"No follow-through")
		pose(i,t)
		require(rig.get_bone_global_pose(3).is_equal_approx(head),"Seeking changes the header")
	require(headers>0 and jumps>=headers and misses>0,"Need contested headers")
	require(highest_tuck>0.1 and landings>0,"No knee lift or landing compression")
	require(max_gap<0.0001,"Subframe contact missed by %.6f m"%max_gap)
	print("AERIAL jumps=%d challenges_without_touch=%d headers=%d landings=%d max_tuck=%.3f m old_ball_error=%.6f m contact_error=%.6f m recorded=%s"%[jumps,misses,headers,landings,highest_tuck,old_gap,max_gap,plan.recorded!=null])
	quit(int(errors>0))
