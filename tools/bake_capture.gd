extends SceneTree

# Packs clips made by capture_clip.py for the match viewer. After "@" follow the
# second of the kick, a clip of the pack and the second of its kick: from the kick
# on that clip takes over, because film rarely shows a clean follow-through.
#   godot --headless --path client/godot --script "$PWD/tools/bake_capture.gd" -- \
#       "$PWD/client/godot/captured.bin" "captured cross=/full/path/CLIP.json@1.62@strike foward jog@0.47"
# The names have to be listed in moves.gd. Without the file the viewer uses
# the clips of the pack only.

func _initialize():
	var args:=OS.get_cmdline_user_args()
	var library:={}
	var pack:Dictionary=FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	for item in args.slice(1):
		var part:=item.split("=",true,1)
		var join:=part[1].split("@")
		part[1]=join[0]
		var raw=JSON.parse_string(FileAccess.get_file_as_string(part[1]))
		var clip:={"duration":raw.duration,"samples":[],"track":PackedVector3Array()}
		for frame in raw.samples:
			var body:=PackedVector3Array()
			for v in frame:
				body.append(Vector3(v[0],v[1],v[2]))
			clip.samples.append(body)
		for v in raw.track:
			clip.track.append(Vector3(v[0],v[1],v[2]))
		if join.size()==4:
			splice(clip,float(join[1]),pack[join[2]],float(join[3]))
		clip.stride=clip.track[-1].length()
		library[part[0]]=clip
		print(part[0]," samples=",clip.samples.size())
	var file:=FileAccess.open(args[0],FileAccess.WRITE)
	file.store_var(library)
	file.close()
	quit()

func splice(clip:Dictionary,kick:float,other:Dictionary,other_kick:float):
	var shots:=[]
	var track:=PackedVector3Array()
	var total:float=kick+other.duration-other_kick
	for i in int(total*60.)+1:
		var t:=i/60.
		var w:=smoothstep(kick-0.16,kick-0.02,t)
		var a:PackedVector3Array=clip.samples[mini(i,clip.samples.size()-1)]
		var at:float=clampf((t-kick+other_kick)/other.duration,0.,1.)*(other.samples.size()-1)
		var b:PackedVector3Array=other.samples[int(at)]
		var c:PackedVector3Array=other.samples[mini(int(at)+1,other.samples.size()-1)]
		var body:=PackedVector3Array()
		for j in a.size():
			body.append(a[j].lerp(b[j].lerp(c[j],at-int(at)),w))
		shots.append(body)
		track.append(clip.track[mini(i,clip.track.size()-1)])
	clip.samples=shots
	clip.track=track
	clip.duration=(shots.size()-1)/60.
