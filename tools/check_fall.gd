extends "check_contact.gd"

const Fall=preload("res://active_fall.gd")

var dressed
var fingers:=1.

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	if FileAccess.file_exists("res://player.scn"):
		dressed=load("res://character.gd").new()
		root.add_child(dressed)
		dressed.setup(load("res://player.scn"),true,false,8)
	var recorded:=args.has("--recorded")
	var trials:=0
	for path in args:
		if path=="--recorded":
			continue
		load_case(path,recorded)
		for i in plan.moves.size():
			for m in plan.moves[i]:
				if m.clip=="soccer trip":
					check_trip(i,m.fall)
					trials+=1
	require(trials==2,"Missing down sequence")
	if dressed!=null:
		print("SUPPORT FINGERS min joint height m=",fingers)
		require(fingers>=0. and fingers<0.06,"Supporting fingers above or below turf")
	if errors==0:
		print("FALL OK recorded=",recorded)
	quit(int(errors>0))

func check_trip(i:int,fall:Dictionary):
	# Seek into the middle of the get-up before the first forward pass.
	pose(i,fall.rise+5.25)
	var saved:=bones()
	var source:=[]
	for f in ceili(fall.last-fall.first)+1:
		source.append(Fall.sample_target(rig,plan,i,minf(fall.first+f,fall.last)))
	var no_push:=Fall.simulate(source,fall.first,fall,Vector3.ZERO)
	var response:=0.
	for k in mini(24,no_push.size()):
		response=maxf(response,no_push[k][1].distance_to(fall.path[k][1]))
	require(response>0.005,"Tackle momentum did not affect torso")
	print("MOMENTUM peak response m=",response)
	var sliding:=0.
	var baseline:=0.
	var gap:=0.
	var grounded:=0
	var previous:=PackedVector3Array()
	var step:=0.
	var low:=1.
	var old_low:=1.
	var error:=0.
	var displacement:=0.
	var old_hands:=PackedVector3Array()
	var lead:=false
	for k in range(ceili(fall.first*4.),floori(fall.last*4.)+1):
		var t:=k*0.25
		var ref:=Fall.sample_target(rig,plan,i,t)
		pose(i,t)
		var p:=bones()
		low=minf(low,p[1].y)
		old_low=minf(old_low,ref[1].y)
		if t>=fall.first+3. and t<=fall.last-5.:
			for n in 16:
				gap=maxf(gap,Fall.FLOOR[n]-p[n].y)
			for n in [4,5,7,8,10,11,13,14]:
				var len:=0.29 if n<10 else 0.452
				error=maxf(error,absf(p[n].distance_to(p[n+1])-len))
		if dressed!=null and t>=fall.rest+1. and t<fall.rise+7.:
			dressed.follow(rig)
			for name in ["Left","Right"]:
				for finger in ["Index","Middle","Ring","Pinky"]:
					var id:int=dressed.ids[name+"Hand"+finger+"3"]
					fingers=minf(fingers,dressed.model.get_bone_global_pose(id).origin.y)
		for n in [6,9]:
			if p[n].y<0.07 and p[1].y>0.25 and t<fall.rest-16.:
				lead=true
			if t>=fall.rest+1. and t<fall.rise+7.:
				sliding+=((p[n]-previous[n])*Fall.FLAT).length()
				baseline+=((ref[n]-old_hands[n])*Fall.FLAT).length()
				if p[n].y<0.075:
					grounded+=1
		if not previous.is_empty():
			for n in 16:
				step=maxf(step,p[n].distance_to(previous[n]))
		previous=p
		old_hands=ref
		displacement=maxf(displacement,p[0].distance_to(ref[0]))
		require(rig.play_marker(3).y>=0. and rig.play_marker(4).y>=0.,"Boot below ground")
	require(previous[0].y>0.82,"Failed to get up")
	pose(i,fall.rise+5.25)
	require(bones()==saved,"Fall changed after seeking")
	print("FALL player=",i," chest m=",old_low," -> ",low," hands m=",baseline," -> ",sliding," braced=",grounded," max 120 Hz step m=",step," limb error m=",error," pelvis change m=",displacement," floor violation m=",gap)
	require(lead and grounded>=150 and sliding<baseline,"No hand support or excessive hand slip")
	require(low>0.17 and gap<0.001,"Ground penetration")
	require(step<0.16 and error<0.045 and displacement>0.02,"Discontinuous or inactive fall")
