extends RefCounted

# One mutual partner, one contact plane. Both actors can be posed in any
# order because the targets use only the physical markers in the replay.
const Pressure=preload("res://pressure.gd")
const FLAT:=Vector3(1,0,1)
const RANGE:=1.15

static func build(plan)->Array:
	var n:int=plan.count
	var tracks:=[]
	for i in 2*n:
		tracks.append({})
	var chest:=PackedVector3Array()
	var nearest:=PackedInt32Array()
	var cost:=PackedFloat32Array()
	chest.resize(n*2)
	nearest.resize(n*2)
	cost.resize(n*2)
	for f in plan.frames.size():
		if plan.cuts.has(f) or plan.cuts.has(f+1):
			continue
		var players:Array=plan.frames[f].players
		var blue:=PackedInt32Array()
		var red:=PackedInt32Array()
		for i in range(1,2*n):
			if i==n or plan.pressure[i][f].y<0.005 or players[i].phase in Pressure.RESTING:
				continue
			chest[i]=plan.vec(players[i].points[1])
			if i<n:
				blue.append(i)
			else:
				red.append(i)
		nearest.fill(-1)
		cost.fill(RANGE)
		for i in blue:
			for j in red:
				var distance:=chest[i].distance_to(chest[j])
				if distance>=RANGE or distance<0.10:
					continue
				# Avoid flipping partners in a cluster after a small shuffle.
				if tracks[i].has(f-1) and tracks[i][f-1].other==j:
					distance-=0.09
				if distance<cost[i]:
					nearest[i]=j
					cost[i]=distance
				if distance<cost[j]:
					nearest[j]=i
					cost[j]=distance
		for i in blue:
			var j:=nearest[i]
			if j<0 or nearest[j]!=i:
				continue
			var gap:=chest[j]-chest[i]
			var normal:=(gap*FLAT).normalized()
			var velocity:=Vector3.ZERO
			if f>0:
				var before:Array=plan.frames[f-1].players
				velocity=(gap-plan.vec(before[j].points[1])+plan.vec(before[i].points[1]))*30.
			var closing:=clampf(-velocity.dot(normal)/4.,0.,1.)
			var slip:=clampf(velocity.dot(Vector3.UP.cross(normal))/4.,-1.,1.)
			var strength:=(1.-smoothstep(0.57,RANGE,gap.length()))*(0.82+0.18*closing)
			# The player with inside position keeps the upper line. Keep
			# that assignment until separation, including at a turnover.
			var inside:bool=plan.frames[f].owner==i or (plan.frames[f].owner!=j and chest[i].y>=chest[j].y)
			if tracks[i].has(f-1) and tracks[i][f-1].other==j:
				var last:Dictionary=tracks[i][f-1]
				inside=last.inside
				slip=lerpf(last.slip,slip,0.35)
				strength=lerpf(last.strength,strength,0.55)
			_mark(tracks[i],f,j,chest[i],gap,plan.vec(players[i].face),inside,slip,strength)
			_mark(tracks[j],f,i,chest[j],-gap,plan.vec(players[j].face),not inside,slip,strength)
	# Fade a bout at both ends, including transitions to airborne animation.
	for track in tracks:
		for f in track:
			var p:Dictionary=track[f]
			var span:=1
			while span<4 and track.has(f-span) and track.has(f+span) and track[f-span].other==p.other and track[f+span].other==p.other:
				span+=1
			p.strength*=smoothstep(0.,4.,span)
			p.twist*=p.strength
	return tracks

static func _mark(track:Dictionary,f:int,other:int,chest:Vector3,gap:Vector3,face:Vector3,inside:bool,slip:float,strength:float):
	var n:=(gap*FLAT).normalized()
	var side:=Vector3.UP.cross(face).dot(n)
	var twist:=side*(-0.13 if inside else 0.16)+0.06*slip
	track[f]={"other":other,"strength":strength,"twist":twist,"gap":gap,"chest":chest,"inside":inside,"slip":slip}

static func at(tracks:Array,i:int,t:float)->Dictionary:
	var f:=floori(t)
	var u:=t-f
	var track:Dictionary=tracks[i]
	var a:Dictionary=track.get(f,{})
	if u<=0.:
		return a
	var b:Dictionary=track.get(f+1,{})
	if not a.is_empty() and not b.is_empty() and a.other==b.other:
		return {"other":a.other,"strength":lerpf(a.strength,b.strength,u),"twist":lerpf(a.twist,b.twist,u),
			"gap":a.gap.lerp(b.gap,u),"chest":a.chest.lerp(b.chest,u),"inside":a.inside,"slip":lerpf(a.slip,b.slip,u)}
	if a.is_empty() and b.is_empty():
		return {}
	# Never blend through a third player on a partner change.
	# The old pair lets go in the first half-frame, the next closes in
	# the second. Both players use the same clock even in a 3-way switch.
	var out:Dictionary=(b if u>=0.5 else a).duplicate()
	if out.is_empty() or u==0.5:
		return {}
	var fade:=absf(2.*u-1.)
	out.strength*=fade
	out.twist*=fade
	return out

static func arm(pair:Dictionary,side:int,shoulder:Vector3,wrist:Vector3,pole:Vector3,
		lateral:Vector3,front:Vector3,up:Vector3,weight:float,arm_length:float=0.29)->Array:
	if pair.is_empty() or weight<=0.:
		return [wrist,pole]
	var n:Vector3=(pair.gap*FLAT).normalized()
	var outward:=lateral*(1.-2.*side)
	var facing:=outward.dot(n)
	var influence:float=pair.strength*weight*smoothstep(-0.40,0.55,facing)
	if influence<=0.:
		return [wrist,pole]
	var tangent:=Vector3.UP.cross(n)
	var line:Vector3=pair.chest+pair.gap*0.5
	# Slide across the shoulder as the two players overtake one another.
	# Stagger forearm heights so there is space for both arms to fold.
	var across:=0.25*front.dot(tangent)+0.19*outward.dot(tangent)+0.07*float(pair.slip)
	var target:=line+tangent*across-n*0.055-up*(0.13 if pair.inside else 0.29)
	var extent:=(target-shoulder).limit_length(0.54)
	var elbow:=(outward*0.16-front*0.26-up*0.86)
	elbow-=n*maxf(0.,elbow.dot(n)-0.04)
	# A shared plane keeps both forearms on their own side, leaving
	# 55 mm per capsule. When the shoulders themselves meet, turn
	# the elbow tangent to the opponent instead of forcing the arm in.
	var clear:=smoothstep(0.02,0.48,influence)
	var reach:=maxf(0.,(line-shoulder).dot(n)-0.060)
	var final:=wrist.lerp(shoulder+extent,influence)
	final-=n*maxf(0.,(final-shoulder).dot(n)-reach)*clear
	var bend:=pole.lerp(elbow,influence)
	var axis:=(final-shoulder).normalized()
	var sideway:=n.slide(axis)
	if sideway.length_squared()>0.01:
		var allowed:=maxf(0.,reach-(final-shoulder).dot(n)*0.5)
		var height:=sqrt(maxf(0.001,arm_length*arm_length-0.25*final.distance_squared_to(shoulder)))
		var delta:=bend.slide(axis).normalized()
		var excess:=delta.dot(n)-allowed/height
		if excess>0.:
			var corrected:=delta-sideway*excess/sideway.length_squared()
			bend=bend.lerp(corrected,clear)
	return [final,bend]
