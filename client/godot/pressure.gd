extends RefCounted

# Local direction to the opponent (X left, Z forward), scaled by the
# pressure in Y. Both sides of a duel react, but only the carrier reaches
# out early to shield. All lengths are in metres, time in 30 Hz frames.
const RESTING = ["set","halt","restart","down","rise","descend","land","dive_header"]
const RADIUS = 4

static func build(plan)->Array:
	var n:int=plan.count
	var frames:Array=plan.frames
	var tracks:=[]
	for i in 2*n:
		var track:=PackedVector3Array()
		track.resize(frames.size())
		tracks.append(track)

	var hips:=PackedVector2Array()
	hips.resize(n*2)
	for f in frames.size():
		var frame:Dictionary=frames[f]
		# Both samples at a cut are neutral, including for fractional seeks.
		if plan.cuts.has(f) or plan.cuts.has(f+1):
			continue
		var blue:=PackedInt32Array()
		var red:=PackedInt32Array()
		for i in range(1,2*n):
			var p:Dictionary=frame.players[i]
			if i==n or p.phase in RESTING:
				continue
			var hip:Array=p.points[2]
			hips[i]=Vector2(hip[0],hip[2])
			if i<n:
				blue.append(i)
			else:
				red.append(i)
		for i in blue:
			for j in red:
				var gap:=hips[j]-hips[i]
				if gap.length_squared()>=2.5*2.5:
					continue
				var distance:=gap.length()
				if distance<0.001:
					continue
				var toward:=gap/distance
				_mark(tracks,frame,i,f,toward,distance)
				_mark(tracks,frame,j,f,-toward,distance)

	for i in 2*n:
		tracks[i]=_smooth(tracks[i],frames,plan.cuts,i)
	return tracks

static func _mark(tracks:Array,frame:Dictionary,i:int,f:int,toward:Vector2,distance:float):
	var p:Dictionary=frame.players[i]
	var reach:=1.10
	if p.phase=="shield":
		reach=2.50
	elif frame.owner==i:
		reach=1.48
	# A carrier has more time to bring up the forearm than a challenger.
	# At shoulder distance both players should have tucked the arm away.
	var amount:=1.-smoothstep(0.57,reach,distance)
	amount=maxf(amount,1.-smoothstep(0.70,1.10,distance))
	# A player surrounded by defenders braces against the nearest one.
	if amount<=tracks[i][f].y:
		return
	var face:=Vector2(p.face[0],p.face[2])
	tracks[i][f]=Vector3(toward.cross(face),1.,toward.dot(face))*amount

# A centred triangular filter gives time to raise the arm before contact and
# to let it drop afterwards. Never carry the pose through a cut or a jump.
static func _smooth(raw:PackedVector3Array,frames:Array,cuts:Dictionary,i:int)->PackedVector3Array:
	var out:=PackedVector3Array()
	out.resize(raw.size())
	for f in raw.size():
		if raw[f].y<=0.:
			continue
		out[f]+=raw[f]/(RADIUS+1.)
		for step in [-1,1]:
			for k in range(1,RADIUS+1):
				var t:int=f+step*k
				if t<0 or t>=raw.size() or cuts.has(t) or cuts.has(t+1) or frames[t].players[i].phase in RESTING:
					break
				out[t]+=raw[f]*float(RADIUS+1-k)/((RADIUS+1.)*(RADIUS+1.))
	# Killing the motion at a whistle without this taper would leave 60%
	# pressure on the last live frame, then drop instantly to zero.
	for f in out.size():
		if out[f].y<=0.:
			continue
		for k in range(1,RADIUS+2):
			var a:=maxi(0,f-k)
			var b:=mini(out.size()-1,f+k)
			if cuts.has(a) or cuts.has(b+1) or frames[a].players[i].phase in RESTING or frames[b].players[i].phase in RESTING:
				out[f]*=float(k)/(RADIUS+2.)
				break
	return out

static func at(tracks:Array,idx:int,t:float)->Vector3:
	var track:PackedVector3Array=tracks[idx]
	var f:=clampi(int(t),0,track.size()-1)
	return track[f].lerp(track[mini(f+1,track.size()-1)],clampf(t-f,0.,1.))

static func arm(pressure:Vector3,side:int,shoulder:Vector3,wrist:Vector3,bend:Vector3,lateral:Vector3,front:Vector3,up:Vector3)->Array:
	if pressure.y<=0.:
		return [wrist,bend]
	var sign_x:=1.-2.*side
	var outward:=lateral*sign_x
	var near:=smoothstep(-0.35,0.55,pressure.x*sign_x/pressure.y)
	var ahead:=pressure.z/pressure.y
	# Reach sideways for a closing opponent. At shoulder distance fold the
	# near arm back against the ribs and leave the far arm freer to balance.
	var close:=smoothstep(0.44,1.,pressure.y)
	var span:=lerpf(0.12,0.49,near)*(1.-0.92*close)
	var height:=lerpf(0.34,0.14,near)+0.10*close
	var forward:=lerpf(0.17,0.26*ahead,near)
	forward=lerpf(forward,0.21-0.18*ahead,close)
	var target:=shoulder+outward*span+front*forward-up*height
	var pole:=outward*(0.50-0.40*close)-front*0.42-up*0.65
	var influence:=pressure.y*lerpf(0.42,1.,near)
	return [wrist.lerp(target,influence),bend.lerp(pole,influence)]
