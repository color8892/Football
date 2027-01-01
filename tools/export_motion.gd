extends SceneTree

# Write the baked clips without Godot's own format, for the Unreal client.
#   godot --headless --path client/godot --script tools/export_motion.gd -- OUT.bin
# OUT: "MOTION01", u32 clips. Each clip: u32 length and UTF-8 name, f64 seconds,
# u32 samples, u32 joints, then f32 x, y, z of every joint of every sample and
# of the root for every sample. Metres, +Y up, +Z forward. The joints are in
# the order of BONES in tools/bake_motion.gd.
func _initialize():
	var db:Dictionary=FileAccess.open("res://motion.bin",FileAccess.READ).get_var(false)
	var out:=FileAccess.open(OS.get_cmdline_user_args()[0],FileAccess.WRITE)
	out.store_buffer("MOTION01".to_ascii_buffer())
	out.store_32(db.size())
	for key in db:
		var clip:Dictionary=db[key]
		var name:PackedByteArray=str(key).to_utf8_buffer()
		out.store_32(name.size())
		out.store_buffer(name)
		out.store_double(clip.duration)
		out.store_32(clip.samples.size())
		out.store_32(clip.samples[0].size())
		for pose in clip.samples:
			out.store_buffer(pose.to_byte_array())
		out.store_buffer(clip.track.to_byte_array())
	print("clips=",db.size()," bytes=",out.get_position())
	quit(int(out.get_error()!=OK))
