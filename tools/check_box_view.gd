extends SceneTree

func _initialize():
	call_deferred("check")

func check():
	var game=load("res://match_pitch.tscn").instantiate()
	root.add_child(game)
	game.set_process(false)
	var overlay=game.box_view
	if game.showing.is_empty() or overlay==null or overlay.phases.size()<2:
		push_error("Missing service or second-ball phase")
		quit(1)
		return
	var checks:=0
	for phase in overlay.phases:
		if phase.finish<=phase.begin:
			continue
		for t in [phase.begin,phase.finish,phase.begin-0.01,phase.begin]:
			game.cursor=t
			game.update_pose()
			if (overlay.current==phase)!=(t==phase.begin) or not game.camera.transform.is_finite():
				push_error("Wrong tactical phase after seeking")
				quit(1)
				return
			if t!=phase.begin:
				continue
			if not game.hud.flash.text.contains("分區接應" if phase.service else "二點球預判"):
				push_error("Missing tactical readout")
				quit(1)
				return
			for run in phase.runs:
				if run==null:
					continue
				var p:Vector3=game.xyz(run.target)
				if not game.camera.is_position_in_frustum(p):
					push_error("Run target out of view "+str(p))
					quit(1)
					return
				checks+=1
	if checks<10:
		push_error("Missing run markers")
		quit(1)
		return
	print("BOX VIEW OK phases=",overlay.phases.size()," projected targets=",checks)
	quit()
