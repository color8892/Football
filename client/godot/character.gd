extends Node3D

# Dresses a match skeleton in the local character model. The skeleton keeps
# deciding where every joint is; this only turns and stretches the skin.
# Model bone: [skeleton joint it starts at, joint it points to, facing bone]
const SEGMENTS = {
	"LeftUpLeg":["hip_l","knee_l",10],"LeftLeg":["knee_l","ankle_l",11],
	"RightUpLeg":["hip_r","knee_r",13],"RightLeg":["knee_r","ankle_r",14],
	"LeftArm":["arm_l","elbow_l",4],"LeftForeArm":["elbow_l","wrist_l",5],
	"RightArm":["arm_r","elbow_r",7],"RightForeArm":["elbow_r","wrist_r",8],
}
const SKINS = [Color.WHITE,Color("#e6c4ae"),Color("#b98c74"),Color("#8d654f"),Color("#f4e2d6"),Color("#d3a88f")]
const HAIRS = [Color.WHITE,Color("#6b5a50"),Color("#3a332f"),Color("#c9a67a"),Color("#8a5f40")]
static var kits:Dictionary={}
var model:Skeleton3D
var ids:={}
var rests:=[]
var globals:=[]
var order:=[]
var braced:=Vector2.ZERO

func setup(scene:PackedScene,blue:bool,keeper:bool,number:int):
	model=scene.instantiate()
	add_child(model)
	for i in model.get_bone_count():
		ids[model.get_bone_name(i)]=i
		rests.append(model.get_bone_global_rest(i))
		globals.append(rests[i])
	var shirt:=Color("#2f6fe4") if blue else Color("#ec4a1c")
	if keeper:
		shirt=Color("#e8c21f") if blue else Color("#37b36b")
	for part in model.get_children():
		part.custom_aabb=AABB(Vector3(-2,-0.5,-2),Vector3(4,3.5,4))
	paint("Shirt",shirt,0.75)
	paint("Shorts",Color("#16233c") if blue else Color("#f4f1e8"),0.8)
	paint("Socks",Color("#f4f1e8") if blue else shirt,0.9)
	paint("Shoes",Color("#1b1f29") if number%3 else Color("#e9e9e4"),0.5)
	tint("Body",SKINS[(number*5+int(blue)*2)%SKINS.size()])
	var hair:Color=HAIRS[(number*3+int(blue))%HAIRS.size()]
	tint("Hair",hair)
	# Curl the fingers a little. The captured hands are flat.
	for side in ["Left","Right"]:
		curl_fingers(side,0.)

func curl_fingers(side:String,support:float):
	var curl:=Quaternion(Vector3.RIGHT,lerpf(0.32,0.15,support))
	for finger in ["Index","Middle","Ring","Pinky"]:
		for k in [1,2,3]:
			var id:int=ids["%sHand%s%d"%[side,finger,k]]
			model.set_bone_pose_rotation(id,model.get_bone_rest(id).basis.get_rotation_quaternion()*curl)

# Flat team colour with the cloth folds of the model.
func paint(part:String,color:Color,rough:float):
	var node:MeshInstance3D=model.get_node(part)
	var key:="%s %s"%[part,color]
	if not kits.has(key):
		var mat:=StandardMaterial3D.new()
		var base:StandardMaterial3D=node.mesh.surface_get_material(0)
		mat.albedo_color=color
		mat.roughness=rough
		mat.normal_enabled=base.normal_enabled
		mat.normal_texture=base.normal_texture
		kits[key]=mat
	node.material_override=kits[key]

func tint(part:String,color:Color):
	var node:MeshInstance3D=model.get_node(part)
	var key:="%s %s"%[part,color]
	if not kits.has(key):
		var mat:StandardMaterial3D=node.mesh.surface_get_material(0).duplicate()
		mat.albedo_color=color
		if part=="Hair":
			mat.transparency=BaseMaterial3D.TRANSPARENCY_ALPHA_SCISSOR
			mat.alpha_scissor_threshold=0.4
		kits[key]=mat
	node.material_override=kits[key]

static func frame(along:Vector3,face:Vector3)->Basis:
	var y:=along.normalized()
	var x:=y.cross(face)
	if x.length_squared()<0.0001:
		x=y.cross(Vector3.RIGHT)
	x=x.normalized()
	return Basis(x,y,x.cross(y))

# Turn a bone from its rest direction to the wanted one and match its length.
func aim(bone:String,child:String,from:Vector3,to:Vector3,face:Vector3,rest_face:=Vector3.BACK,stretch:=true):
	var rest:Transform3D=rests[ids[bone]]
	var span:Vector3=rests[ids[child]].origin-rest.origin
	var turn:=frame(to-from,face)
	var still:=frame(span,rest_face)
	if stretch:
		turn=turn*Basis.from_scale(Vector3(1,clampf((to-from).length()/span.length(),0.8,1.25),1))
	globals[ids[bone]]=Transform3D(turn*still.transposed()*rest.basis,from)

func between(bone:String,start:Transform3D,finish:Transform3D,first:String,last:String):
	var rest:Transform3D=rests[ids[bone]]
	var a:Transform3D=rests[ids[first]]
	var b:Transform3D=rests[ids[last]]
	var u:float=(rest.origin.y-a.origin.y)/(b.origin.y-a.origin.y)
	var turn:=start.basis.orthonormalized().slerp(finish.basis.orthonormalized(),u)
	globals[ids[bone]]=Transform3D(turn*rest.basis,start.origin.lerp(finish.origin,u))

func follow(rig:Skeleton3D):
	var j:=[]
	# Keep the model where the player is, so it is lit and culled correctly.
	var home:=rig.get_bone_global_pose(0).origin*Vector3(1,0,1)
	position=home
	for i in 16:
		var at:=rig.get_bone_global_pose(i)
		at.origin-=home
		j.append(at)
	# The rig joints: 0 hips, 1 chest, 2 neck, 3 head centre, arms, legs.
	var hips:Transform3D=Transform3D(j[0].basis,j[0].origin)
	var chest:Transform3D=j[1]
	var up:Vector3=chest.basis.y
	globals[ids.Hips]=Transform3D(hips.basis*rests[ids.Hips].basis,hips.origin)
	var top:=Transform3D(chest.basis,chest.origin+up*0.02)
	between("Spine",hips,top,"Hips","Spine2")
	between("Spine1",hips,top,"Hips","Spine2")
	globals[ids.Spine2]=Transform3D(chest.basis*rests[ids.Spine2].basis,top.origin)
	var head:Transform3D=j[3]
	var skull:Vector3=head.origin-head.basis.y*0.105-head.basis.z*0.012
	var nape:Vector3=(top.origin+up*0.150-chest.basis.z*0.03).lerp(skull-head.basis.y*0.07,0.4)
	aim("Neck","Head",nape,skull,chest.basis.z)
	globals[ids.Head]=Transform3D(head.basis*rests[ids.Head].basis,skull)
	for side in 2:
		var name:="Left" if side==0 else "Right"
		var arm:=4+3*side
		var leg:=10+3*side
		var x:=1.-2.*side
		var shoulder:Vector3=j[arm].origin+up*0.085
		var root:Vector3=top.origin+chest.basis*(rests[ids[name+"Shoulder"]].origin-rests[ids.Spine2].origin)
		aim(name+"Shoulder",name+"Arm",root,shoulder,chest.basis.z)
		var elbow:Vector3=j[arm+1].origin
		var wrist:Vector3=j[arm+2].origin
		# The elbow bends in one plane; its normal keeps the arm from twisting.
		var hinge:=(elbow-shoulder).cross(wrist-elbow)
		var outward:Vector3=chest.basis.x*x
		hinge=(hinge.normalized() if hinge.length()>0.004 else up)
		if hinge.dot(up)*x<-0.98:
			hinge=-hinge
		aim(name+"Arm",name+"ForeArm",shoulder,elbow,hinge.cross(elbow-shoulder),-Vector3.UP.cross(Vector3.RIGHT*x)*-1.)
		aim(name+"ForeArm",name+"Hand",elbow,wrist,hinge.cross(wrist-elbow),-Vector3.UP.cross(Vector3.RIGHT*x)*-1.)
		var fore:Transform3D=globals[ids[name+"ForeArm"]]
		var relax:Basis=fore.basis.orthonormalized()*rests[ids[name+"ForeArm"]].basis.inverse()
		# Open the gripping fingers as the hand takes weight. Restore
		# the original curl even when seeking directly out of a fall.
		if braced[side]!=rig.palms[side]:
			braced[side]=rig.palms[side]
			curl_fingers(name,braced[side])
		# In the T pose fingers point along +/-X and the palms face down.
		if rig.palms[side]>0.:
			var forward:Vector3=(wrist-elbow).slide(Vector3.UP)
			if forward.length_squared()>0.001:
				var across:=forward.normalized()*x
				var flat:=Basis(across,Vector3.UP,across.cross(Vector3.UP))
				relax=relax.slerp(flat,rig.palms[side])
		globals[ids[name+"Hand"]]=Transform3D(relax*rests[ids[name+"Hand"]].basis,wrist)
		var hip:Vector3=j[leg].origin
		var knee:Vector3=j[leg+1].origin
		var ankle:Vector3=j[leg+2].origin+j[leg+2].basis.y*0.03
		var bend:=(knee-(hip+ankle)*0.5)
		var ahead:Vector3=(bend.normalized() if bend.length()>0.02 else j[leg].basis.z)
		aim(name+"UpLeg",name+"Leg",hip,knee,ahead)
		aim(name+"Leg",name+"Foot",knee,ankle,ahead)
		globals[ids[name+"Foot"]]=Transform3D(j[leg+2].basis*rests[ids[name+"Foot"]].basis,ankle)
		var toe:Vector3=rests[ids[name+"ToeBase"]].origin-rests[ids[name+"Foot"]].origin
		globals[ids[name+"ToeBase"]]=Transform3D(j[leg+2].basis*rests[ids[name+"ToeBase"]].basis,ankle+j[leg+2].basis*toe)
	for bone in ["Hips","Spine","Spine1","Spine2","Neck","Head","LeftShoulder","LeftArm","LeftForeArm","LeftHand",
			"RightShoulder","RightArm","RightForeArm","RightHand","LeftUpLeg","LeftLeg","LeftFoot","LeftToeBase",
			"RightUpLeg","RightLeg","RightFoot","RightToeBase"]:
		var id:int=ids[bone]
		var parent:=model.get_bone_parent(id)
		var local:Transform3D=globals[id] if parent<0 else globals[parent].affine_inverse()*globals[id]
		model.set_bone_pose_position(id,local.origin)
		model.set_bone_pose_rotation(id,local.basis.get_rotation_quaternion())
		model.set_bone_pose_scale(id,local.basis.get_scale())
