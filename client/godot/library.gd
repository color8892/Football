extends RefCounted

# The matches on this computer: what they are called, how they went, and which
# have been watched. Replays are large, so only their beginning is read, once.

const UI=preload("res://ui.gd")
const BOOK="user://library.json"
static var chosen:=""
static var book:Dictionary={}
# The set of aerial reads for live play. Below zero: as given on the command line.
const AERIAL:=317
static var picked:=-1

static func aerial()->int:
	if picked>=0:
		return picked
	for flag in OS.get_cmdline_user_args():
		if flag=="--aerial-ai":
			return AERIAL
		if flag.begins_with("--aerial-ai="):
			return flag.get_slice("=",1).to_int()
	return 0

# Defenders turn to a cross before they jump, both teams (A204).
static var squared:=-1

static func square_up()->bool:
	if squared>=0:
		return squared>0
	return OS.get_cmdline_user_args().has("--square-up")

# The trained winger and runner, packed by training/export_pair.py (A202).
const PAIR:="target/a202/pair.bin"
static var paired:=-1

static func pair_file()->String:
	for flag in OS.get_cmdline_user_args():
		if flag.begins_with("--pair="):
			return flag.get_slice("=",1)
	return root().path_join(PAIR)

static func pair()->bool:
	if paired>=0:
		return paired>0
	for flag in OS.get_cmdline_user_args():
		if flag=="--pair" or flag.begins_with("--pair="):
			return true
	return false

# The trained carrier, packed by training/export_carrier.py (A205).
const DRIBBLE:="target/a205/carry.bin"
static var dribbling:=-1

static func dribble_file()->String:
	for flag in OS.get_cmdline_user_args():
		if flag.begins_with("--dribble="):
			return flag.get_slice("=",1)
	return root().path_join(DRIBBLE)

static func dribble()->bool:
	if dribbling>=0:
		return dribbling>0
	for flag in OS.get_cmdline_user_args():
		if flag=="--dribble" or flag.begins_with("--dribble="):
			return true
	return false

# A program built by cargo. Windows adds .exe.
static func program(name:String)->String:
	return root().path_join("target/release").path_join(name+(".exe" if OS.has_feature("windows") else ""))

static func root()->String:
	return ProjectSettings.globalize_path("res://").path_join("../..").simplify_path()

static func load_book():
	if book.is_empty():
		var raw=JSON.parse_string(FileAccess.get_file_as_string(BOOK)) if FileAccess.file_exists(BOOK) else null
		book=raw if raw is Dictionary else {}

static func save_book():
	var f:=FileAccess.open(BOOK,FileAccess.WRITE)
	if f!=null:
		f.store_string(JSON.stringify(book))

# Everything before the frames, which come last in the file.
static func beginning(path:String):
	var f:=FileAccess.open(path,FileAccess.READ)
	if f==null:
		return null
	var raw:=PackedByteArray()
	while not f.eof_reached() and raw.size()<40_000_000:
		var before:=maxi(0,raw.size()-20)
		raw.append_array(f.get_buffer(1_000_000))
		if raw.size()<40 or raw[0]!=0x7b:
			return null
		var at:=raw.slice(before).get_string_from_ascii().find(',"frames":')
		if at>=0:
			var head=JSON.parse_string(raw.slice(0,before+at).get_string_from_utf8()+"}")
			return head if head is Dictionary and head.has_all(["options","pitch","outcome"]) else null
	return null

static func describe(path:String):
	var head=beginning(path)
	if head==null:
		return null
	var o:Dictionary=head.outcome
	var events:Array=o.events
	var corners:bool=events.size()>1 and events[1].kind=="corner" and events[1].tick<=1
	var solo:=events.any(func(e): return e.kind=="solo")
	var drill:=solo or events.any(func(e): return e.kind=="drill")
	var file:=path.get_file().get_basename()
	var duo:=false
	if solo and head.has("start"):
		duo=str(head.start).ends_with("duo")
	var ai:bool=head.has("title") or file.split("-").has("ai")
	var goals:=events.filter(func(e): return e.kind=="goal")
	var title:String=head.get("title","")
	if title=="":
		title="%s vs %s"%["AI" if ai else UI.STYLES[head.options.blue],UI.STYLES[head.options.red]]
	if file.begins_with("live-"):
		title="即時對戰 · 藍隊 vs "+UI.STYLES[head.options.red]
	if corners:
		title="角球練習：%s"%title
	if drill and file.begins_with("live-"):
		var flank := "右路" if events[0].ball[0]>0 else "左路"
		title="傳中練習 · "+flank
	elif drill:
		title=("2 對 1 練習：%s" if duo else "單刀練習：%s" if solo else "頭球練習：%s")%title
	return {"title":title,"score":o.score,"seconds":head.options.seconds,"n":head.pitch.n,"ai":ai,"corners":corners,"drill":drill,
		"headed":goals.filter(func(e): return int(e.get("points",1))==2).size(),"goals":goals.size(),
		"shots":o.shots}

# Newest first.
static func list()->Array:
	load_book()
	var out:=[]
	var base:=root()
	var fresh:=false
	for dir in [base.path_join("target"),base.path_join("target/played"),ProjectSettings.globalize_path("res://")]:
		if not DirAccess.dir_exists_absolute(dir):
			continue
		for file in DirAccess.get_files_at(dir):
			if not file.ends_with(".json") or dir.ends_with("godot") and not file.begins_with("match-"):
				continue
			var path:String=dir.path_join(file).simplify_path()
			var time:=FileAccess.get_modified_time(path)
			var had:Dictionary=book.get(path,{})
			if had.get("time",0)!=time:
				var item=describe(path)
				had={"time":time,"match":item}
				book[path]=had
				fresh=true
			if had.match!=null:
				out.append(had.match.merged({"path":path,"time":time,"seen":had.get("seen",0.)}))
	out.sort_custom(func(a,b): return a.time>b.time)
	if fresh:
		save_book()
	return out

static func title(path:String)->String:
	load_book()
	var had:Dictionary=book.get(path,{})
	return had.match.title if had.get("match")!=null else path.get_file().get_basename()

# How far somebody watched, from 0 to 1.
static func watched(path:String,part:float):
	load_book()
	if book.has(path):
		book[path].seen=part
		save_book()

static func seen(path:String)->float:
	load_book()
	return book.get(path,{}).get("seen",0.)

static func picture(path:String)->String:
	return "user://thumbs/%s-%d.jpg"%[path.md5_text(),FileAccess.get_modified_time(path)]

static func ago(time:int)->String:
	var s:=maxi(0,int(Time.get_unix_time_from_system())-time)
	for step in [[86400*30,"個月"],[86400,"天"],[3600,"小時"],[60,"分鐘"]]:
		if s>=step[0]:
			return "%d %s前"%[s/step[0],step[1]]
	return "剛剛"
