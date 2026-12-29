extends SceneTree

func _initialize():
	call_deferred("check")

func check():
	var game=load("res://match_pitch.tscn").instantiate()
	root.add_child(game)
	game.set_process(false)
	var args:=OS.get_cmdline_user_args()
	var landing:=args.has("--landing")
	var body:=landing or args.has("--body")
	var balance:=args.has("--balance")
	var falls:=args.has("--falls")
	var steps:=args.has("--steps")
	var count:int=game.gallery.size()
	var valid:bool=count>=2 if body and not landing else count==4
	if args.has("--full-body"):
		valid=count==4 and game.gallery.any(func(s):return s.move.get("full","")=="save")
	if args.has("--live-body"):
		valid=count==3
	if args.has("--stride"):
		valid=count==6
	if steps or falls:
		valid=count>=4 if steps else count==1
	if not valid or game.showing.is_empty():
		push_error("Missing movement close-ups")
		quit(1)
		return
	for i in count:
		var m:Dictionary=game.showing.move
		if (balance and not m.has("stability")) or (falls and not m.has("roll")) or (steps and not m.has("step")):
			push_error("Wrong recovery shot")
			quit(1)
			return
		if body:
			if not game.showing.has("view") or (game.showing.other==null)!=landing:
				push_error("Missing body camera or partner")
				quit(1)
				return
		for key in ["first","at","last"]:
			game.cursor=m[key]
			game.update_pose()
			if args.has("--stride") and (not m.has("stride") or not game.hud.flash.text.contains("m/s")):
				push_error("Missing running profile")
				quit(1)
				return
			if args.has("--live-body") and key=="at" and (not m.has("drive") or not game.hud.flash.text.contains("支撐")):
				push_error("Missing live support readout")
				quit(1)
				return
			if balance and (not game.hud.flash.text.contains("%") or not game.hud.flash.visible):
				push_error("Missing match physics readout")
				quit(1)
				return
			if not game.camera.transform.is_finite() or game.showing.is_empty():
				push_error("Invalid camera for "+m.clip)
				quit(1)
				return
		game.next_move(1)
	game.next_move(-1)
	if game.page!=count-1:
		push_error("Gallery did not wrap")
		quit(1)
		return
	print("GALLERY OK ",count," close-ups body=",body)
	quit()
