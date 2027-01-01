extends SceneTree

# Pose recorded live states exactly as the Godot client does. The result is the
# reference for the UE skeleton. States come from tools/record_live.py.
#   godot --headless --path client/godot --script tools/dump_live_pose.gd -- IN.jsonl OUT.bin
#   godot --path client/godot --script tools/dump_live_pose.gd -- IN.jsonl --shots=DIR
# OUT: "LIVEPOSE1", then u32 states, players, bones. For every state: u32 tick,
# and for each player u8 visible and per bone 7 floats, position in metres and
# rotation x, y, z, w, in simulator axes.
const Pitch=preload("res://live_pitch.gd")
const KINDS:=["body_rise","body_fall","rise","descend","dive","claim","tackle","stand_header","keeper"]

func _initialize():
	run.call_deferred()

func run():
	var args:=OS.get_cmdline_user_args()
	var states:=[]
	var source:=FileAccess.open(args[0],FileAccess.READ)
	while source.get_position()<source.get_length():
		states.append(JSON.parse_string(source.get_line()))
	var view:=Pitch.new()
	root.add_child(view)
	view.setup(states[0].pitch)
	if args[1].begins_with("--shots="):
		await shots(view,states,args[1].trim_prefix("--shots="))
		quit()
		return
	var out:=FileAccess.open(args[1],FileAccess.WRITE)
	out.store_buffer("LIVEPOSE1".to_ascii_buffer())
	for n in [states.size(),view.squad.size(),view.squad[0].get_bone_count()]:
		out.store_32(n)
	var broken:=0
	for state in states:
		view.present(state)
		out.store_32(int(state.tick))
		for actor in view.squad:
			out.store_8(int(actor.visible))
			for id in actor.get_bone_count():
				var at:Transform3D=actor.get_bone_global_pose(id)
				var q:=at.basis.get_rotation_quaternion()
				if not at.is_finite():
					broken+=1
				for v in [at.origin.x,at.origin.y,at.origin.z,q.x,q.y,q.z,q.w]:
					out.store_float(v)
	print("states=",states.size()," players=",view.squad.size()," broken=",broken)
	quit(int(broken>0))

# One picture for the kick-off and the first of each listed phase near the ball.
func shots(view,states:Array,folder:String):
	DirAccess.make_dir_recursive_absolute(folder)
	var seen:={}
	for state in states:
		view.present(state)
		var name:="kickoff" if int(state.tick)==0 else ""
		var ball:Vector3=view._v(state.frame.ball)
		for p in state.frame.players:
			if p.phase in KINDS and not seen.has(p.phase) and view._v(p.points[2]).distance_to(ball)<6.:
				name=p.phase
		if name=="" or seen.has(name):
			continue
		seen[name]=true
		await process_frame
		await RenderingServer.frame_post_draw
		root.get_texture().get_image().save_png("%s/%s-%d.png"%[folder,name,int(state.tick)])
		print(name," ",int(state.tick))
