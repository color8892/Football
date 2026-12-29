extends "check_contact.gd"

var count:=0
var shift:=0.
var clearance:=0.
var reach:=0.
var drift:=0.
var offset:=0.
var unweighted:=0.

func check():
	var args:=OS.get_cmdline_user_args()
	root.add_child(rig)
	rig.setup(FileAccess.open("res://motion.bin",FileAccess.READ).get_var(),true)
	var contacts:=load_case(args[0],args.has("--recorded"))
	for i in plan.recovery.size():
		var track:Dictionary=plan.recovery[i]
		for f in track:
			var s:Dictionary=track[f]
			if f==s.start:
				check_step(i,s,track)
	for c in contacts:
		var t:=Moves.impact_frame(c)
		require(not plan.recovery[int(c.player)].has(int(t)),"Recovery during ball contact")
	require(count>=4 and clearance>0.035,"Missing swing")
	require(shift<0.171 and reach<0.905,"Unreachable step")
	require(drift<0.005,"Planted shoe slid")
	require(unweighted<0.108 and offset/maxi(1,count)>0.06,"Unloaded the wrong foot")
	print("RECOVERY recorded=",plan.recorded!=null," steps=",count," mean correction m=",offset/maxi(1,count)," peak lift m=",clearance," max shift m=",shift," reach m=",reach," support y m=",unweighted," plant drift m=",drift)
	quit(int(errors>0))

func check_step(i:int,s:Dictionary,track:Dictionary):
	count+=1
	if count==1:
		check_interruptions(i,s)
	var j:int=s.leg
	var land:=Vector3.ZERO
	var slip:=0.
	var change:=0.
	var gain:=0.
	for k in range(2*s.start,2*s.end+1):
		var t:=k*0.5
		require(not plan.cuts.has(int(t)) and plan.current(i,t)==null,"Recovery crossed a cut or event clip")
		pose(i,t)
		var active:=bones()
		var boot:Vector3=rig.play_marker(3+j)
		var support:Vector3=rig.play_marker(4-j)
		plan.recovery[i]={}
		pose(i,t)
		var plain:Vector3=rig.play_marker(3+j)
		plan.recovery[i]=track
		require(support.distance_to(rig.play_marker(4-j))<0.00001,"Support leg moved")
		require(boot.y>0.,"Boot underground")
		var leg:=10+3*j
		reach=maxf(reach,active[leg].distance_to(active[leg+2]))
		change=maxf(change,boot.distance_to(plain))
		if t<s.land:
			clearance=maxf(clearance,boot.y-plain.y)
		if t==s.start:
			unweighted=maxf(unweighted,support.y)
		if t==s.start or t==s.end:
			require(boot.distance_to(plain)<0.0001,"Discontinuous step")
		if t==s.land:
			land=boot
			gain=(boot-plain).dot(s.impulse.normalized())
			require(gain>0.025,"Step moved against impact direction")
		if t>=s.land and t<=s.release:
			slip=maxf(slip,boot.distance_to(land))
		pose(i,s.start-1.)
		pose(i,t)
		require(bones()==active,"Seek changed step")
	drift=maxf(drift,slip)
	shift=maxf(shift,change)
	offset+=gain

# Inject interruptions just before weight transfer. The look-ahead must
# reject the pending step instead of terminating it half way through.
func check_interruptions(i:int,s:Dictionary):
	var g:int=s.impact+2
	var p:Dictionary=plan.frames[g].players[i]
	var before:String=p.phase
	for phase in ["rise","descend","land","down","dive_header"]:
		p.phase=phase
		require(Moves.Recovery._choose(plan,i,s.impact,s.impulse).is_empty(),"Recovery during "+phase)
	p.phase=before
	plan.cuts[g]=true
	require(Moves.Recovery._choose(plan,i,s.impact,s.impulse).is_empty(),"Recovery through a cut")
	plan.cuts.erase(g)
	plan.pins[i][g]=1<<3
	require(Moves.Recovery._choose(plan,i,s.impact,s.impulse).is_empty(),"Recovery into a touch")
	plan.pins[i].erase(g)
