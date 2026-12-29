extends RefCounted

# Players on their way off or on. The rules move them at a restart in no time;
# here they walk. Everything follows from the replay, so seeking stays exact.
# A walk is {player, first, last, path, home}: visible from frame `first` to
# `last`, path a list of [frame, position], home where the team's bench is.
const HZ = 30.0
const RUN = 5.5
const OUTSIDE = 2.5
var walks:Array=[]
# Players the rules have placed already and who are still coming: [player, from, to].
var hidden:Array=[]
# Stoppages worth a look at those who come or go: [first frame, last frame, walks].
var shows:Array=[]
var frames:Array
var n:int
var wide:float
var deep:float

static func vec(a:Array)->Vector3:
	return Vector3(a[0],a[1],a[2])

func spot(f:int,i:int)->Vector3:
	return vec(frames[f].players[i].points[2])*Vector3(1,0,1)

# Those who are off wait far outside in the replay.
func here(f:int,i:int)->bool:
	return absf(frames[f].players[i].points[2][0])<wide+6.

func bench(i:int,k:int)->Vector3:
	return Vector3(home(i)*(wide+OUTSIDE+1.2),0,6.+(k%8)*1.1)

func home(i:int)->float:
	return 1. if i<n else -1.

func _init(data:Dictionary,cuts:Dictionary):
	frames=data.frames
	n=int(data.pitch.n)
	wide=data.pitch.x
	deep=data.pitch.z
	var list:Array=data.outcome.events
	var changed:={}
	for e in list:
		if e.kind=="sub":
			changed["%d/%d"%[ceili(e.tick/4.),e.player]]=true
	var seats:=[0,0]
	for f in range(1,frames.size()):
		# When the ball is played again: nobody may still be on the way.
		var kick:=frames.size()-1
		if cuts.has(f):
			for e in list:
				if e.tick>f*4 and not e.kind in ["sub","yellow","red","injury","returns","slow_exit","countdown"]:
					kick=mini(kick,int(e.tick/4))
					break
		var entry:=0
		var known:=walks.size()
		for i in 2*n:
			var before:=here(f-1,i)
			var now:=here(f,i)
			var sub:bool=changed.has("%d/%d"%[f,i])
			if before and (sub or not now):
				var team:=int(i>=n)
				leave(i,f,bench(i,seats[team]),not sub and comes_back(i,f))
				seats[team]+=1
			if now and (sub or not before) and cuts.has(f):
				enter(i,f,kick,entry,sub)
				entry+=1
		# One side only, those coming on if there are any. Then back to the ball.
		var long:=125 if entry>0 else 60
		if cuts.has(f) and kick-f>=long+45:
			var cast:=walks.slice(known).filter(func(w): return w.fresh==(entry>0))
			cast=cast.filter(func(w): return home(w.player)==home(cast[0].player))
			if not cast.is_empty():
				shows.append([f,f+long,cast])

# The frame a player who steps off is back in open play, or -1.
func comes_back(i:int,f:int)->int:
	for g in range(f,frames.size()):
		if here(g,i):
			return g
	return -1

# Over the nearest touchline, then around the pitch to the bench.
func leave(i:int,f:int,seat:Vector3,back):
	var from:=spot(f-1,i)
	var near:=signf(from.x) if absf(from.x)>4. else home(i)
	var stops:=[from,Vector3(near*(wide+OUTSIDE),0,from.z)]
	var back_at:int=comes_back(i,f) if back else -1
	var goal:=seat
	if back_at>0:
		# Treated beside the pitch, close to where the game takes him back.
		goal=spot(back_at,i)
		goal.x=home(i)*(wide+1.4)
	if near!=home(i):
		var end:=signf(from.z) if absf(from.z)>1. else 1.
		stops.append(Vector3(near*(wide+OUTSIDE),0,end*(deep+4.5)))
		stops.append(Vector3(home(i)*(wide+OUTSIDE),0,end*(deep+4.5)))
	stops.append(Vector3(home(i)*(wide+OUTSIDE),0,goal.z))
	stops.append(goal)
	var path:=[[float(f),from]]
	var at:=float(f)
	for k in range(1,stops.size()):
		at+=stops[k].distance_to(stops[k-1])/(3.4 if k==1 else 1.6)*HZ
		path.append([at,stops[k]])
	var last:=float(frames.size())
	if back_at>0:
		last=back_at
		# Quicker, if there is no time for a walk.
		var spare:=back_at-14.-f
		if at-f>spare:
			for p in path:
				p[0]=f+(p[0]-f)*spare/(at-f)
		path.append([back_at-14.,goal])
		path.append([float(back_at),spot(back_at,i)])
	walks.append({"player":i,"first":float(f),"last":last,"path":path,"fresh":false})

func enter(i:int,f:int,kick:int,k:int,sub:bool):
	# Next to each other at the halfway line, or from where he was treated.
	var gate:=Vector3(home(i)*(wide+0.9),0,(k%5-1)*1.1)
	var wait:=gate+Vector3(home(i)*0.5,0,0)
	var soon:=mini(f+255,kick-6)
	if soon<=f+20:
		return
	var way:=gate.distance_to(spot(soon,i))
	var stop:=mini(soon,f+36+ceili(way/RUN*HZ))
	var goal:=spot(stop,i)
	# Too far for the time left: start on the way already.
	var most:=(stop-f-32)*7.5/HZ
	if way>most:
		gate=goal+(gate-goal).limit_length(most)
		wait=gate
	var first:=float(f)
	if sub:
		first=0.
		for w in walks:
			if w.player==i and w.fresh and w.last>first:
				first=w.last
	else:
		# The walk off ends here and becomes the way back.
		for w in walks:
			if w.player==i and w.last>f:
				w.last=float(f)
	walks.append({"player":i,"first":first,"last":float(stop),"fresh":true,
		"path":[[first,wait],[f+8.,wait],[f+18.,gate],[stop-14.,goal],[float(stop),goal]]})
	hidden.append([i,f,stop])

func missing(i:int,cursor:float)->bool:
	for h in hidden:
		if h[0]==i and cursor>=h[1] and cursor<h[2]:
			return true
	return false

func along(w:Dictionary,at:float)->Vector3:
	var path:Array=w.path
	for k in range(1,path.size()):
		if at<path[k][0]:
			return path[k-1][1].lerp(path[k][1],clampf((at-path[k-1][0])/maxf(0.01,path[k][0]-path[k-1][0]),0,1))
	return path[-1][1]

# Corners and starts rounded off. Both ends stay exact.
func place(w:Dictionary,at:float)->Vector3:
	var half:=minf(8.,minf(at-w.first,w.last-at))
	if half<=0.:
		return along(w,at)
	var sum:=Vector3.ZERO
	for k in range(-4,5):
		sum+=along(w,at+half*k/4.)
	return sum/9.

# Strides taken so far. Each stretch of the path has one speed and so one
# length of stride: 1.54 m is what the feet of the walking clip cover.
func paces(w:Dictionary,at:float)->float:
	var path:Array=w.path
	var sum:=0.
	for k in range(1,path.size()):
		var u:=clampf((at-path[k-1][0])/maxf(0.01,path[k][0]-path[k-1][0]),0,1)
		var far:float=path[k-1][1].distance_to(path[k][1])
		var speed:float=far/maxf(0.01,path[k][0]-path[k-1][0])*HZ
		sum+=far*u/(1.54 if speed<2.5 else maxf(1.7,speed*0.7))
	return sum

# Where to look during a show.
func centre(s:Array,at:float)->Vector3:
	var sum:=Vector3.UP
	for w in s[2]:
		sum+=place(w,clampf(at,w.first,w.last))/s[2].size()
	return sum

# Position, direction, speed and place in the stride at a moment.
func state(w:Dictionary,at:float)->Dictionary:
	var p:=place(w,at)
	var a:=maxf(w.first,at-3.)
	var b:=minf(w.last,at+3.)
	var step:=place(w,b)-place(w,a)
	var speed:=step.length()/maxf(1.,b-a)*HZ
	# At rest they look at the pitch, or the way the rules want them to.
	var rest:=Vector3(-signf(p.x),0,0) if absf(p.x)>wide else -Vector3(p.x,0,p.z).normalized()
	if w.last<frames.size() and at>w.last-40. and absf(p.x)<wide+0.5:
		rest=vec(frames[int(w.last)].players[w.player].face)
	# Turned gradually: average the direction over a few frames.
	var face:=Vector3.ZERO
	for k in range(-3,4):
		var c:=clampf(at+k*3.,w.first,w.last)
		var d:=place(w,minf(w.last,c+2.))-place(w,maxf(w.first,c-2.))
		face+=d.normalized()*smoothstep(0.01,0.08,d.length())+rest*(1.-smoothstep(0.01,0.08,d.length()))
	if face.length()<0.5:
		face=rest
	return {"at":p,"face":face.normalized(),"speed":speed,"phase":paces(w,at)}
