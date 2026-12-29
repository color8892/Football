extends SceneTree

# Exercise exactly the two paths used at match time, including an opt-out
# run with no recorded motion data. No .pose or local player model needed.
const Actor=preload("res://live_actor.gd")
const Motion=preload("res://live_motion.gd")
var failures:=0
var largest_pin:=0.
var largest_delta:=0.
var arm_change:=0.
var knee_change:=0.
var matches:=0
var protected:=0
var switches:=0
var samples:=0
var clips:={}
var actors:Array[Actor]=[]
var plain:Actor

func require(ok:bool,reason:String):
	if not ok:
		failures+=1
		if failures<=4:
			push_error(reason)

func _initialize():
	call_deferred("check")

func actor(keeper:bool)->Actor:
	var node:=Actor.new()
	root.add_child(node)
	node.dress(null,true,keeper,1)
	node.shadow=MeshInstance3D.new()
	node.add_child(node.shadow)
	return node

func joints(rig:Actor)->PackedVector3Array:
	var points:=PackedVector3Array()
	for k in 16:
		var xf:=rig.get_bone_global_pose(k)
		require(xf.is_finite() and absf(xf.basis.determinant()-1.)<0.002,"Invalid joint transform")
		points.append(xf.origin)
	return points

func examine(i:int,p:Dictionary,packet:Array,balance:float,drive:String,tick:int):
	var live:=actors[i]
	var m:=live.motion
	var prev=null if m==null else m.clip
	live.stream(p,packet,balance,drive,tick)
	plain.stream(p,packet,balance,drive,tick)
	var after:=joints(live)
	var before:=joints(plain)
	var enabled:=m!=null and m.weight>0.
	samples+=1
	if drive in ["step","air","fall","brace","rise"] or balance<0.72 or p.phase in Motion.INACTIVE:
		require(not enabled,"Physical state overwritten")
		protected+=1
	if not enabled:
		require(after==before,"Inactive matching moved the body")
	else:
		matches+=1
		clips[m.clip.name]=clips.get(m.clip.name,0)+1
		switches+=int(prev!=null and prev!=m.clip)
		for k in [6,9]:
			arm_change=maxf(arm_change,after[k].distance_to(before[k]))
		for k in [11,14]:
			knee_change=maxf(knee_change,after[k].distance_to(before[k]))
	for k in 5:
		var marker:=live.play_marker(k)
		largest_pin=maxf(largest_pin,marker.distance_to(live.vec(p.points[k])))
		largest_delta=maxf(largest_delta,marker.distance_to(plain.play_marker(k)))

# Holding travel fixed must allow opposite foot phases of the same
# recording. The best exact match for each travel and stance query is the
# source itself. Test shared data without depending on hardcoded frame IDs.
func phase_search():
	for c in Motion._clips:
		var left:=0
		var right:=0
		for f in range(0,c.feet.size(),2):
			if c.feet[f].x>c.feet[left].x:
				left=f
			if c.feet[f].x<c.feet[right].x:
				right=f
		require(c.feet[left].x-c.feet[right].x>0.12,"Missing alternating feet in "+c.name)
		for f in [left,right]:
			var m:=Motion.new()
			m._choose(c.speed,c.direction,c.feet[f])
			require(m.clip==c and c.feet[int(m.cursor)].is_equal_approx(c.feet[f]),"Motion query missed "+c.name)
			# A tiny feature disturbance should keep the current sample
			# instead of jumping into a fresh recording.
			m.pose=c.poses[f].duplicate()
			var chosen:=m.cursor
			m._choose(c.speed,c.direction,c.feet[f]+Vector3.ONE*0.001)
			require(m.clip==c and m.cursor==chosen,"Unstable selection in "+c.name)

# Use a real pose as a controlled input to test discontinuities which may
# never occur in a particular user match.
func transitions(p:Dictionary):
	var m:=Motion.new()
	var face:=Vector3.BACK
	var hip:=Vector3.UP*0.93
	var running:=p.duplicate()
	running.phase="run"
	for cycle in 5:
		var first:=cycle*80
		for f in 12:
			m.update(running,hip+face*f*0.11,face,1.,"",first+f*4)
		require(m.weight>0. and m.clip!=null,"No running gait before cut")
		match cycle:
			0: m.update(running,hip+face*1.32,face,1.,"air",first+48)
			1: m.update(running,hip+face*1.32,face,0.35,"balance",first+48)
			2: m.update(running,hip+face*1.32,face,1.,"",first-4)
			3: m.update(running,hip+face*16.,face,1.,"",first+48)
			4: m.update(running,hip+face*1.32,face,1.,"fall",first+48)
		require(m.weight==0. and m.clip==null and m.pose.is_empty(),"Stale running pose at reset")

func check():
	var args:=OS.get_cmdline_user_args()
	var paths:=Array(args).filter(func(a):return not a.begins_with("--"))
	if paths.is_empty():
		push_error("Expected an absolute path to a match replay")
		quit(1)
		return
	var data:Dictionary=JSON.parse_string(FileAccess.get_file_as_string(paths[0]))
	var n:=int(data.pitch.n)
	var bank:=Motion.available()
	if args.has("--no-live-motion"):
		require(not bank,"Motion opt-out ignored")
	if bank:
		phase_search()
		transitions(data.frames[0].players[1])
	plain=actor(false)
	plain.motion=null
	for i in 2*n:
		actors.append(actor(i%n==0))
		require((actors[i].motion!=null)==(bank and i%n!=0),"Unexpected keeper or missing outfield matcher")
	for f in data.frames:
		var skeletons:={}
		var drives:={}
		for s in f.get("skeletons",[]):
			skeletons[int(s.player)]=s.points
		for s in f.get("drives",[]):
			drives[int(s.player)]=s.state
		for i in 2*n:
			examine(i,f.players[i],skeletons.get(i,[]),f.balance[i],drives.get(i,""),int(f.tick))
	require(largest_pin<0.0001,"Live contact differs from physics")
	# Rotating a two-link leg changes roundoff in the ankle parent inverse.
	require(largest_delta<0.00002,"Matching displaced an anchored marker")
	require(samples>0 and protected>0,"Incomplete replay")
	if bank:
		require(matches>10 and clips.size()>=2,"Insufficient clip use")
		require(arm_change>0.02 and knee_change>0.001,"Matching had no visible effect on joints")
	else:
		require(matches==0 and clips.is_empty(),"Motion used without a bank")
	print("A109 bank=",bank," poses=",samples," active=",matches," protected=",protected,
		" switches=",switches," arm_m=",arm_change," knee_m=",knee_change,
		" marker_error_m=",largest_pin," matched_delta_m=",largest_delta," clips=",clips)
	quit(int(failures!=0))
