extends RefCounted

# Stateless constraints. The contact marker has priority over the ankle,
# then the pelvis and spine share any remaining correction. All units in m.
const REACH:=0.898
const GROUND:=Vector3(1,0,1)
const FOOT:=Vector3(0,0.015,0.11)

# Plant the support foot and transfer weight onto it for a grounded kick.
# Only use the brief stance around contact. A running volley has no such anchor.
static func prepare(plan,i:int,m:Dictionary,hit:Dictionary):
	if m.whole or m.leg<0 or m.part!=3+m.leg or hit.ball[1]>0.42:
		return
	var t:float=plan.impact_frame(hit)
	var f:=floori(t)
	if f<0 or f+1>=plan.frames.size() or plan.cuts.has(f+1) or t<m.first or t>m.last:
		return
	var a:Dictionary=plan.frames[f].players[i]
	var b:Dictionary=plan.frames[f+1].players[i]
	var other:=4-int(m.leg)
	var support:Vector3=plan.vec(a.points[other]).lerp(plan.vec(b.points[other]),t-f)
	if support.y>0.115:
		return
	var hip:Vector3=plan.vec(a.points[2]).lerp(plan.vec(b.points[2]),t-f)
	var center:Vector3=plan.vec(hit.center)
	var face:Vector3=plan.vec(a.face).lerp(plan.vec(b.face),t-f).normalized()
	var basis:=Basis(Vector3.UP.cross(face),Vector3.UP,face)
	var key:PackedVector3Array=plan.key_pose(m)
	var side:int=1-m.leg if m.mirror else m.leg
	var boot:=key[13+4*side]*0.94+FOOT
	if m.mirror:
		boot.x=-boot.x
	# Offset from the original recording's striking foot to the real boot.
	# Carry a bounded part through the backswing and follow-through.
	var offset:=((center-hip*GROUND-basis*boot)*GROUND).limit_length(0.21)
	var balance:=((support-hip)*GROUND).limit_length(0.22)
	m.kick={"at":t,"anchor":support,"offset":offset,"balance":balance}

static func transfer(m:Dictionary,t:float,w:float,targets:Array[Vector3],clip:Array[Vector3],pinned:Array):
	var dt:float=t-m.kick.at
	var load:=smoothstep(-8.,-1.,dt)*(1.-smoothstep(1.,7.,dt))
	var support:int=4-m.leg
	var diff:Vector3=m.kick.anchor-targets[support]
	var plant:float=load*w*(1.-pinned[support])*(1.-smoothstep(0.02,0.15,absf(diff.y)))
	targets[support]+=diff.limit_length(0.10)*plant
	var lean:Vector3=m.kick.balance*(w*load*0.23)
	targets[2]+=lean*(1.-pinned[2])
	targets[1]+=lean*1.5*(1.-pinned[1])
	targets[0]+=lean*1.2*(1.-pinned[0])
	# Warp from the hip along the leg, using the knee to guide the IK pole.
	var leg:int=11+4*m.leg
	for k in [1,2,3]:
		clip[leg+k]+=m.kick.offset*load*(0.5 if k==1 else 1.)

# Roll the heel off the grass around a fixed toe. For a local X rotation
# solve |hip - toe + Rx(angle) * FOOT| = REACH by the cosine rule.
static func roll(hip:Vector3,ankle:Vector3,boot:Basis)->Basis:
	if hip.distance_squared_to(ankle)<=REACH*REACH:
		return boot
	var v:=boot.transposed()*(hip-ankle)-FOOT
	var a:=v.y*FOOT.y+v.z*FOOT.z
	var b:=v.z*FOOT.y-v.y*FOOT.z
	var length:=Vector2(a,b).length()
	if b>=0. or length<0.00001:
		return boot
	var cos_angle:float=(REACH*REACH-v.length_squared()-FOOT.length_squared())/(2.*length)
	var angle:=atan2(b,a)+acos(clampf(cos_angle,-1.,1.))
	# Do not keep turning when the toes are already pointed down.
	var limit:=clampf(1.10-asin(clampf(-boot.z.y,-1.,1.)),0.,0.52)
	return boot*Basis(Vector3.RIGHT,clampf(angle,0.,limit))

static func solve(targets:Array[Vector3],hips:Vector3,ankles:Array[Vector3],feet:Array[Basis],pinned:Array,freedom:float):
	var pelvis:=targets[2]
	for j in 2:
		var socket:=pelvis+hips*(1.-2.*j)*0.095
		var boot:=feet[j]
		var next:=roll(socket,ankles[j],boot)
		ankles[j]+=(boot*FOOT-next*FOOT)
		feet[j]=next
	# Project the pelvis onto the two reach spheres before writing any
	# parent bones. Late writes to the pelvis would move a pinned head.
	if freedom<=0. or pinned[2]>=1. or pelvis.y<0.60:
		return
	var at:=pelvis
	for j in 2:
		var to:=ankles[j]-(at+hips*(1.-2.*j)*0.095)
		at+=to-to.limit_length(REACH)
	var shift:Vector3=(at-pelvis).limit_length(0.10)*minf(1.,freedom*5.)*(1.-pinned[2])
	targets[2]+=shift
	targets[1]+=shift*(1.-pinned[1])
	targets[0]+=shift*(1.-pinned[0])
