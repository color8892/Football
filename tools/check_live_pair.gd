extends SceneTree

# The switch for the trained pair on the home page, its orders in the practice
# scene, the player taking over, restart, pause, the other wing, and a missing
# or damaged model file.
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

# One cross with L. Afterwards nothing, or run with S from well after the kick. Counts the views with an order in force.
func cross(number: int, steer: bool) -> Dictionary:
	game.seed_value = number
	key(KEY_R)
	var end := Time.get_ticks_msec()+9000
	var last := -1
	var out := {"told":0,"on":true,"reason":"","choice":-1,"headed":false,"steps":0,"late":0}
	while Time.get_ticks_msec()<end:
		await process_frame
		if game.state.is_empty():
			if game.child.is_empty() and game.hud.mode!="loading": break
			continue
		var step: int = game.state.tick/4
		if step==last: continue
		last = step
		out.steps = step
		if step==0: key(KEY_L)
		if step==10: key(KEY_L,false)
		if step==24 and steer: key(KEY_S)
		var pair = game.state.get("pair")
		if pair==null:
			out.on = false
			out.reason = "absent"
		else:
			out.on = pair.on
			out.reason = str(pair.get("reason",""))
			if pair.runner!=null and pair.runner<11:
				out.told += 1
				if step>26: out.late += 1
			if pair.last!=null: out.choice = int(pair.last.choice)
		for c in game.state.get("contacts",[]):
			if c.action=="header" and c.player<11: out.headed = true
		if step>90: break
	if steer: key(KEY_S,false)
	return out

func run():
	var file := Library.pair_file()
	expect(not Library.pair(),"must be off at first")
	var home = Home.instantiate()
	root.add_child(home)
	await process_frame
	var chip: Button = home.get_node("PairAI")
	expect(not chip.disabled and chip.text.ends_with("關"),"switch not ready")
	for other in home.find_children("*","Button",true,false):
		if other!=chip and other.is_visible_in_tree():
			expect(not other.get_global_rect().intersects(chip.get_global_rect()),"switch overlaps "+other.text)
	home.queue_free()
	await process_frame
	game = Drill.instantiate()
	game.replay_dir = ""
	root.add_child(game)
	var plain := await cross(1,false)
	expect(plain.reason=="absent","the usual match mentions the pair")
	chip = null
	Library.paired = 1
	key(KEY_F3)
	var told := 0
	var headed := 0
	for k in 4:
		var seen := await cross(k+1,false)
		expect(seen.on,"pair is off: "+seen.reason)
		told += int(seen.told>0)
		headed += int(seen.headed)
		if k==0:
			key(KEY_ESCAPE)
			var at: int = game.state.tick
			for n in 6: await process_frame
			expect(game.paused and game.state.tick==at,"pause")
			game.hud.resume_requested.emit()
	expect(told>0,"nobody follows the model")
	expect(game.hud.plan.visible and game.hud.plan_lines[1].text.contains("搶點"),"decision not shown: "+game.hud.plan_lines[1].text)
	key(KEY_F3)
	await process_frame
	var steered := 0
	var before := 0
	for k in 2:
		var seen := await cross(k+1,true)
		steered += seen.late
		before += seen.told
	expect(before>0 and steered==0,"the model keeps a player who is steered")
	key(KEY_TAB)
	expect(game.wing=="left","other wing")
	var left := 0
	for k in 3: left += int((await cross(k+1,false)).told>0)
	expect(left>0,"nobody follows the model on the left")
	# Trouble with the file never stops the match.
	var raw := FileAccess.get_file_as_bytes(file)
	raw[raw.size()/2] ^= 1
	var bad := ProjectSettings.globalize_path("user://bad-pair.bin")
	var f := FileAccess.open(bad,FileAccess.WRITE)
	f.store_buffer(raw)
	f.close()
	for path in [bad, bad+".missing"]:
		game.pair_file = path
		var seen := await cross(1,false)
		expect(not seen.on and seen.told==0 and seen.steps>90,"no fallback for "+path)
		expect(game.hud.plan.visible and game.hud.plan_lines[1].text.contains("模型檔"),"no reason shown")
	print("LIVE PAIR told=",told,"/4 headed=",headed," left=",left,"/3 failures=",failures)
	game.stop()
	game.queue_free()
	await process_frame
	quit(int(failures>0))
