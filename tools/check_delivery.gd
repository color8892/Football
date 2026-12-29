extends SceneTree

func _initialize():
	call_deferred("check")

func check():
	var game=load("res://match_pitch.tscn").instantiate()
	root.add_child(game)
	game.set_process(false)
	if game.gallery.size()!=1 or game.showing.is_empty():
		push_error("Missing live cross")
		quit(1)
		return
	var shot:Dictionary=game.showing.move
	var hit:Dictionary=shot.contact
	var part:int=game.PARTS.find(hit.part)
	var marker:=Vector3.ZERO
	var error:=0.
	for t in [shot.first,shot.at,shot.last,shot.at]:
		game.cursor=t
		game.update_pose()
		if game.showing.is_empty() or not game.camera.transform.is_finite() or not game.hud.flash.text.contains(shot.clip):
			push_error("Invalid delivery camera or readout")
			quit(1)
			return
		if t!=shot.at:
			continue
		var at:Vector3=game.squad[int(hit.player)].play_marker(part)
		if marker!=Vector3.ZERO and not at.is_equal_approx(marker):
			push_error("Seeking changed the contact")
			quit(1)
			return
		marker=at
		error=maxf(at.distance_to(game.xyz(hit.center)),game.ball.position.distance_to(game.xyz(hit.ball)))
		if error>0.0001 or not game.hud.flash.text.contains(shot.result):
			push_error("Contact error %.6f m at %s"%[error,hit.part])
			quit(1)
			return
	print("DELIVERY OK ",shot.clip," ",shot.result," ",hit.part," error_m=",error," recorded=",game.plan.recorded!=null)
	quit()
