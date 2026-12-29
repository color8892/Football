extends RefCounted

# Relative to the physical chest markers, not to somebody else's animated
# pose. This keeps the result independent of player update order and seeking.
const FLAT:=Vector3(1,0,1)

static func point(p:Dictionary,index:int)->Vector3:
	var x:Array=p.points[index]
	return Vector3(x[0],x[1],x[2])

static func prepare(plan,i:int,flight:Dictionary):
	var nearby:={}
	var strongest:=0.
	var peak:int=flight.peak
	var push:=Vector3.ZERO
	for f in range(flight.start,flight.end+1):
		var crowd:Array=plan.frames[f].players
		var chest:=point(crowd[i],1)
		for j in crowd.size():
			if i==j:
				continue
			var gap:=(chest-point(crowd[j],1))*FLAT
			var distance:=gap.length()
			if distance>1.45:
				continue
			nearby[j]=true
			# Read the approach over four frames. A shoulder arriving at
			# speed knocks the jumper further off balance than a standing one.
			var prev:Array=plan.frames[maxi(flight.start,f-4)].players
			var before:=(point(prev[i],1)-point(prev[j],1))*FLAT
			var closing:=clampf((before.length()-distance)*7.5,0.,3.)
			var amount:=(1.-smoothstep(0.46,0.80,distance))*(0.42+0.58*closing/3.)
			amount*=1.-smoothstep(0.26,0.58,absf(chest.y-point(crowd[j],1).y))
			if amount>strongest:
				peak=f
				push=gap.normalized()*amount
				strongest=amount
	flight.nearby=nearby.keys()
	flight.shock=peak
	flight.push=push

static func recoil(f:Dictionary,t:float)->Vector3:
	var hit:float=f.shock
	var rise:=smoothstep(hit-2.,hit+3.,t)
	var recover:=1.-smoothstep(hit+3.,f.end+9.,t)
	return f.push*rise*recover

# A jumper protects the near arm and opens the opposite one for balance.
# Clip the reach before solving the elbow. The shoulder may already be
# touching the opponent so do not require an impossible arm position.
static func protect(plan,i:int,flight:Dictionary,t:float,weight:float,shoulder:Vector3,
		wrist:Vector3,pole:Vector3,outward:Vector3,front:Vector3)->Array:
	var f:=int(t)
	var u:=t-f
	var a:Array=plan.frames[f].players
	var b:Array=plan.frames[mini(f+1,plan.frames.size()-1)].players
	var chest:=point(a[i],1).lerp(point(b[i],1),u)
	var fade:=smoothstep(flight.start-5.,flight.start,t)*(1.-smoothstep(flight.end,flight.end+6.,t))*weight
	for j in flight.nearby:
		var other:=point(a[j],1).lerp(point(b[j],1),u)
		var gap:=(other-chest)*FLAT
		var dir:=gap.normalized()
		var space:=(other-shoulder).dot(dir)
		var amount:=fade*(1.-smoothstep(0.32,0.86,space))
		amount*=1.-smoothstep(0.33,0.74,absf(other.y-chest.y))
		if amount<=0.:
			continue
		var near:=smoothstep(-0.6,0.4,outward.dot(dir))
		var brace:=shoulder+outward*0.09+front*0.19-Vector3.UP*0.29
		var target:=wrist.lerp(brace,near*0.78)
		# Leave room for the opposing chest and the forearm radius.
		var excess:=(target-shoulder).dot(dir)-maxf(-0.03,space-0.275)
		target-=dir*maxf(excess,0.)
		wrist=wrist.lerp(target,amount)
		pole=pole.lerp(outward*0.28-dir*0.70-front*0.34-Vector3.UP*0.70,amount)
	if flight.pairs.is_empty():
		return [wrist,pole]
	var length:float=plan.motion[i].arm_length
	var rest:=shoulder
	# As the guarded arm reopens, keep its elbow low and behind the wrist.
	# Otherwise the clip and the tucked pole can cancel on descent.
	pole-=(front*0.12+Vector3.UP*0.28)*fade
	for interval in flight.pairs:
		var j:int=interval.z
		var contact:=smoothstep(interval.x-4.,interval.x+1.,t)*(1.-smoothstep(interval.y-1.,interval.y+4.,t))*fade
		if contact<=0.:
			continue
		var other:=point(a[j],1).lerp(point(b[j],1),u)
		var gap:=(other-chest)*FLAT
		var distance:=gap.length()
		var n:=gap.normalized()
		# Both forearms can still reach across a metre as players separate.
		contact*=1.-smoothstep(0.90,1.30,distance)
		contact*=1.-smoothstep(0.25,0.55,absf(chest.y-other.y))
		if contact<=0. or distance<0.05:
			continue
		# Share the available space between the two players. Shoulder
		# compression takes the first few centimetres, then the forearm
		# and elbow slide along the plane between the opposing chests.
		var room:=((chest+other)*0.5-shoulder).dot(n)-0.065
		var shift:=-n*clampf(0.06-room,0.,0.04)*contact
		shift=rest+(shoulder+shift-rest).limit_length(0.04)-shoulder
		shoulder+=shift
		wrist+=shift
		room-=shift.dot(n)
		wrist-=n*maxf(0.,(wrist-shoulder).dot(n)-room)*contact
		var arm:=(wrist-shoulder).limit_length(2.*length-0.005)
		var axis:=arm.normalized()
		# The elbow lies on a circle around the shoulder-wrist axis.
		# Bias its pole away from the shared plane. A hard angle clamp
		# can flip the elbow as two players cross paths.
		var side:=n.slide(axis)
		if side.length_squared()<0.001:
			continue
		var height:=sqrt(maxf(0.0001,length*length-0.25*arm.length_squared()))
		var reach:=(room-arm.dot(n)*0.5)/height
		var bend:=pole.slide(axis).normalized()
		var excess:=bend.dot(n)-reach
		if excess>0.:
			var safe:=bend-side*(excess/side.length_squared())
			if safe.length_squared()>0.001:
				pole=pole.lerp(safe,contact)
	return [wrist,pole,shoulder]

# Match actual jump intervals after all clips are assigned. A crowded
# cross can also put teammates in the way of each other.
static func pair_flights(plan):
	var jumps:=[]
	for i in plan.moves.size():
		for m in plan.moves[i]:
			if m.has("flight"):
				m.flight.pairs=[]
				jumps.append({"player":i,"flight":m.flight})
	jumps.sort_custom(func(a,b): return a.flight.start<b.flight.start)
	var active:=[]
	for jump in jumps:
		var f:Dictionary=jump.flight
		for k in range(active.size()-1,-1,-1):
			var other:Dictionary=active[k]
			var g:Dictionary=other.flight
			if g.end<=f.start:
				active.remove_at(k)
				continue
			if other.player not in f.nearby or jump.player not in g.nearby:
				continue
			# x and y delimit the common window, z identifies the partner.
			var end:=mini(f.end,g.end)
			f.pairs.append(Vector3i(f.start,end,other.player))
			g.pairs.append(Vector3i(f.start,end,jump.player))
		active.append(jump)
