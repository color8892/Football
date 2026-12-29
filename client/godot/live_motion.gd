extends RefCounted

# Causal motion matching for the 30 Hz host. Unlike the replay matcher we
# cannot inspect future frames. The current velocity, opposing foot lead
# and support heights come from the body that actually moved.
const NAMES:=["walk","jog forward","run","jog forward diagonal (2)",
	"jog strafe left","jog backward diagonal (2)","jog backward",
	"jog backward diagonal","jog strafe right","jog forward diagonal"]
const FLAT:=Vector3(1.,0.,1.)
const INACTIVE:=["rise","descend","land","down","dive_header","halt","set","restart","keeper"]

class Clip:
	var name:String
	var speed:float
	var direction:Vector3
	var fps:float
	var poses:Array
	var feet:=PackedVector3Array()
	var swing:=PackedVector3Array()

# One read and one feature extraction per process, never per player.
static var _loaded:=false
static var _clips:Array[Clip]=[]

static func prepare():
	if _loaded:
		return
	_loaded=true
	if OS.get_cmdline_user_args().has("--no-live-motion") or not FileAccess.file_exists("res://motion.bin"):
		return
	var file:=FileAccess.open("res://motion.bin",FileAccess.READ)
	if file==null or file.get_length()<8:
		return
	var db=file.get_var(false)
	if not db is Dictionary:
		return
	for key in NAMES:
		var source=db.get(key)
		if not source is Dictionary or not source.get("samples") is Array or not source.get("track") is PackedVector3Array:
			continue
		var n:int=source.samples.size()-1
		var duration:=float(source.get("duration",0.))
		if n<4 or source.track.size()!=n+1 or duration<=0. or not is_finite(duration):
			continue
		var c:=Clip.new()
		c.name=key
		c.poses=source.samples
		c.fps=n/duration
		var velocity:Vector3=(source.track[n]-source.track[0])*FLAT/duration
		c.speed=velocity.length()
		c.direction=velocity.normalized()
		if c.speed<0.1 or not velocity.is_finite():
			continue
		# The last sample closes the stride. Exclude it from circular search.
		for k in n:
			var pose=c.poses[k]
			if not pose is PackedVector3Array or pose.size()!=19:
				break
			var valid:=true
			for v in pose:
				if not v.is_finite():
					valid=false
					break
			if not valid:
				break
			c.feet.append(_features(pose[14],pose[18],c.direction,0.))
			c.swing.append(pose[7]-pose[10])
		if c.feet.size()==n:
			_clips.append(c)

static func _features(left:Vector3,right:Vector3,direction:Vector3,floor_y:float)->Vector3:
	# Signed separation along travel resolves opposite phases. Low toes
	# discriminate the two support intervals even during a lateral cut.
	return Vector3(clampf((left-right).dot(direction),-0.6,0.6),
		0.45*smoothstep(floor_y+0.012,floor_y+0.11,left.y),
		0.45*smoothstep(floor_y+0.012,floor_y+0.11,right.y))

static func available()->bool:
	prepare()
	return not _clips.is_empty()

var clip:Clip
var cursor:=0.
var weight:=0.
var pose:=PackedVector3Array()
var _last_tick:=-1
var _root:=Vector3.ZERO
var _velocity:=Vector3.ZERO
var _search_in:=0

func _reset():
	clip=null
	weight=0.
	cursor=0.
	_velocity=Vector3.ZERO
	_search_in=0
	pose.clear()

# Search every three samples. Retain the current stride where the predicted
# next pose still fits. A clip switch pays for the wrist discontinuity as
# well as the root trajectory and support errors.
func _choose(speed:float,dir:Vector3,feet:Vector3):
	var cost:=INF
	var pick:Clip
	var frame:=0
	var swing:=Vector3.ZERO if pose.is_empty() else pose[7]-pose[10]
	for c in _clips:
		var base:=1.45*(1.-c.direction.dot(dir))+0.24*(minf(speed,4.4)-c.speed)**2
		if base>=cost:
			continue
		var n:=c.feet.size()
		for k in range(0,n,2):
			var error:=base+c.feet[k].distance_squared_to(feet)
			if error>=cost:
				continue
			if clip!=null:
				error+=0.24*swing.distance_squared_to(c.swing[k])
				if clip==c:
					var gap:=absf(k-cursor)
					error+=minf(0.30,0.005*minf(gap,n-gap)**2)
				else:
					error+=0.18
			if error<cost:
				cost=error
				pick=c
				frame=k
	if pick!=clip or absf(wrapf(cursor-frame,-0.5*pick.feet.size(),0.5*pick.feet.size()))>2.:
		clip=pick
		cursor=frame

func update(p:Dictionary,root:Vector3,face:Vector3,balance:float,state:String,tick:int):
	var now:=tick if tick>=0 else _last_tick+4
	var elapsed:=now-_last_tick
	var step:=(root-_root)*FLAT
	var first:=_last_tick<0
	_root=root
	_last_tick=now
	if _clips.is_empty() or first or elapsed<0 or elapsed>8 or step.length_squared()>0.75 \
			or state in ["air","step","fall","rise","brace"] or p.phase in INACTIVE \
			or balance<0.72 or root.y<0.78 or root.y>0.99:
		_reset()
		return
	if elapsed==0:
		return
	var dt:=elapsed/120.
	_velocity=_velocity.lerp(step/dt,1.-exp(-18.*dt))
	var speed:=_velocity.length()
	if speed<0.28:
		_reset()
		return
	var dir:=_velocity/speed
	if clip!=null:
		cursor=fposmod(cursor+dt*clip.fps*clampf(speed/clip.speed,0.75,1.33),clip.feet.size())
	if _search_in<=0:
		var local:=Vector3(dir.dot(Vector3.UP.cross(face)),0.,dir.dot(face))
		var l:Array=p.points[3]
		var r:Array=p.points[4]
		_choose(speed,local,_features(Vector3(l[0],l[1],l[2]),Vector3(r[0],r[1],r[2]),dir,0.085))
		_search_in=3
	_search_in-=1
	var k:=floori(cursor)
	var a:PackedVector3Array=clip.poses[k]
	var b:PackedVector3Array=clip.poses[(k+1)%clip.feet.size()]
	if pose.is_empty():
		pose=a.duplicate()
	# Ease re-entries without changing the authoritative world trajectory.
	var mix:=1.-exp(-25.*dt)
	for j in [5,6,7,8,9,10,11,12,13,15,16,17]:
		pose[j]=pose[j].lerp(a[j].lerp(b[j],cursor-k),mix)
	var amount:=0.72*smoothstep(0.28,1.7,speed)*smoothstep(0.72,0.93,balance)
	weight=move_toward(weight,amount,5.4*dt)
