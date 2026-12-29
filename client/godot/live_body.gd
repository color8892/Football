extends RefCounted

# Rust already solved these players before contact. Blend the free animation
# towards the recorded joints. Never simulate an additional landing on top.
var tracks:Array=[]
var enabled:=false

func _init(data:Dictionary):
	enabled=data.get("options",{}).get("active_body",false)
	if not enabled:
		return
	for i in int(data.pitch.n)*2:
		tracks.append({})
	for f in data.frames.size():
		for sample in data.frames[f].get("drives",[]):
			tracks[int(sample.player)][f]=sample

func sample(i:int,f:int)->Vector3:
	var s:Dictionary=tracks[i].get(f,{})
	if s.is_empty():
		return Vector3.ZERO
	# Trunk, legs, hands. Give a full landing and a corrective step
	# priority over the freely matched legs.
	var down:bool=s.state in ["fall","brace","rise"]
	var foot:float=1. if down or s.state=="step" else smoothstep(0.,0.055,s.compression_m)
	return Vector3(s.weight,foot,1. if down else 0.60*s.weight)

func at(i:int,t:float)->Vector3:
	if not enabled:
		return Vector3.ZERO
	var f:=floori(t)
	return sample(i,f).lerp(sample(i,f+1),t-f)

func gallery(plan)->Array:
	var shots:=[]
	if not enabled:
		return shots
	var best:={}
	for i in tracks.size():
		for f in tracks[i]:
			var s:Dictionary=tracks[i][f]
			var title:String={"brace":"跌倒與起身","step":"受力補步","air":"空中對抗"}.get(s.state,"")
			if title.is_empty() or (s.state=="air" and s.opponent==null):
				continue
			var score:float=plan.vec(s.tilt).length() if s.state=="air" else -s.margin_m
			if best.has(title) and best[title].score>=score:
				continue
			var first:int=maxi(0,f-23)
			var last:int=mini(plan.frames.size()-1,f+48)
			for k in range(first+1,last+1):
				if plan.cuts.has(k):
					if k<=f:
						first=k
					else:
						last=k-1
						break
			if last-f<10:
				continue
			best[title]={"player":i,"score":score,"move":{"at":f,"clip":title,"first":first,"last":last,"drive":true}}
	shots.append_array(best.values())
	return shots
