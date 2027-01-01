extends SceneTree

# The switch on the home page reaches the simulator, and J then lays the
# cross off to a teammate through the real input of the practice scene.
const Home = preload("res://home.tscn")
const Drill = preload("res://live_cross.tscn")
const Library = preload("res://library.gd")
var game
var failures := 0

func _initialize():
	run.call_deferred()

func expect(ok: bool, message: String):
	if not ok:
		push_error(message)
		failures += 1

func key(code: Key, down := true):
	var ev := InputEventKey.new()
	ev.keycode = code
	ev.pressed = down
	game._input(ev)

# One cross with L, then J every half second with nothing else held.
func cross(number: int) -> Dictionary:
	game.seed_value = number
	key(KEY_R)
	var end := Time.get_ticks_msec()+9000
	var last := -1
	var held := false
	while Time.get_ticks_msec()<end:
		await process_frame
		if game.state.is_empty():
			if game.child.is_empty() and game.hud.mode!="loading": break
			continue
		var step: int = game.state.tick/4
		if step==last: continue
		last = step
		# The clock of the practice starts with the first input.
		if step==0: key(KEY_L)
		if step==10: key(KEY_L,false)
		if step>=30 and step%15==0 and not held:
			held = true
			key(KEY_J)
		elif held and step%15==4:
			held = false
			key(KEY_J,false)
		for c in game.state.get("contacts",[]):
			if c.action=="header" and c.player<11:
				if held: key(KEY_J,false)
				return c
		if step>130: break
	if held: key(KEY_J,false)
	return {}

func run():
	expect(Library.aerial()==0,"must be off at first")
	var home = Home.instantiate()
	root.add_child(home)
	await process_frame
	var chip: Button = home.get_node("AerialAI")
	expect(chip.text.ends_with("關"),"wrong label at first")
	chip.pressed.emit()
	expect(Library.aerial()==317 and chip.text.ends_with("開"),"switch does not turn on")
	chip.pressed.emit()
	expect(Library.aerial()==0 and chip.text.ends_with("關"),"switch does not turn off")
	chip.pressed.emit()
	var square: Button = home.get_node("SquareUp")
	expect(not Library.square_up() and square.text.ends_with("關"),"squaring up must be off at first")
	chip.pressed.emit()
	square.pressed.emit()
	expect(Library.square_up() and Library.aerial()==317 and square.text.ends_with("開") and chip.text.ends_with("開"),"squaring up brings the aerial reads")
	for other in home.find_children("*","Button",true,false):
		if other!=square and other.is_visible_in_tree():
			expect(not other.get_global_rect().intersects(square.get_global_rect()),"switch overlaps "+other.text)
	chip.pressed.emit()
	expect(not Library.square_up() and square.text.ends_with("關"),"squaring up goes off with the aerial reads")
	chip.pressed.emit()
	for other in home.find_children("*","Button",true,false):
		if other!=chip and other.is_visible_in_tree():
			expect(not other.get_global_rect().intersects(chip.get_global_rect()),"switch overlaps "+other.text)
	home.queue_free()
	await process_frame
	game = Drill.instantiate()
	game.replay_dir = ""
	root.add_child(game)
	var headed := 0
	var laid := 0
	for k in 5:
		var c := await cross(k+1)
		if not c.is_empty():
			headed += 1
			var impact = c.heading.get("impact")
			if impact != null and impact.get("relay") != null: laid += 1
	expect(headed>0,"no header after a cross")
	expect(laid==headed,"J did not choose a teammate")
	print("LIVE AERIAL headed=",headed," laid_off=",laid," failures=",failures)
	game.stop()
	game.queue_free()
	await process_frame
	quit(int(failures>0))
