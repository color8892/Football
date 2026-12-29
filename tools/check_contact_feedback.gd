extends SceneTree

# Use recorded host samples so that turn-around and release timestamps
# agree between the live HUD and the frame-indexed replay view.
const Hud = preload("res://live_hud.gd")
const BoxView = preload("res://box_view.gd")
var errors := 0

func check(ok: bool, message: String):
	if not ok:
		errors += 1
		push_error(message)

func _initialize():
	run.call_deferred()

func run():
	var args := OS.get_cmdline_user_args()
	var results: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(args[0]))
	var hd := Hud.new()
	root.add_child(hd)
	hd.practice("right")
	var hit: Dictionary = results.punch.glove
	var reads: Array = results.punch.pursuits
	var state := {"pitch":{"n":11}, "contacts":[hit]}
	hd._feedback(state, int(hit.tick))
	check(hd.contact_strip.visible and hd.touch_labels[0].text.contains("擊出"),"missing glove")
	check(hd.speed_labels[0].text.contains("km/h"),"wrong speed unit")
	state.contacts = []
	var display := BoxView.new()
	display.setup({"outcome":{"pursuits":reads,"contacts":[hit],"events":[]}})
	for j in 2:
		var row: Dictionary = reads[j]
		state.pursuits = [row]
		hd._feedback(state, int(row.tick))
		check(hd.drill_text.text.contains("108 ms"),"first reaction lost")
		check(hd.drill_text.text.contains("158 ms") == (j==1),"early or absent second runner")
		display.seek(row.tick/4.)
		check(display.current.runs == row.runners,"wrong pursuit snapshot")
	display.seek(reads[0].tick/4.)
	check(display.current.runs[1] == null,"future runner after rewind")
	display.free()
	hd.practice("left")
	check(hd.touches.is_empty() and not hd.contact_strip.visible,"stale attempt")
	var game: Dictionary = JSON.parse_string(FileAccess.get_file_as_string(args[1]))
	state.pursuits = []
	for c in game.outcome.contacts:
		state.contacts = [c]
		hd._feedback(state, int(c.tick))
		if c.tick==results.duels[0].reply_tick:
			check(hd.touches.size()==3 and hd.touch_labels[0].text.contains("傳中"),"missing service")
			check(hd.touch_labels[1].text.contains("藍 11") and hd.touch_labels[2].text.contains("紅 4"),"header sequence")
			break
	state.contacts = []
	hd._feedback(state, 1000)
	check(not hd.contact_strip.visible,"contact history not retired")
	print("A123 HUD and replay errors=",errors)
	hd.queue_free()
	await process_frame
	quit(int(errors!=0))
