extends "check_contact.gd"

const Chain=preload("res://kinetic_chain.gd")

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var recorded:=args.has("--recorded")
	var hits:=load_case(args[0],recorded)
	if args.has("--bricks"):
		var selected:=0
		for clip in plan.recorded.names:
			selected+=int(clip.begins_with("MotionBricks "))
		require(selected==6,"Not all six finite transitions were selected")
		print("BRICKS selected=",selected)
	check_response()
	check_profiles()
	check_kicks(hits)
	if errors==0:
		print("CHAIN OK recorded=",recorded)
	quit(int(errors>0))

# Check causality against the *previous* segment. Cuts must not carry
# residual shoulder or arm velocity from the previous play.
func check_response():
	var running:=0
	var braking:=0
	var cuts:=0
	var hip:=0.
	var shoulder:=0.
	for i in plan.motion.size():
		var track:Chain=plan.chains[i]
		if i%plan.count==0:
			require(track.samples.is_empty(),"Keeper inherited the running chain")
			continue
		var last:=Vector4.ZERO
		for f in track.samples.size():
			var sample:=track.samples[f]
			if f==0 or plan.cuts.has(f):
				require(sample==Vector4.ZERO,"Carried motion across a restart")
				last=sample
				cuts+=1
				continue
			require(sample.is_finite() and absf(sample.x)<0.121 and absf(sample.y)<0.12,"Excess twist")
			require((sample.y-last.y)*(-last.x-last.y)>=-0.000001,"Shoulder did not follow hip")
			require((sample.z-last.z)*(-0.59*last.y-last.z)>=-0.000001,"Arm did not follow shoulder")
			hip=maxf(hip,absf(sample.x))
			shoulder=maxf(shoulder,absf(sample.y))
			running+=int(absf(sample.z)>0.015)
			braking+=int(sample.w>0.40)
			last=sample
	require(hip>0.06 and shoulder>0.045 and running>400 and braking>100 and cuts>20,"Missing gait response")
	print("CHAIN peak hip_deg=",rad_to_deg(hip)," shoulder_deg=",rad_to_deg(shoulder)," swing_samples=",running," braking=",braking," resets=",cuts)

func check_profiles():
	# Same player, same trajectory, same clip and bone lengths. Change
	# only the stature and mass supplied to the chain.
	var peak:=0.
	var wrists:=0.
	var boots:=0.
	var n:=0
	for i in plan.motion.size():
		if i%plan.count==0:
			continue
		var saved=plan.chains[i]
		var long:=Chain.new()
		var short_runner:=Chain.new()
		long.prepare(plan,i,1.90,70.)
		short_runner.prepare(plan,i,1.70,84.)
		for f in range(1,plan.frames.size()-1,6):
			if plan.current(i,f)!=null or plan.gaits[i][f][1]<4.5 or plan.cuts.has(f+1):
				continue
			n+=1
			var t:=f+0.5
			plan.chains[i]=long
			pose(i,t)
			var a:=bones()
			var toes:=[rig.play_marker(3),rig.play_marker(4)]
			plan.chains[i]=short_runner
			pose(i,t)
			var b:=bones()
			peak=maxf(peak,(a[10]-a[13]).angle_to(b[10]-b[13]))
			wrists=maxf(wrists,a[6].distance_to(b[6]))
			for j in 2:
				boots=maxf(boots,toes[j].distance_to(rig.play_marker(3+j)))
			for j in [4,5,7,8]:
				require(absf(b[j].distance_to(b[j+1])-plan.motion[i].arm_length)<0.0001,"Arm length changed")
			plan.chains[i]=long
			pose(i,0.)
			pose(i,t)
			require(a==bones(),"Chain depends on seek order")
		plan.chains[i]=saved
	require(n>100 and peak>0.018 and wrists>0.02 and wrists<0.13 and boots<0.012,"Profile missing or broke support")
	print("PROFILES pairs=",n," peak hip_deg=",rad_to_deg(peak)," wrist_m=",wrists," boot_m=",boots)

func check_kicks(hits:Array):
	var n:=0
	var worst:=0.
	for hit in hits:
		if not hit.part.ends_with("boot"):
			continue
		var t:=Moves.impact_frame(hit)
		var i:=int(hit.player)
		if t<0. or ceili(t)>=plan.frames.size() or plan.cuts.has(ceili(t)):
			continue
		var m=plan.current(i,t)
		if m!=null and m.has("kick") and absf(t-m.kick.at)<0.01:
			var a:Vector4=plan.chains[i].at(t-4.,m,1.)
			var b:Vector4=plan.chains[i].at(t+1.,m,1.)
			var c:Vector4=plan.chains[i].at(t+4.,m,1.)
			require(a.x*b.x<0. and b.x*c.z>0. and b.x*c.y<0.,"No strike follow-through")
			n+=1
		pose(i,t)
		var marker:Vector3=rig.play_marker(Moves.PARTS.find(hit.part))
		worst=maxf(worst,marker.distance_to(Moves.vec(hit.center)))
	require(n>0 and worst<0.0001,"Boot contact missed by %.6f m"%worst)
	print("STRIKE grounded=",n," contact_error_m=",worst)
