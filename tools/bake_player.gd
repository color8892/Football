extends SceneTree

# Turns the local Mixamo character into one scene the match viewer can load.
const SIZE = 1024

func _initialize():
	call_deferred("bake")

func shrink(texture:Texture2D)->Texture2D:
	if texture==null:
		return null
	var image:=texture.get_image()
	if image.is_compressed():
		image.decompress()
	if image.get_width()>SIZE:
		image.resize(SIZE,SIZE,Image.INTERPOLATE_LANCZOS)
	image.generate_mipmaps()
	return ImageTexture.create_from_image(image)

func bake():
	var args:=OS.get_cmdline_user_args()
	var doc:=FBXDocument.new()
	var state:=FBXState.new()
	if doc.append_from_file(args[0],state)!=OK:
		quit(1)
		return
	var source:=doc.generate_scene(state)
	var old:Skeleton3D=source.find_children("*","Skeleton3D")[0]
	var rig:=Skeleton3D.new()
	rig.name="Model"
	for i in old.get_bone_count():
		rig.add_bone(old.get_bone_name(i).trim_prefix("mixamorig5_"))
		rig.set_bone_parent(i,old.get_bone_parent(i))
		rig.set_bone_rest(i,old.get_bone_rest(i))
	rig.reset_bone_poses()
	var done:={}
	for part in old.find_children("*","MeshInstance3D"):
		var copy:=MeshInstance3D.new()
		copy.name=part.name.trim_prefix("Ch38_")
		copy.mesh=part.mesh
		copy.skin=part.skin
		copy.skeleton=NodePath("..")
		if part.skin!=null:
			for b in part.skin.get_bind_count():
				var bone:String=part.skin.get_bind_name(b)
				if bone!="":
					part.skin.set_bind_name(b,bone.trim_prefix("mixamorig5_"))
		for i in part.mesh.get_surface_count():
			var mat:StandardMaterial3D=part.mesh.surface_get_material(i)
			if not done.has(mat):
				print("material ",mat.resource_name," normal ",mat.normal_enabled," alpha ",mat.transparency)
				mat.albedo_texture=shrink(mat.albedo_texture)
				if mat.normal_enabled:
					mat.normal_texture=shrink(mat.normal_texture)
				mat.metallic_texture=null
				mat.metallic=0.
				mat.roughness_texture=null
				mat.roughness=0.85
				mat.metallic_specular=0.2
				done[mat]=true
		rig.add_child(copy)
		copy.owner=rig
	for bone in ["Hips","Spine","Spine1","Spine2","Neck","Head","HeadTop_End","LeftShoulder","LeftArm","LeftForeArm","LeftHand","LeftHandMiddle1","LeftUpLeg","LeftLeg","LeftFoot","LeftToeBase","LeftToe_End"]:
		print(bone," ",rig.get_bone_global_rest(rig.find_bone(bone)).origin)
	var scene:=PackedScene.new()
	if scene.pack(rig)!=OK or ResourceSaver.save(scene,args[1],ResourceSaver.FLAG_COMPRESS)!=OK:
		quit(1)
		return
	source.free()
	rig.free()
	quit()
