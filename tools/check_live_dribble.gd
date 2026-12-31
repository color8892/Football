extends SceneTree

# The switch for the trained carrier on the home page, red being led in a live
# match, the decision on F3, restart, and a missing or damaged model file.
const Home = preload("res://home.tscn")
const MatchScene = preload("res://live_match.tscn")
const Library = preload("res://library.gd")
var game
var failures := 0

func _initialize():
	run.call_deferred()

func expect(ok: bool, message: String):
	if not ok:
		push_error(message)
		failures += 1

func key(code: Key):
	var ev := InputEventKey.new()
	ev.keycode = code
	ev.pressed = true
	game._input(ev)

# Play on without touching the controls. Counts decisions and views with somebody led.
func watch(number: int, steps: int) -> Dictionary:
	game.seed_value = number
	game.start()
	var end := Time.get_ticks_msec()+1000*(steps/30+8)
	var out := {"on":false,"reason":"absent","asked":0,"led":0,"blue":0,"steps":0,"said":""}
	var last := -1
	var at := -1
	while Time.get_ticks_msec()<end and out.steps<steps:
		await process_frame
		if game.state.is_empty():
			if game.child.is_empty() and game.hud.mode!="loading": break
			continue
		var step: int = game.state.tick/4
		if step==at: continue
		at = step
		out.steps = step
		var dribble = game.state.get("dribble")
		if dribble==null: continue
		out.on = dribble.on
		out.reason = str(dribble.get("reason",""))
		if dribble.last!=null and int(dribble.last.tick)!=last:
			last = int(dribble.last.tick)
			out.asked += 1
		if dribble.runner!=null:
			out.led += 1
			out.blue += int(dribble.runner<11)
		if game.hud.lead_line.get_parent().visible: out.said = game.hud.lead_line.text
	return out

func run():
	var file := Library.dribble_file()
	expect(not Library.dribble(),"must be off at first")
	var home = Home.instantiate()
	root.add_child(home)
	await process_frame
	await process_frame
	var chip: Button = home.get_node("DribbleAI")
	expect(not chip.disabled and chip.text.ends_with("關"),"switch not ready")
	for other in home.find_children("*","Button",true,false):
		if other!=chip and other.is_visible_in_tree():
			expect(not other.get_global_rect().intersects(chip.get_global_rect()),"switch overlaps "+other.text)
	chip.pressed.emit()
	expect(Library.dribble() and chip.text.ends_with("開"),"switch does not turn on")
	chip.pressed.emit()
	expect(not Library.dribble() and chip.text.ends_with("關"),"switch does not turn off")
	home.queue_free()
	await process_frame
	game = MatchScene.instantiate()
	game.size = 11
	game.seconds = 60
	game.replay_dir = ""
	root.add_child(game)
	var plain := await watch(3,20)
	expect(plain.reason=="absent" and plain.said=="","the usual match mentions the model")
	Library.dribbling = 1
	key(KEY_F3)
	var seen := await watch(3,420)
	expect(seen.on,"model is off: "+seen.reason)
	expect(seen.asked>0 and seen.led>0,"red is never led")
	expect(seen.blue==0,"a blue player was led")
	expect(seen.said.contains("紅"),"decision not shown: "+seen.said)
	key(KEY_F3)
	# Trouble with the file never stops the match.
	var raw := FileAccess.get_file_as_bytes(file)
	raw[raw.size()/2] ^= 1
	var bad := ProjectSettings.globalize_path("user://bad-carry.bin")
	var f := FileAccess.open(bad,FileAccess.WRITE)
	f.store_buffer(raw)
	f.close()
	for path in [bad, bad+".missing"]:
		game.dribble_file = path
		var broken := await watch(3,40)
		expect(not broken.on and broken.led==0 and broken.steps>=40,"no fallback for "+path)
		expect(broken.said.contains("模型檔"),"no reason shown: "+broken.said)
	print("LIVE DRIBBLE asked=",seen.asked," led views=",seen.led," failures=",failures)
	game.stop()
	game.queue_free()
	await process_frame
	quit(int(failures>0))
