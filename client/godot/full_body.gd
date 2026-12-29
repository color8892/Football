extends RefCounted

# Joint packets are sparse (e.g. during a restart or a keeper dive). Index
# them by player so seeking backwards gives the same result as a live replay.
const TECHNIQUES={"drive":"正面甩頭","glance":"側頭變向","flick":"蹭球","back":"回頭頂球","dive":"魚躍頭球"}
const PATCHES={"center":"前額中央","high":"前額上緣","low":"前額下緣","left":"左額","right":"右額",
	"forehead":"額頭","temple":"側頭","crown":"頭頂","back":"後腦"}
var tracks:Array[Dictionary]=[]
var transfers:Array[Dictionary]=[]

func _init(data:Dictionary,cuts:Dictionary):
	if not data.get("options",{}).get("full_physics",false):
		return
	for i in int(data.pitch.n)*2:
		tracks.append({})
		transfers.append({})
	for f in data.frames.size():
		# Blend from the recorded stride into a physical step over six
		# frames. A pinned contact always takes priority over this blend.
		for drive in data.frames[f].get("drives",[]):
			if drive.state not in ["step","fall","brace","rise"]:
				continue
			var track:Dictionary=transfers[int(drive.player)]
			track[f]=1.
			for direction in [-1,1]:
				for k in range(1,6):
					var g:int=f+direction*k
					if g<0 or g>=data.frames.size() or cuts.has(g+int(direction<0)):
						break
					track[g]=maxf(track.get(g,0.),1.-smoothstep(0.,6.,k))
		for packet in data.frames[f].get("skeletons",[]):
			var i:=int(packet.player)
			if packet.points.size()!=16 or i%int(data.pitch.n)==0:
				continue
			var joints:=PackedVector3Array()
			for p in packet.points:
				joints.append(Vector3(p[0],p[1],p[2]))
			tracks[i][f]=joints

func transfer(i:int,f:int,u:float)->float:
	return lerpf(transfers[i].get(f,0.),transfers[i].get(f+1,0.),u)

func sample(i:int,f:int,u:float)->PackedVector3Array:
	if tracks.is_empty():
		return PackedVector3Array()
	var a:PackedVector3Array=tracks[i].get(f,PackedVector3Array())
	if u<=0.:
		return a
	var b:PackedVector3Array=tracks[i].get(f+1,PackedVector3Array())
	if a.is_empty() or b.is_empty():
		return a if b.is_empty() else b
	var out:=PackedVector3Array()
	for k in 16:
		out.append(a[k].lerp(b[k],u))
	return out

# Approach a missing sample continuously without dragging old world-space
# joints along with a new player. Never call with an empty track list.
func influence(i:int,f:int,u:float,drive:Vector3)->float:
	var blend:=lerpf(float(tracks[i].has(f)),float(tracks[i].has(f+1)),u)
	return blend*lerpf(0.34,0.92,maxf(drive.x,drive.y))

# Construct the pole relative to the measured shoulder/wrist or hip/boot.
# The solver reconstructs limb lengths on the rendered player's proportions.
static func pole(rest:Vector3,joints:PackedVector3Array,start:int,w:float)->Vector3:
	var offset:=joints[start+1]-(joints[start]+joints[start+2])*0.5
	return rest.lerp(offset.normalized(),w*smoothstep(0.02,0.14,offset.length()))

# Rotate a two-link joint about the axis between its anchored ends. This
# enforces pitch clearance while keeping both link lengths unchanged.
static func above_pitch(point:Vector3,a:Vector3,b:Vector3,limit:float)->Vector3:
	if point.y>=limit:
		return point
	var axis:=(b-a).normalized()
	var mid:=(a+b)*0.5
	var up_plane:=Vector3.UP.slide(axis)
	if up_plane.length_squared()<0.000001:
		return point
	var reach:=point.distance_to(mid)
	var height:=clampf((limit-mid.y)/up_plane.length(),-reach,reach)
	var plane_side:=axis.cross(up_plane).normalized()
	if plane_side.dot(point-mid)<0.:
		plane_side=-plane_side
	return mid+up_plane.normalized()*height+plane_side*sqrt(maxf(0.,reach*reach-height*height))

static func patch(strike:Dictionary)->String:
	return PATCHES.get(strike.get("patch",strike.zone),"頭部")

func _offer(plan,best:Dictionary,kind:String,label:String,i:int,t:float,score:float,other=null):
	if best.has(kind) and best[kind].score>=score:
		return
	var f:=floori(t)
	if f<0 or ceili(t)>=plan.frames.size() or (t>f and plan.cuts.has(f+1)):
		return
	var first:=maxi(0,f-24)
	var last:=mini(plan.frames.size()-1,f+(42 if kind=="fall" else 23))
	for k in range(first+1,last+1):
		if plan.cuts.has(k):
			if k<=f:
				first=k
			else:
				last=k-1
				break
	if last<=first:
		return
	var face:Vector3=plan.vec(plan.frames[f].players[i].face)
	var view:=face.rotated(Vector3.UP,1.15)
	if other!=null:
		var pair:Vector3=plan.vec(plan.frames[f].players[int(other)].points[2])-plan.vec(plan.frames[f].players[i].points[2])
		if pair.length_squared()>0.01:
			view=Vector3.UP.cross(pair).normalized()
			if view.dot(face)<0.:
				view=-view
	var move:={"first":first,"at":t,"last":last,"clip":label,"full":kind,"view":view,"partner":other}
	best[kind]={"player":i,"score":score,"move":move}

func gallery(plan,contacts:Array)->Array:
	var best:={}
	if tracks.is_empty():
		return []
	for i in plan.live.tracks.size():
		for f in plan.live.tracks[i]:
			if not tracks[i].has(f):
				continue
			var s:Dictionary=plan.live.tracks[i][f]
			var other=s.opponent
			if other!=null and int(other)/plan.count==i/plan.count:
				other=null
			if s.state=="air":
				var height:float=tracks[i][f][3].y
				_offer(plan,best,"jump","起跳爭頂",i,f,height+float(other!=null),other)
			elif s.state=="brace":
				var roll:bool=s.get("roll",false)
				_offer(plan,best,"fall","側滾起身" if roll else "撐地起身",i,f,s.compression_m+float(roll))
			elif other!=null:
				_offer(plan,best,"duel","身體對抗",i,f,-s.margin_m,other)
	var last_header:Dictionary={}
	var saves:={"catch":"接住頭球","parry":"撲出頭球","punch":"擊出頭球"}
	for hit in contacts:
		if not last_header.is_empty() and saves.has(hit.action) and hit.tick-last_header.tick<=180:
			var keeper:=int(hit.player)
			var striker:=int(last_header.player)
			if keeper/plan.count!=striker/plan.count:
				_offer(plan,best,"save",saves[hit.action],keeper,plan.impact_frame(hit),plan.vec(hit.before).length())
		last_header={}
		if hit.action!="header" or not hit.has("heading"):
			continue
		last_header=hit
		var heading:Dictionary=hit.heading
		var name:String=TECHNIQUES.get(heading.get("technique",""),"頭球")
		var speed:float=plan.vec(hit.after).length()
		var label:="%s · %s   %.1f m/s"%[name,patch(heading),speed]
		_offer(plan,best,"header",label,int(hit.player),plan.impact_frame(hit),speed)
	return best.values()
