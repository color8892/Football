extends "check_contact.gd"

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var actions:={}
	for path in args:
		if path=="--recorded":
			continue
		var contacts:=load_case(path,args.has("--recorded"))
		for c in contacts:
			if c.action not in ["catch","punch"] or c.ball[1]<2.:
				continue
			var i:=int(c.player)
			var m=plan.current(i,Moves.impact_frame(c))
			require(m!=null and m.has("keeper_air"),"No airborne save "+c.action)
			if m!=null and m.has("keeper_air"):
				run_save(i,c,m)
				actions[c.action]=true
	require(actions.has("catch") and actions.has("punch"),"Need both keeper outcomes")
	if errors==0:
		print("KEEPER AIR OK recorded=",args.has("--recorded"))
	quit(int(errors>0))

func run_save(i:int,c:Dictionary,m:Dictionary):
	var a:Dictionary=m.keeper_air
	var t:=Moves.impact_frame(c)
	var original:=m.duplicate()
	original.erase("keeper_air")
	var arm:=6 if c.part=="left_glove" else 9
	var part:=5 if arm==6 else 6
	var mark:=int(c.tick/4)
	for f in [mark,mark+1]:
		if f<plan.frames.size():
			pose(i,float(f))
			var expected:=Moves.vec(plan.frames[f].players[i].points[part])
			require(rig.play_marker(part).distance_to(expected)<0.0001,"Glove released before the pinned samples")
	pose(i,t)
	var contact:=bones()
	var error:=contact[arm].distance_to(Moves.vec(c.center))
	require(error<0.0001,"Keeper missed the glove contact")
	var previous:=PackedVector3Array()
	var last_raw:=PackedVector3Array()
	var step:=0.
	var raw_step:=0.
	var boot_error:=0.
	var length_error:=0.
	var drop:=0.
	var separation:=0.
	var old_separation:=0.
	var follow:=0.
	var old_follow:=0.
	var chest:=0.
	var old_chest:=0.
	for k in range(ceili((maxf(a.start-7.,m.first)-t)*4.),floori((minf(a.end+15.,m.last)-t)*4.)+1):
		var now:=t+0.25*k
		var f:=int(now)
		rig.pose_target(plan.frames[f].players[i],plan.frames[mini(f+1,plan.frames.size()-1)].players[i],now-f,now,plan,i,original)
		var raw:=bones()
		pose(i,now)
		var p:=bones()
		if not previous.is_empty():
			for j in 16:
				var delta:=p[j].distance_to(previous[j])
				step=maxf(step,delta)
				raw_step=maxf(raw_step,raw[j].distance_to(last_raw[j]))
		for j in [4,5,7,8,10,11,13,14]:
			var length:=0.29 if j<10 else 0.452
			var diff:=absf(p[j].distance_to(p[j+1])-length)
			length_error=maxf(length_error,diff)
		for j in [12,15]:
			boot_error=maxf(boot_error,raw[j].distance_to(p[j]))
		if now>=a.end:
			drop=maxf(drop,raw[0].y-p[0].y)
		if k==16:
			separation=p[6].distance_to(p[9])
			old_separation=raw[6].distance_to(raw[9])
			follow=(p[arm]-p[1]).dot(a.out)
			old_follow=(raw[arm]-raw[1]).dot(a.out)
		if k==60:
			chest=p[1].y-0.5*(p[6].y+p[9].y)
			old_chest=raw[1].y-0.5*(raw[6].y+raw[9].y)
		previous=p
		last_raw=raw
	pose(i,t)
	require(bones()==contact,"Keeper pose changed after seeking")
	require(step<0.12 and length_error<0.012,"Abrupt pose change or stretched limb")
	require(drop>0.03 and drop<0.07 and boot_error<0.0001,"Missing landing compression or moved boots")
	if a.catch:
		require(absf(chest)<0.10 and absf(chest)<absf(old_chest)*0.6 and separation<0.34,"Failed to secure the catch")
		print("CATCH chest to grip m=",old_chest," -> ",chest)
	else:
		require(separation>0.50 and separation>old_separation+0.15,"Spare arm did not brace for the punch")
		require(follow>old_follow+0.15,"Fist did not follow the clearance")
		print("PUNCH hand spacing m=",old_separation," -> ",separation," reach m=",old_follow," -> ",follow)
	print("KEEPER ",c.action," sink m=",drop," boot m=",boot_error," contact m=",error," max 120 Hz step m=",raw_step," -> ",step," limb error m=",length_error)
