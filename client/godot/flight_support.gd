extends RefCounted

# Sparse replay-time weights (trunk, left boot, right boot, touchdown).
# The air drive, not the duration of a matched action, defines flight.
# They are independent of playback order and of the selected gait bank.
const FootLock=preload("res://foot_lock.gd")
const CONTACT:=0.097 # Rust FLOOR + 12 mm, measured at the toe marker
const IN_FRAMES:=6
const OUT_FRAMES:=11
var tracks:Array[Dictionary]=[]

func _init(plan):
	for i in plan.live.tracks.size():
		tracks.append({})
		if i%plan.count==0:
			continue
		var drives:Dictionary=plan.live.tracks[i]
		for f in drives:
			if drives[f].state!="air" or (_air(drives,f-1) and not plan.cuts.has(f)):
				continue
			var end:int=f
			while _air(drives,end) and (end==f or not plan.cuts.has(end)):
				end+=1
			# Reject an isolated jump flag and stop at restarts or missing
			# packets. A dive or fall has its own hand/foot constraints.
			if end-f<2:
				continue
			for g in range(f,end):
				if _available(plan,i,g):
					tracks[i][g]=Vector4(1.,0.,0.,0.)
			for direction in [-1,1]:
				var start:int=f-1 if direction<0 else end
				var span:=IN_FRAMES if direction<0 else OUT_FRAMES
				for k in span:
					var g:int=start+direction*k
					if not _available(plan,i,g) or _air(drives,g):
						break
					var mix:=1.-smoothstep(1.,span,k)
					var left:=_stance(plan,i,g,0)
					var right:=_stance(plan,i,g,1)
					var weight:=Vector4(mix,left*mix,right*mix,mix if direction>0 else 0.)
					var old:Vector4=tracks[i].get(g,Vector4.ZERO)
					if old.x<weight.x:
						tracks[i][g]=weight

static func _air(drives:Dictionary,f:int)->bool:
	return drives.has(f) and drives[f].state=="air"

static func _available(plan,i:int,f:int)->bool:
	if plan.cuts.has(f) or plan.cuts.has(f+1) or not plan.full.tracks[i].has(f):
		return false
	var state:String=plan.live.tracks[i].get(f,{}).get("state","")
	return state not in ["fall","brace","rise"] and plan.frames[f].players[i].phase not in ["dive_header","down","set","halt","restart"]

# Only constrain a measured support interval, not the low point of a
# swinging foot. Touchdown can be the first frame of such an interval.
static func _stance(plan,i:int,f:int,side:int)->float:
	var p:Vector3=plan.vec(plan.frames[f].players[i].points[3+side])
	if p.y>CONTACT:
		return 0.
	var drift:=INF
	for other in [f-1,f+1]:
		if not _available(plan,i,other) or _air(plan.live.tracks[i],other):
			continue
		var q:Vector3=plan.vec(plan.frames[other].players[i].points[3+side])
		if q.y<=CONTACT:
			drift=minf(drift,p.distance_to(q))
	return 1.-smoothstep(0.004,0.025,drift)

func at(i:int,f:int,u:float)->Vector4:
	var track:=tracks[i]
	var a:Vector4=track.get(f,Vector4.ZERO)
	return a.lerp(track.get(f+1,Vector4.ZERO),u)

# Reorient the sole about the measured toe before the analytic knee solve.
# Retain some heel lift on push-off. Keep the physical slide in XZ, and
# put the actual boot ellipsoid on the grass, not its ankle or marker.
static func plant(weight:Vector4,targets:Array[Vector3],ankles:Array[Vector3],feet:Array[Basis],pinned:Array,toe_y:float):
	var local:=Vector3(0.,toe_y,0.11)
	for j in 2:
		var load:float=weight[j+1]*(1.-pinned[3+j])
		if load<=0.:
			continue
		var forward:=(feet[j].z*Vector3(1.,0.,1.)).normalized()
		if forward.is_zero_approx():
			continue
		var flat:=Basis(Vector3.UP.cross(forward),Vector3.UP,forward)
		var boot:=feet[j].slerp(flat,load*lerpf(0.52,0.95,weight.w))
		var toe:=ankles[j]+feet[j]*local
		var desired:=targets[j+3]-boot*local
		desired.y=-FootLock.bottom(boot)
		ankles[j]=(toe-boot*local).lerp(desired,load)
		feet[j]=boot
