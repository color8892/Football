extends "check_contact.gd"

const Duel=preload("res://duel_pose.gd")

func sample(i:int,t:float)->PackedVector3Array:
	pose(i,t)
	return bones()

# A shoulder-to-wrist chain is represented by two capsules. Test it against
# the opposing torso and both arms on the final skeleton, not against a mesh.
func clearance(a:PackedVector3Array,b:PackedVector3Array)->Vector3i:
	var result:=Vector3i.ZERO
	for arm in [4,7]:
		var depth:=0.
		for j in [arm,arm+1]:
			var p:=Geometry3D.get_closest_points_between_segments(a[j],a[j+1],b[0],b[1])
			depth=maxf(depth,0.235-p[0].distance_to(p[1]))
			for k in [4,5,7,8]:
				p=Geometry3D.get_closest_points_between_segments(a[j],a[j+1],b[k],b[k+1])
				depth=maxf(depth,0.11-p[0].distance_to(p[1]))
		result+=Vector3i(int(depth>0.),int(depth>0.035),roundi(depth*1000.))
	return result

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	load_case(args[0],args.has("--recorded"))
	var old:=Vector3i.ZERO
	var now:=Vector3i.ZERO
	var samples:=0
	var sustained:=0
	var response:=0.
	for i in plan.duels.size():
		var track:Dictionary=plan.duels[i]
		for f in track:
			var hit:Dictionary=track[f]
			var j:int=hit.other
			require(i%plan.count!=0 and j%plan.count!=0 and (i<plan.count)!=(j<plan.count),"Keeper or teammate in ground duel")
			require(not plan.cuts.has(f) and not plan.cuts.has(f+1),"Duel spans restart")
			var other:Dictionary=plan.duels[j][f]
			require(other.other==i and other.inside!=hit.inside and other.strength==hit.strength,"Unpaired response")
			if j<i or hit.strength<0.15:
				continue
			if track.has(f-6) and track[f-6].other==j:
				sustained+=1
			var a:=sample(i,f)
			var b:=sample(j,f)
			var saved:Dictionary=plan.duels[j]
			plan.duels[i]={}
			plan.duels[j]={}
			var pa:=sample(i,f)
			var pb:=sample(j,f)
			plan.duels[i]=track
			plan.duels[j]=saved
			old+=clearance(pa,pb)+clearance(pb,pa)
			now+=clearance(a,b)+clearance(b,a)
			for k in [0,1,3,12,15]:
				require(a[k].distance_to(pa[k])<0.0001 and b[k].distance_to(pb[k])<0.0001,"Duel moved a physics marker")
			for arm in [4,7]:
				response=maxf(response,a[arm+2].distance_to(pa[arm+2]))
				for pose_at in [a,b]:
					var upper:float=pose_at[arm].distance_to(pose_at[arm+1])
					var lower:float=pose_at[arm+1].distance_to(pose_at[arm+2])
					require(upper<0.32 and lower<0.32 and pose_at[arm].distance_to(pose_at[arm+2])<upper+lower-0.004,"Overextended arm")
			var half:=Duel.at(plan.duels,i,f+0.5)
			if not half.is_empty() and half.strength>0.:
				var mate:=Duel.at(plan.duels,half.other,f+0.5)
				require(mate.other==i and is_equal_approx(mate.strength,half.strength),"Unpaired interpolation")
			sample(j,f+0.5)
			require(a==sample(i,f),"Duel depends on evaluation order")
			samples+=1
	require(sustained>=20 and response>0.06,"No sustained ground duel")
	require(now.y<old.y and now.z<old.z,"Duel did not reduce deep arm intersections")
	print("DUEL paired frames=",samples," sustained=",sustained," peak wrist m=",response," (overlaps, >35mm, summed depth mm) ",old," -> ",now)
	quit(int(errors>0))
