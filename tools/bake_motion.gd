extends SceneTree

# The matches use every clip of the soccer pack under its own file name. These
# short names are kept for the older single-scene replays.
const CLIPS = {"idle":"offensive idle", "jog":"jog forward", "run":"running", "jump":"jump", "header":"header soccerball", "walk":"walking"}
const BONES = ["Hips","Spine2","Neck","Head","HeadTop_End","LeftArm","LeftForeArm","LeftHand","RightArm","RightForeArm","RightHand","LeftUpLeg","LeftLeg","LeftFoot","LeftToeBase","RightUpLeg","RightLeg","RightFoot","RightToeBase"]

func _initialize():
	call_deferred("bake")

func bake():
	var library := {}
	var sources := CLIPS.duplicate()
	for file in DirAccess.get_files_at("res://pack"):
		if file.ends_with(".fbx"):
			sources[file.get_basename()]="pack/"+file.get_basename()
	for key in sources:
		var path := "res://%s.fbx" % sources[key]
		var doc := FBXDocument.new()
		var state := FBXState.new()
		if doc.append_from_file(path,state) != OK:
			quit(1)
			return
		var scene := doc.generate_scene(state)
		root.add_child(scene)
		var player: AnimationPlayer = scene.find_children("*","AnimationPlayer")[0]
		var rig: Skeleton3D = scene.find_children("*","Skeleton3D")[0]
		var ids := PackedInt32Array()
		for bone in BONES:
			var id := rig.find_bone("mixamorig_"+bone)
			if id < 0:
				push_error(path+" missing "+bone)
				quit(1)
				return
			ids.append(id)
		player.play("mixamo_com")
		var duration := player.current_animation_length
		var count := ceili(duration*60)
		var samples := []
		var track := PackedVector3Array()
		var distance := 0.0
		var start := Vector3.ZERO
		for i in range(count+1):
			player.seek(duration*i/count,true)
			var hips := rig.get_bone_global_pose(ids[0]).origin
			if i==0:
				start=hips
			distance=hips.distance_to(start)
			var frame := PackedVector3Array()
			for id in ids:
				# Keep local limb motion and pelvic bob. Rust owns world travel.
				frame.append(rig.get_bone_global_pose(id).origin - Vector3(hips.x,0,hips.z))
			samples.append(frame)
			track.append(Vector3(hips.x-start.x,0,hips.z-start.z))
		library[key]={"duration":duration, "stride":distance, "samples":samples, "track":track}
		print(key," samples=",samples.size()," travel=",distance)
		scene.free()
	var file := FileAccess.open(OS.get_cmdline_user_args()[0],FileAccess.WRITE)
	if file == null:
		quit(1)
		return
	file.store_var(library)
	file.close()
	quit()
