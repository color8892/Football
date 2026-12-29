extends "check_contact.gd"

# Compare the exact same matched stride with and without the transfer layer.
# Ground error is measured on the shoe mesh support ellipsoid, not its pivot.
var air:=0
var land:=0
var soles:=0
var seeks:=0
var hits:=0
var shift:=0.
var peak:=0.
var ground_before:=0.
var ground_after:=0.
var drop_before:=0.
var drop_after:=0.
var max_leg:=0.

func clearance(j:int)->float:
	var boot:Transform3D=rig.get_bone_global_pose(12+3*j)
	return absf(boot.origin.y+Moves.FootLock.bottom(boot.basis))

func check_transfer(i:int,f:int):
	var transfer=plan.support
	var s:Vector4=transfer.at(i,f,0.)
	require(not plan.cuts.has(f) and not plan.cuts.has(f+1),"Support crosses restart")
	if plan.live.tracks[i].get(f,{}).get("state","")=="air":
		require(s.y==0. and s.z==0.,"An airborne shoe was planted")
		air+=1
	var m=plan.current(i,f)
	if m!=null and not m.has("flight"):
		return
	var protected:Array=plan.grip(i,f)
	var pelvis:float=plan.frames[f].players[i].points[2][1]
	pose(i,f)
	var modified:=bones()
	var shoes:=[clearance(0),clearance(1)]
	for j in [10,11,13,14]:
		max_leg=maxf(max_leg,modified[j].distance_to(modified[j+1]))
		require(modified[j+1].y>=0.,"Leg below ground")
	plan.support=null
	pose(i,f)
	var baseline:=bones()
	plan.support=transfer
	if s.w>0.99 and not plan.pins[i].has(f):
		land+=1
		drop_before+=absf(baseline[0].y-pelvis)
		drop_after+=absf(modified[0].y-pelvis)
	for j in 2:
		if s[j+1]>0.99 and protected[j+3]==0.:
			ground_before+=clearance(j)
			ground_after+=shoes[j]
			soles+=1
		shift=maxf(shift,modified[11+j*3].distance_to(baseline[11+j*3]))
	if f+1<plan.frames.size():
		pose(i,f+0.5)
		var half:=bones()
		pose(i,0.)
		pose(i,f+0.5)
		require(half==bones(),"Changed pose after reverse seek")
		seeks+=1

func check():
	var args:=OS.get_cmdline_user_args()
	var recorded:=args.has("--recorded")
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	for path in args:
		if path.begins_with("--"):
			continue
		var contacts:=load_case(path,recorded)
		if plan.support==null:
			require(false,"Missing --realistic-physics replay "+path)
			continue
		for i in plan.support.tracks.size():
			for f in plan.support.tracks[i]:
				check_transfer(i,f)
		for c in contacts:
			var t:=Moves.impact_frame(c)
			var j:=Moves.PARTS.find(c.part)
			if t<0. or ceili(t)>=plan.frames.size() or plan.cuts.has(ceili(t)) or j<0:
				continue
			pose(int(c.player),t)
			var gap:=maxf(rig.play_marker(j).distance_to(Moves.vec(c.center)),
				plan.ball_at(floori(t),t-floorf(t)).distance_to(Moves.vec(c.ball)))
			require(gap<0.0001,"Contact mismatch %s %s %.5f m"%[path,c.action,gap])
			hits+=1
			peak=maxf(peak,gap)
	print("A98 recorded=",recorded," air=",air," land=",land," soles=",soles," seeks=",seeks,
		" hits=",hits," peak_m=",peak," leg_m=",max_leg," knee_shift_m=",shift,
		" sole_mm=",ground_before*1000./maxi(1,soles)," -> ",ground_after*1000./maxi(1,soles),
		" hip_mm=",drop_before*1000./maxi(1,land)," -> ",drop_after*1000./maxi(1,land))
	require(air>0 and land>0 and soles>0 and seeks>0 and hits>0,"Need complete jump, landing and contact")
	require(shift>0.001,"Transfer did not affect actual joints")
	require(ground_after<=ground_before+0.001*soles,"Shoe clearance regressed")
	require(drop_after<=drop_before+0.001*land,"Landing pelvis detached from physics")
	quit(int(errors>0))
