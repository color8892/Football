extends RefCounted

# Chooses a captured clip for everything that happens in a match. Each move is
# tied to a real event: its key frame falls on the tick of the touch or call.
# The plan depends only on the replay, so seeking and stepping stay exact.

const Recovery=preload("res://recovery_step.gd")
const Language=preload("res://body_language.gd")
const DuelPose=preload("res://duel_pose.gd")
const BodyIK=preload("res://whole_body.gd")
const Chain=preload("res://kinetic_chain.gd")
const FootLock=preload("res://foot_lock.gd")
const Warp=preload("res://motion_warp.gd")
const Diving=preload("res://diving_header.gd")
const Pressure=preload("res://pressure.gd")
const Aerial=preload("res://aerial.gd")
const STRIKES=["catch","punch","parry","header","chest","cross","shot","long","pass","through","cutback","one_two"]
const BOOTS=(1<<3)|(1<<4)
# clip: [key moment, first second, last second, striking leg (0 left, 1 right)]
const KEYS = {
	"jump":[Aerial.TOP,0.34,1.71,-1],
	"kick soccerball":[0.28,0.0,0.57,0], "kick soccerball (2)":[0.25,0.0,0.50,1],
	"strike foward jog":[0.47,0.0,1.25,1], "soccer penalty kick":[0.75,0.0,1.40,1],
	"scissor kick":[0.82,0.15,2.70,1],
	"goalkeeper placing ball":[2.40,0.0,3.45,1], "goalkeeper placing ball (2)":[5.87,0.2,7.70,1],
	"goalkeeper drop kick":[2.15,0.3,3.70,1],
	"throw in":[1.42,0.0,2.60,-1], "goalkeeper overhand throw":[1.55,0.2,2.75,-1],
	"goalkeeper pass":[1.25,0.2,3.00,-1],
	"goalkeeper scoop":[0.86,0.2,2.50,-1], "goalkeeper catch":[0.90,0.2,2.00,-1],
	"goalkeeper catch (2)":[0.38,0.0,1.20,-1], "goalkeeper catch (3)":[1.55,0.7,2.60,-1],
	"goalkeeper catch (4)":[0.84,0.2,2.60,-1],
	"goalkeeper body block":[0.87,0.3,2.55,-1], "goalkeeper body block (2)":[0.75,0.2,2.40,-1],
	"goalkeeper body block (3)":[0.90,0.3,3.30,-1],
	"goalkeeper diving save":[1.05,0.4,3.30,-1], "goalkeeper diving save (2)":[0.95,0.3,3.15,-1],
	"goalkeeper miss":[0.70,0.15,2.90,-1],
	"goalkeeper directing":[0.57,0.0,7.10,-1], "goalkeeper directing (2)":[3.05,0.0,7.60,-1],
	"soccer tackle":[0.75,0.25,2.70,1], "soccer tackle (2)":[0.22,0.0,1.75,1],
	"soccer tackle (3)":[0.50,0.1,2.25,1],
	"soccer trip":[0.20,0.15,1.58,-1], "fallen idle":[0.0,0.0,1.45,-1], "standing up":[0.0,0.0,1.63,-1],
	"header soccerball":[0.91,0.35,1.60,-1], "header soccerball (2)":[1.25,0.30,1.90,-1],
	"kneeing soccerball":[0.50,0.10,0.86,0], "kneeing soccerball (2)":[0.28,0.0,0.62,1],
	"stall soccerball":[2.68,2.20,3.20,0], "stall soccerball (2)":[1.58,1.10,2.10,1],
	"stall soccerball (3)":[1.78,1.30,2.25,0], "stall soccerball (4)":[1.28,0.80,1.80,1],
	"kick up soccerball":[0.63,0.30,1.20,0], "receive soccerball":[0.55,0.15,1.60,0],
	"transition":[0.30,0.0,0.76,-1],
	# Optional, from captured.bin: see tools/bake_capture.gd.
	"captured cross":[1.62,0.95,2.40,1], "captured shot":[0.55,0.0,1.33,1],
}
# Both legs, hips and trunk follow the clip. Otherwise the feet stay on the
# physics stride and only the striking leg and the upper body follow it.
const WHOLE = ["scissor kick","goalkeeper placing ball","goalkeeper placing ball (2)","goalkeeper drop kick",
	"throw in","goalkeeper overhand throw","goalkeeper pass","goalkeeper scoop","goalkeeper catch",
	"goalkeeper catch (2)","goalkeeper catch (3)","goalkeeper catch (4)","goalkeeper body block",
	"goalkeeper body block (2)","goalkeeper body block (3)","goalkeeper diving save","goalkeeper diving save (2)",
	"goalkeeper miss","goalkeeper directing","goalkeeper directing (2)","soccer tackle","soccer tackle (2)",
	"soccer tackle (3)","soccer trip","fallen idle","standing up","transition"]
const PARTS = ["head","chest","hip","left_boot","right_boot","left_glove","right_glove"]
# Clip played for each direction of travel, in eighths of a turn to the left.
const WAYS = ["jog forward","jog forward diagonal (2)","jog strafe left","jog backward diagonal (2)",
	"jog backward","jog backward diagonal","jog strafe right","jog forward diagonal"]
const HZ = 30.0

var library:Dictionary
var count:int
var frames:Array
var moves:Array=[]
var gaits:Array=[]
var cuts:Dictionary
var used:Dictionary={}
var offsets:Dictionary={}
# Hands holding the ball: [player, first frame, release frame].
var carried:Array=[]
# Every contact of a player: frame to bitset of body parts.
var pins:Array=[]
const Live=preload("res://live_body.gd")
var live:Live
const Full=preload("res://full_body.gd")
var full:Full
const FlightSupport=preload("res://flight_support.gd")
var support:FlightSupport
# Recorded running matched to this replay, or null.
var recorded:
	set(value):
		recorded=value
		if not recovery.is_empty():
			prepare_stride()
var foot_lock:Array=[]
var foot_approach:Array=[]
var warps:Array=[]
var pressure:Array
var recovery:Array=[]
var air_landings:Array=[]
var duels:Array
var motion:Array
var chains:Array=[]
# Collisions between two 30 Hz samples. A straight line between those
# samples can miss the ball's change of direction by a whole ball radius.
var impacts:Dictionary={}

static func vec(a:Array)->Vector3:
	return Vector3(a[0],a[1],a[2])

static func restarts_at(data:Dictionary)->Dictionary:
	var breaks:={}
	for e in data.outcome.events:
		if e.kind not in ["kickoff","halftime","goal_kick","corner","throw","penalty","offside","free_kick","throw_in","indirect","drop","drill","solo"]:
			continue
		var f:=ceili(e.tick/4.)
		breaks[f]=true
		# Training can reposition the players just after a sampled tick.
		if e.kind in ["drill","solo"] and int(e.tick)%4==0 and f+1<data.frames.size():
			for i in data.frames[f].players.size():
				var diff:=vec(data.frames[f+1].players[i].points[2])-vec(data.frames[f].players[i].points[2])
				if Vector2(diff.x,diff.z).length()>2.:
					breaks[f+1]=true
					break
	return breaks

static func impact_frame(c:Dictionary)->float:
	# The contact tick labels the end of a 120 Hz integration step.
	return (c.tick-1.+c.get("fraction",1.))/4.

# Pass through the contact centre on both paths, including on slow replays.
# The ball and the striking body part can change velocity within one frame.
func marker_at(a:Vector3,b:Vector3,frame:int,u:float,id:=-1,part:=-1)->Vector3:
	var start:=0.
	for hit in impacts[frame]:
		if id>=0 and (hit.id!=id or hit.part!=part):
			continue
		var point:Vector3=hit.ball if id<0 else hit.center
		if u<=hit.t:
			return a.lerp(point,(u-start)/(hit.t-start))
		start=hit.t
		a=point
	return a.lerp(b,(u-start)/(1.-start))

func ball_at(frame:int,u:float)->Vector3:
	var a:=vec(frames[frame].ball)
	if u<=0. or frame+1>=frames.size() or cuts.has(frame+1):
		return a
	var b:=vec(frames[frame+1].ball)
	return marker_at(a,b,frame,u) if impacts.has(frame) else a.lerp(b,u)

func _init(data:Dictionary,bank:Dictionary,breaks:Dictionary,poses=null):
	live=Live.new(data)
	full=Full.new(data,breaks)
	recorded=poses
	library=bank
	frames=data.frames
	cuts=breaks
	count=int(data.pitch.n)
	for i in count*2:
		moves.append([])
		pins.append({})
	for c in data.outcome.contacts:
		var id:=int(c.player)
		var part:=PARTS.find(c.part)
		if part<0:
			continue
		var at:=impact_frame(c)
		var f:=floori(at)
		# Protect both samples around the collision as well as the original
		# replay marker. On a frame boundary they can be different.
		for key in [f,int(c.tick/4)]:
			pins[id][key]=pins[id].get(key,0) | (1<<part)
		if (live.enabled or c.action in STRIKES or part in [3,4]) and at>f and f>=0:
			if not impacts.has(f):
				impacts[f]=[]
			impacts[f].append({"t":at-f,"ball":vec(c.ball),"center":vec(c.center),"id":id,"part":part})
	if data.get("options",{}).get("realistic_physics",false) and live.enabled and not full.tracks.is_empty():
		support=FlightSupport.new(self)
	pressure=Pressure.build(self)
	stride_offsets()
	events(data.outcome)
	foot_approach=FootLock.approach(self,data.outcome.contacts)
	preload("res://neck_tracking.gd").prepare(self,data.outcome.contacts)
	for i in count*2:
		gaits.append(gait(i))
	motion=Language.build(self,data.outcome.events)
	duels=DuelPose.build(self)
	if live.enabled:
		for i in motion.size():
			air_landings.append({})
	else:
		air_landings=Aerial.Landing.build(self)
	warps=Warp.build(self,data.outcome.contacts)
	prepare_stride()

func prepare_stride():
	chains.clear()
	for i in motion.size():
		var chain:=Chain.new()
		if i%count!=0:
			chain.prepare(self,i,motion[i].height,motion[i].mass)
		chains.append(chain)
	recovery=Recovery.build(self)
	foot_lock=FootLock.build(self)

# Phase at which the left foot is furthest along the direction of travel, so
# that arms and knees swing with the feet the physics has put down.
func stride_offsets():
	for k in WAYS.size()+3:
		var clip:String=(WAYS+["run","goalkeeper sidestep","goalkeeper sidestep (2)"])[k]
		var way:Vector3=Vector3.BACK.rotated(Vector3.UP,TAU/8*k) if k<8 else [Vector3.BACK,Vector3.RIGHT,Vector3.LEFT][k-8]
		var best:=-INF
		var shots:Array=library[clip].samples
		for i in shots.size():
			var reach:float=(shots[i][13]-shots[i][17]).dot(way)
			if reach>best:
				best=reach
				offsets[clip]=float(i)/(shots.size()-1)

func gait(i:int)->Array:
	var out:=[]
	var travel:=0.0
	var smooth:=Vector3.ZERO
	for f in frames.size():
		var p:=vec(frames[f].players[i].points[2])
		var step:=Vector3.ZERO
		if f>0 and not cuts.has(f):
			step=(p-vec(frames[f-1].players[i].points[2]))*Vector3(1,0,1)
		else:
			travel=0.0
			smooth=Vector3.ZERO
		travel+=step.length()
		smooth=smooth.lerp(step*HZ,0.25)
		var face:=vec(frames[f].players[i].face)
		# Newer replays say where in its stride a player is. The factor turns
		# strides into the metres of the older, fixed step.
		if frames[f].has("strides"):
			travel=frames[f].strides[i]*TAU/3.8
		out.append([travel,smooth.length(),face.signed_angle_to(smooth,Vector3.UP) if smooth.length()>0.2 else 0.0])
	return out

func add(player:int,clip:String,tick:float,options:={})->bool:
	var key:Array=KEYS[clip]
	var rate:float=options.get("rate",1.0)
	var at:=tick/4.0
	var first:float=at-(key[0]-options.get("start",key[1]))*HZ/rate
	var last:float=at+(options.get("end",key[2])-key[0])*HZ/rate
	# Players are moved at a restart. A move never spans that jump.
	for c in range(maxi(0,int(at)),maxi(0,int(first))-1,-1):
		if cuts.has(c):
			first=maxf(first,c)
			break
	for c in range(ceili(at)+1,mini(frames.size()-1,ceili(last))+1):
		if cuts.has(c):
			last=minf(last,c-1)
			break
	last=minf(last,frames.size()-1)
	first=maxf(first,0)
	for other in moves[player]:
		if other.first<last and first<other.last:
			if other.at>at:
				last=minf(last,other.first)
			else:
				first=maxf(first,other.last)
	if last-first<6 or at<first-0.01 or at>last:
		return false
	var move:={"clip":clip,"at":at,"key":key[0],"rate":rate,"first":first,"last":last,
		"leg":key[3],"mirror":options.get("mirror",false),"whole":WHOLE.has(clip),
		"part":options.get("part",-1),"touch":options.get("touch",Vector3.INF),"shift":Vector3.ZERO,
		"sink":0.0,"yaw":options.get("yaw",0.0)}
	if move.mirror and move.leg>=0:
		move.leg=1-move.leg
	if options.get("dive",false):
		move.shift=dive_shift(player,move)
	if clip in ["goalkeeper catch (3)","goalkeeper catch (4)"]:
		# Jump only as high as the ball is.
		var shot:=key_pose(move)
		move.sink=maxf(0.,(shot[7].y+shot[10].y)*0.47-move.touch.y)
	moves[player].append(move)
	used[clip]=used.get(clip,0)+1
	return true

func key_pose(move:Dictionary)->PackedVector3Array:
	var shots:Array=library[move.clip].samples
	return shots[int(move.key/library[move.clip].duration*(shots.size()-1))]

# A full stretch moves the body to the ball, not only the hands.
func dive_shift(player:int,move:Dictionary)->Vector3:
	var p:Dictionary=frames[mini(int(move.at),frames.size()-1)].players[player]
	var shot:=key_pose(move)
	var face:=vec(p.face)
	var turned:=Basis(Vector3.UP.cross(face),Vector3.UP,face)
	var hands:=vec(p.points[2])*Vector3(1,0,1)+turned*((shot[7]+shot[10])*0.5*0.94)
	return ((move.touch-hands)*Vector3(1,0,1)).limit_length(1.5)

func speed(player:int,tick:float)->float:
	var f:=clampi(int(tick/4),3,frames.size()-1)
	for c in range(f-2,f+1):
		if cuts.has(c):
			return 0.0
	return (vec(frames[f].players[player].points[2])-vec(frames[f-3].players[player].points[2])).length()*HZ/3

func boot(part:String)->int:
	return 0 if part=="left_boot" else 1

func events(outcome:Dictionary):
	var list:Array=outcome.events
	var touches:={}
	for c in outcome.contacts:
		touches["%d/%d"%[c.tick,c.player]]=c
	Diving.reserve(self,outcome.contacts)
	# Falls, saves and shots first. Later groups only fill the time left.
	fouls()
	penalties(list,outcome.contacts)
	goals(list)
	saves(outcome.contacts)
	restarts(list)
	strikes(list,touches,true)
	tackles(list,touches)
	control(outcome.contacts,true)
	strikes(list,touches,false)
	control(outcome.contacts,false)
	for i in moves.size():
		for m in moves[i]:
			if m.get("leg",-1)<0:
				continue
			var hit=touches.get("%d/%d"%[roundi(m.at*4.),i])
			if hit!=null and PARTS.find(hit.part)==m.part:
				BodyIK.prepare(self,i,m,hit)
	Aerial.plan_jumps(self)
	waiting(list)
	settle()
	holding()

# The keeper carries a caught ball until it is played or a whistle goes.
func holding():
	for team in 2:
		var i:=team*count
		var from:=-1
		for f in frames.size():
			var o=frames[f].owner
			var has:bool=o!=null and int(o)==i and frames[f].ball[1]>0.3
			if has and from<0:
				from=f
			elif not has and from>=0:
				carried.append([i,from,f-0.5])
				from=-1
		if from>=0:
			carried.append([i,from,frames.size()])

# How much a keeper watches the ball with ready hands. 1 follows the physics
# hands exactly, 0 leaves the arms to the clip.
func alert(player:int,cursor:float)->float:
	var f:=mini(int(cursor),frames.size()-1)
	var o=frames[f].owner
	if o!=null and int(o)==player:
		return 1.0
	return 1.0-smoothstep(13.,19.,vec(frames[f].ball).distance_to(vec(frames[f].players[player].points[2])))

func fouls():
	for f in range(1,frames.size()):
		for i in count*2:
			if frames[f].players[i].phase=="down" and frames[f-1].players[i].phase!="down":
				# Trip, a moment on the ground, then back up before the restart.
				if not add(i,"soccer trip",f*4+4,{"rate":1.15}):
					continue
				var first:int=moves[i].size()-1
				var turn:=heading("soccer trip",1.58)-heading("fallen idle",0.)
				add(i,"fallen idle",moves[i].back().last*4.,{"end":0.60,"yaw":turn})
				add(i,"standing up",moves[i].back().last*4.,{"rate":1.2,"yaw":turn+heading("fallen idle",0.6)-heading("standing up",0.)})

				# A single physical trajectory spans the three clips. Never
				# continue an interrupted get-up through a restart.
				var trip:Dictionary=moves[i][first]
				var fall:={"first":trip.first,"at":f,"last":trip.last,"rest":trip.last,"rise":trip.last}
				for k in range(first,moves[i].size()):
					var segment:Dictionary=moves[i][k]
					if segment.first>fall.last+0.001:
						break
					fall.last=segment.last
					if segment.clip=="fallen idle":
						fall.rise=segment.last
					segment.fall=fall

# Direction in which a body on the ground is lying, feet to head.
func heading(clip:String,time:float)->float:
	var shots:Array=library[clip].samples
	var body:PackedVector3Array=shots[mini(int(time/library[clip].duration*(shots.size()-1)),shots.size()-1)]
	var along:=body[2]-body[0]
	return atan2(along.x,along.z)

# The keeper picks a side and goes, also when the ball goes elsewhere.
func penalties(list:Array,contacts:Array):
	for k in list.size()-1:
		if list[k].kind!="penalty" or list[k+1].kind!="shot":
			continue
		var i:=(1-int(list[k].team))*count
		var tick:float=list[k+1].tick
		var saved:=contacts.any(func(c): return int(c.player)==i and c.tick>=tick and c.tick<tick+100)
		var f:=int(tick/4)
		if saved or f+14>=frames.size():
			continue
		var a:=vec(frames[f].players[i].points[2])
		var b:=vec(frames[f+12].players[i].points[2])
		var way:=signf(b.x-a.x)
		if absf(b.x-a.x)<0.35:
			continue
		var left:bool=(b-a).dot(Vector3.UP.cross(vec(frames[f].players[i].face)))>0
		add(i,"goalkeeper diving save" if left else "goalkeeper diving save (2)",tick+58,
			{"dive":true,"touch":b+Vector3(way*2.4,0.,0.)})

func goals(list:Array):
	for e in list:
		if e.kind=="goal":
			add((1-int(e.team))*count,"goalkeeper miss",e.tick)

func saves(contacts:Array):
	for c in contacts:
		if not c.action in ["catch","parry","punch"]:
			continue
		var i:=int(c.player)
		var p:Dictionary=frames[mini(int(c.tick/4),frames.size()-1)].players[i]
		var gap:=vec(c.ball)-vec(p.points[2])
		var left:float=gap.dot(Vector3.UP.cross(vec(p.face)))
		var y:float=c.ball[1]
		var spec:={"part":PARTS.find(c.part),"touch":vec(c.ball)}
		var clip:=""
		var ahead:=gap.dot(vec(p.face))
		if absf(left)>0.48 or c.action=="catch" and y<0.3 and ahead>0.55:
			# Full stretch, also down at the feet of a carrier.
			clip="goalkeeper diving save" if left>0 else "goalkeeper diving save (2)"
			spec.dive=true
		elif c.action=="catch":
			if y<0.55:
				clip="goalkeeper scoop"
			elif y<1.02:
				clip="goalkeeper catch"
			elif y<1.45:
				clip="goalkeeper catch (2)"
			else:
				clip="goalkeeper catch (3)" if speed(i,c.tick)>0.35 else "goalkeeper catch (4)"
		elif y>1.45:
			clip="goalkeeper catch (4)"
		elif absf(left)<0.09:
			clip="goalkeeper body block (3)"
		else:
			# Two ways of going down, each captured for one side only.
			var second:bool=int(c.tick)%2==1
			clip="goalkeeper body block (2)" if second else "goalkeeper body block"
			spec.mirror=(left>0)==second
		if add(i,clip,c.tick,spec) and c.action in ["catch","punch"] and y>1.6:
			preload("res://keeper_air.gd").prepare(self,i,c,moves[i].back(),contacts)

func restarts(list:Array):
	for k in list.size()-1:
		var e:Dictionary=list[k]
		if not e.kind in ["throw","corner","goal_kick","free_kick","penalty","offside","indirect","drop"]:
			continue
		var kick:Dictionary=list[k+1]
		if kick.player==null or kick.player!=e.player:
			continue
		var i:=int(e.player)
		var length:=INF
		if kick.target!=null and int(kick.tick/4)<frames.size():
			length=vec(kick.ball).distance_to(vec(frames[int(kick.tick/4)].players[int(kick.target)].points[2]))
		if e.kind=="throw":
			if add(i,"throw in",kick.tick):
				carried.append([i,ceili(e.tick/4.0),kick.tick/4.0])
		elif e.kind=="goal_kick":
			# A short one is rolled out of the hand, a long one takes a run-up.
			add(i,"goalkeeper placing ball" if length<24 else "goalkeeper placing ball (2)",kick.tick)
		else:
			# Out of a run-up, or standing over the ball.
			var clip:="soccer penalty kick" if e.kind in ["corner","penalty"] or length>14 else "kick soccerball (2)"
			add(i,"strike foward jog" if e.kind=="penalty" and speed(i,kick.tick)>1.2 else clip,kick.tick)

func rival(player:int,tick:float)->float:
	var people:Array=frames[mini(int(tick/4),frames.size()-1)].players
	var out:=INF
	for k in range(count,count*2) if player<count else range(count):
		out=minf(out,((vec(people[k].points[2])-vec(people[player].points[2]))*Vector3(1,0,1)).length())
	return out

# A cross from a stand or a slow step, and a shot with a defender on the back.
func filmed(player:int,e:Dictionary,spec:Dictionary)->bool:
	if player%count==0:
		return false
	if e.kind=="shot":
		return library.has("captured shot") and rival(player,e.tick)<1.7 and add(player,"captured shot",e.tick,spec)
	if not library.has("captured cross") or speed(player,e.tick)>2.6:
		return false
	# The clip opens with a trap, 1.25 seconds before the kick. Show it when the
	# player did just that.
	var trap:=0.
	for f in pins[player]:
		var gap:float=e.tick/120.-f/HZ
		if (pins[player][f] & BOOTS)!=0 and gap>1. and gap<1.55:
			trap=gap
	return add(player,"captured cross",e.tick,spec.merged({"start":0.,"rate":1.25/trap}) if trap>0. else spec)

func strikes(list:Array,touches:Dictionary,power:bool):
	var holder:=-1
	for e in list:
		if e.kind=="catch":
			holder=int(e.player)
			continue
		if e.player==null:
			continue
		var i:=int(e.player)
		var hit=touches.get("%d/%d"%[e.tick,i])
		if hit==null:
			# Released from the keeper's hands.
			if i==holder and e.kind in ["pass","through","long","one_two","cross"] and power:
				var clip:="goalkeeper drop kick"
				if e.kind!="long":
					var reach:=INF if e.target==null else vec(e.ball).distance_to(vec(frames[mini(int(e.tick/4),frames.size()-1)].players[int(e.target)].points[2]))
					clip="goalkeeper pass" if reach<17 else "goalkeeper overhand throw"
				add(i,clip,e.tick)
			holder=-1
			continue
		if not hit.part.ends_with("boot") or not e.kind in ["pass","through","cutback","one_two","long","cross","shot","knock"]:
			continue
		var hard:bool=e.kind in ["long","cross","shot"]
		if hard!=power:
			continue
		var side:=boot(hit.part)
		var spec:={"part":3+side,"touch":vec(hit.ball)}
		if hard:
			spec.mirror=side==0
			if hit.ball[1]>0.45:
				add(i,"scissor kick",e.tick,spec)
			elif filmed(i,e,spec):
				pass
			elif speed(i,e.tick)>1.2:
				add(i,"strike foward jog",e.tick,spec)
			else:
				add(i,"soccer penalty kick",e.tick,spec)
		else:
			add(i,"kick soccerball" if side==0 else "kick soccerball (2)",e.tick,spec)

func tackles(list:Array,touches:Dictionary):
	for e in list:
		if e.kind!="tackle":
			continue
		var i:=int(e.player)
		var hit=touches.get("%d/%d"%[e.tick,i])
		if hit==null or not hit.part.ends_with("boot"):
			continue
		var side:=boot(hit.part)
		var pace:=speed(i,e.tick)
		var spec:={"part":3+side,"touch":vec(hit.ball),"mirror":side==0}
		# Go to ground only at speed, and only when the ball gets away. Whoever
		# keeps it stays on the feet.
		if busy(i,e.tick):
			continue
		if pace>3.6:
			add(i,"soccer tackle",e.tick,spec)
		elif pace>2.2:
			add(i,"soccer tackle (2)",e.tick,spec)
		else:
			add(i,"soccer tackle (3)",e.tick,spec)

# Touches the ball again soon: no time to lie on the grass.
func busy(player:int,tick:int)->bool:
	var f:=int(tick/4)
	for k in range(f+8,mini(f+46,frames.size())):
		if cuts.has(k):
			return false
		var o=frames[k].owner
		if o!=null and int(o)==player:
			return true
	return false

func control(contacts:Array,high:bool):
	for c in contacts:
		var i:=int(c.player)
		var y:float=c.ball[1]
		var part:=PARTS.find(c.part)
		var spec:={"part":part,"touch":vec(c.ball)}
		if high and c.action=="header":
			if add(i,"header soccerball (2)" if y>1.95 else "header soccerball",c.tick,spec):
				var m:Dictionary=moves[i].back()
				m.impact=impact_frame(c)
				var face:=vec(frames[int(m.at)].players[i].face)
				var flat:=Vector3(1,0,1)
				m.look_in=clampf(face.signed_angle_to(-vec(c.before)*flat,Vector3.UP),-0.55,0.55)
				m.look_out=clampf(face.signed_angle_to(vec(c.after)*flat,Vector3.UP),-0.62,0.62)
		elif high and c.action in ["chest","thigh"]:
			var p:Dictionary=frames[mini(int(c.tick/4),frames.size()-1)].players[i]
			var left:bool=(vec(c.ball)-vec(p.points[2])).dot(Vector3.UP.cross(vec(p.face)))>0
			var clip:String
			if c.action=="chest":
				# Give with the leg as the ball drops off the chest.
				clip="stall soccerball" if left else "stall soccerball (2)"
			elif y>0.84:
				clip="kneeing soccerball" if left else "kneeing soccerball (2)"
			else:
				clip="stall soccerball (3)" if left else "stall soccerball (4)"
			if add(i,clip,c.tick,spec) and c.action=="chest":
				var m:Dictionary=moves[i].back()
				m.impact=impact_frame(c)
				m.cushion=clampf((vec(c.before)-vec(c.after)).length()/20.,0.2,1.)
		elif not high and c.action=="trap":
			var side:=boot(c.part)
			spec.mirror=side==1
			if y>0.15:
				# A bouncing ball is met with a raised foot.
				add(i,"kick up soccerball",c.tick,spec)
			elif speed(i,c.tick)<1.8:
				add(i,"receive soccerball",c.tick,spec)

# While the ball is dead the keepers organise their team.
func waiting(list:Array):
	for k in list.size()-1:
		var e:Dictionary=list[k]
		if not e.kind in ["throw","corner","goal_kick","free_kick"] or list[k+1].tick-e.tick<400:
			continue
		for team in 2:
			if e.kind=="goal_kick" and team==int(e.team):
				continue
			var own:=team==int(e.team)
			var clip:="goalkeeper directing" if not own else "goalkeeper directing (2)"
			var last:float=KEYS[clip][0]+(list[k+1].tick-e.tick)/120.0-0.3
			if own:
				add(team*count,clip,e.tick+240,{"end":minf(KEYS[clip][2],KEYS[clip][0]-2.0+(list[k+1].tick-e.tick)/120.0)})
			else:
				add(team*count,clip,e.tick+70,{"end":minf(KEYS[clip][2],last)})

# Coming to a stop: shift the weight before standing at ease.
func settle():
	for i in range(1,count*2):
		if i%count==0:
			continue
		var next:=0
		for f in range(12,frames.size()-12,3):
			if f<next or cuts.has(f):
				continue
			if speed(i,f*4)<0.45 and speed(i,f*4-24)>0.9 and speed(i,f*4+40)<0.45:
				if add(i,"transition",f*4+12):
					next=f+240

# 1 during a move, 0 more than ten frames away from it.
func nearness(player:int,cursor:float)->float:
	var out:=0.
	for m in moves[player]:
		var away:=maxf(m.first-cursor,cursor-m.last)
		if away<10.:
			out=maxf(out,1.-smoothstep(0.,10.,away))
	return out

func current(player:int,cursor:float):
	for m in moves[player]:
		if cursor>=m.first and cursor<=m.last:
			return m
	return null

# How firmly a body part has to stay on its physics marker because it is about
# to meet the ball, or has just met it.
func grip(player:int,cursor:float)->Array:
	var out:=[0.,0.,0.,0.,0.,0.,0.]
	for f in range(int(cursor)-6,int(cursor)+7):
		if pins[player].has(f):
			var away:=maxf(absf(cursor-f-0.5)-0.5,0.)
			for part in PARTS.size():
				if pins[player][f] & (1<<part):
					out[part]=maxf(out[part],1.-smoothstep(0.,5.,away))
	return out

func weight(m:Dictionary,cursor:float)->float:
	var ease_in:float=minf(6.0,maxf(1.0,(m.at-m.first)*0.8))
	var ease_out:float=minf(9.0,maxf(1.0,(m.last-m.at)*0.8))
	# Straight from one clip into the next: a fall has no upright pause.
	if m.clip in ["fallen idle","standing up"]:
		return 1.-smoothstep(m.last-ease_out,m.last,cursor) if m.clip=="standing up" else 1.
	var fade:=1.-smoothstep(m.last-ease_out,m.last,cursor)
	if m.clip in ["soccer trip","fallen idle"]:
		fade=1.
	return smoothstep(m.first,m.first+ease_in,cursor)*fade
