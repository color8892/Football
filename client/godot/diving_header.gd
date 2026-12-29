extends RefCounted

# A diving header is a physical pose even on a miss. Reserve its full span
# before ordinary clips are scheduled. The ball is still sampled by Moves.
static func reserve(plan,contacts:Array):
	for i in plan.moves.size():
		var f:=0
		while f<plan.frames.size():
			if plan.frames[f].players[i].phase!="dive_header":
				f+=1
				continue
			var start:=f
			while f<plan.frames.size() and (f==start or not plan.cuts.has(f)) and plan.frames[f].players[i].phase=="dive_header":
				f+=1
			var m:={"clip":"diving header","plunge":true,"first":start,"last":f-1,"at":start}
			for c in contacts:
				if int(c.player)==i and c.action=="header" and c.tick/4.>=start and c.tick/4.<f:
					m.impact=plan.impact_frame(c)
					m.at=m.impact
					break
			plan.moves[i].append(m)
			plan.used[m.clip]=plan.used.get(m.clip,0)+1

# As the spine rotates through horizontal, keep the shoulder line as the
# reference axis. Looking along the spine would flip the neck and shoulders.
static func pose(rig,points:Array[Vector3],face:Vector3,m:Dictionary,t:float,stand:PackedVector3Array):
	var weight:=smoothstep(0.,6.,minf(t-m.first,m.last-t))
	var turned:=Basis(Vector3.UP.cross(face),Vector3.UP,face)
	var hip:=points[2]
	var chest:=points[1]
	var head:=points[0]
	var up:=(head-hip).normalized()
	var across:=Vector3.UP.cross(face).slide(up).normalized()
	var front:=across.cross(up).normalized()
	var neck:=head-up*0.19
	var pitch:=atan2(up.dot(face),up.y)
	var prone:=smoothstep(0.12,1.35,pitch)
	var nod:=0.
	if m.has("impact"):
		var d:float=t-m.impact
		nod=lerpf(-0.12,0.22,smoothstep(-3.,3.,d))*(1.-smoothstep(3.,8.,d))
	rig.link(0,hip,chest,front)
	rig.link(1,chest,neck,front)
	rig.link(2,neck,head,front)
	rig.bone(3,head,Basis(across,up,front)*Basis(Vector3.RIGHT,nod-0.94*prone))
	for side in 2:
		var out:=across*(1.-2.*side)
		var arm:=4+side*3
		var shoulder:=chest+out*0.19+up*0.02
		var src:=5+3*side
		var swinging:=shoulder+turned*(stand[src+2]-stand[src])*0.94
		var hand:=swinging.lerp(points[5+side],weight)
		# Fold the elbows outward to take the weight as the palms meet turf.
		var pole:=turned*((stand[src+1]-stand[src]).normalized()-(stand[src+2]-stand[src]).normalized()*0.5)
		var elbow:Vector3=rig.joint(shoulder,hand,pole.lerp(out*0.90-up*0.60-front*0.36,weight),0.29)
		elbow.y=maxf(elbow.y,0.07)
		rig.link(arm,shoulder,elbow,front)
		rig.link(arm+1,elbow,hand,front)
		rig.bone(arm+2,hand,Basis(Quaternion(Vector3.UP,(hand-elbow).normalized())))
		var leg:=10+side*3
		var socket:=hip+out*0.095
		var boot:=Basis(across,1.30*prone)*turned
		var ankle:Vector3=points[3+side]-boot*Vector3(0,rig.toe_y,0.11)
		var knee_bend:=face+out*(0.20+0.45*prone)-Vector3.UP*prone
		var knee:Vector3=rig.joint(socket,ankle,knee_bend,rig.LIMB)
		knee.y=maxf(knee.y,0.065)
		rig.link(leg,socket,knee,front)
		rig.link(leg+1,knee,ankle,front)
		rig.bone(leg+2,ankle,boot)
