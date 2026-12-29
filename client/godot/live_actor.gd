extends "res://player.gd"

# The live stream has no knowledge of future clips. Keep the current Rust
# markers authoritative, and use its 16-point solver packet as the pole
# reference for the rendered legs, whose chains end at the ankle, not toe.
const FootLock=preload("res://foot_lock.gd")
const Motion=preload("res://live_motion.gd")
var motion:Motion
var skin:Node3D
var shadow:MeshInstance3D

func dress(scene:PackedScene,blue:bool,keeper:bool,number:int):
	setup({},blue)
	if not keeper and Motion.available():
		motion=Motion.new()
	if scene!=null:
		skin=preload("res://character.gd").new()
		add_child(skin)
		skin.setup(scene,blue,keeper,number)
		for item in pieces:
			item[1].visible=false
	elif keeper:
		for hand in [6,9]:
			oval(hand,Vector3.ZERO,Vector3.ONE*0.2,Color("#ffd25b"))

# A falling player may be nearly parallel to the original facing vector.
static func axes(direction:Vector3,forward:Vector3)->Basis:
	var up:=direction.normalized()
	if up.is_zero_approx():
		up=Vector3.UP
	var left:=up.cross(forward)
	if left.length_squared()<0.0001:
		left=up.cross(Vector3.UP if absf(up.y)<0.9 else Vector3.BACK)
	left=left.normalized()
	return Basis(left,up,left.cross(up))

func segment(id:int,a:Vector3,b:Vector3,forward:Vector3):
	lengths[id]=a.distance_to(b)
	bone(id,a,axes(b-a,forward))

func stream(p:Dictionary,packet:Array,balance:=1.0,state:="",tick:=-1):
	var face:=vec(p.face).slide(Vector3.UP).normalized()
	if face.is_zero_approx():
		face=Vector3.FORWARD
	var across:=Vector3.UP.cross(face)
	var solved:=packet.size()==16
	var head_pos:=vec(p.points[0])
	var chest:=vec(p.points[1])
	var pelvis:=vec(p.points[2])
	var trunk:=axes(chest-pelvis,face)
	var gait:=0.
	if motion!=null:
		motion.update(p,pelvis,face,balance,state,tick)
		gait=motion.weight
	var neck:=head_pos-(head_pos-chest).normalized()*0.18
	if solved:
		neck=head_pos+vec(packet[2])-vec(packet[3])
		var shoulders:=vec(packet[4])-vec(packet[7])
		trunk=axes(chest-pelvis,shoulders.cross(trunk.y))
	segment(0,pelvis,chest,face)
	segment(1,chest,neck,trunk.z)
	segment(2,neck,head_pos,trunk.z)
	bone(3,head_pos,axes(head_pos-neck,trunk.z))
	toe_y=0.015 if p.boot>0.05 else -0.025
	for j in 2:
		var side:=1.-2.*j
		var arm:=4+3*j
		var shoulder:=vec(packet[arm]) if solved else chest+trunk.x*side*0.19
		var wrist:=vec(packet[arm+2]) if solved else vec(p.points[5+j])
		var elbow:=vec(packet[arm+1]) if solved else joint(shoulder,wrist,trunk.x*side*0.5-face,0.30)
		if gait>0.:
			# Blend in shoulder space, then close the elbow on an equal-link
			# chain. The head, trunk and contact markers remain in Rust space.
			var k:=5+3*j
			var span:=trunk*(motion.pose[k+2]-motion.pose[k])
			var guide:=trunk*(motion.pose[k+1]-motion.pose[k])-span*0.5
			wrist=wrist.lerp(shoulder+span.limit_length(0.574),gait)
			var bend:=elbow-(shoulder+wrist)*0.5
			elbow=joint(shoulder,wrist,bend.lerp(guide,gait),0.29)
		elbow.y=maxf(elbow.y,0.045)
		palms[j]=(1.-smoothstep(0.05,0.11,wrist.y))*(1.-smoothstep(0.3,0.6,pelvis.y))
		segment(arm,shoulder,elbow,face)
		segment(arm+1,elbow,wrist,face)
		bone(arm+2,wrist,axes(wrist-elbow,face))

		var leg:=10+3*j
		var hip:=vec(packet[leg]) if solved else pelvis+across*side*0.095
		var toe:=vec(p.points[3+j])
		var heel:=smoothstep(0.03,0.36,(hip-toe).dot(face)) * 0.75
		var shoe:=Basis(across,heel)*Basis(across,Vector3.UP,face)
		var anchor:=Vector3(0.,toe_y,0.11)
		shoe=BodyIK.roll(hip,toe-shoe*anchor,shoe)
		var ankle:=toe-shoe*anchor
		# A long trailing step can roll the sole through the grass.
		# Pivot about the Rust toe instead of moving the contact point.
		if ankle.y+FootLock.bottom(shoe)<-0.00001:
			var hi:=asin(clampf(-shoe.z.y,0.,1.))
			var lo:=0.
			var flat:=Basis(across,Vector3.UP,face)
			for step in 7:
				var angle:=(lo+hi)*0.5
				var test:=Basis(across,angle)*flat
				if toe.y-(test*anchor).y+FootLock.bottom(test)>=0.:
					lo=angle
				else:
					hi=angle
			shoe=Basis(across,lo)*flat
			ankle=toe-shoe*anchor
		var pole:=face+across*side*0.16
		if solved:
			var bent:=vec(packet[leg+1])-(hip+vec(packet[leg+2]))*0.5
			pole=pole.lerp(bent.normalized(),smoothstep(0.02,0.10,bent.length()))
		if gait>0.:
			# Only the pole is borrowed. Toe-off, heel roll and the boot's
			# exact position continue to come from the current physics frame.
			var k:=11+4*j
			var bend:=motion.pose[k+1]-(motion.pose[k]+motion.pose[k+2])*0.5
			pole=pole.lerp(Basis(across,Vector3.UP,face)*bend.normalized(),gait*0.34)
		var knee:=joint(hip,ankle,pole,LIMB)
		knee=FullBody.above_pitch(knee,hip,ankle,0.045)
		segment(leg,hip,knee,face)
		segment(leg+1,knee,ankle,face)
		bone(leg+2,ankle,shoe)
	if skin!=null:
		skin.follow(self)
	else:
		show_pieces()
	shadow.position=Vector3(pelvis.x,0.018,pelvis.z)
