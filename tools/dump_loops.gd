extends SceneTree

# Writes the running clips of the animation pack as JSON for bake_gait.py.
const LOOPS=["jog forward","jog forward diagonal","jog forward diagonal (2)","jog strafe left","jog strafe right",
	"jog backward","jog backward diagonal","jog backward diagonal (2)","run","offensive idle"]

func _initialize():
	var bank:Dictionary=FileAccess.open("res://motion.bin",FileAccess.READ).get_var()
	var out:={}
	for clip in LOOPS:
		var shots:=[]
		for i in bank[clip].samples.size():
			var row:=[]
			for v in bank[clip].samples[i]:
				row.append_array([v.x,v.y,v.z])
			var t:Vector3=bank[clip].track[i]
			row.append_array([t.x,t.z])
			shots.append(row)
		out[clip]={"duration":bank[clip].duration,"samples":shots}
	var file:=FileAccess.open(OS.get_cmdline_user_args()[0],FileAccess.WRITE)
	file.store_string(JSON.stringify(out,"",false,true))
	file.close()
	quit()
