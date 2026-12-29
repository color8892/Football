extends Node2D

# Project only the decisions that have already happened. In particular a
# deflection ends every old arrow before the next pair of runners is chosen.
const UI=preload("res://ui.gd")
const Moves=preload("res://moves.gd")
const LABELS={"near":"近柱","far":"遠柱","spot":"後排","race":"二點"}
var phases:Array=[]
var current:Dictionary={}

func setup(data:Dictionary):
	var outcome:Dictionary=data.outcome
	for key in ["box_runs","pursuits"]:
		for entry in outcome.get(key,[]):
			var service:bool=key=="box_runs"
			var begin:float=entry.tick/4.
			var finish:=begin+(90. if service else 27.)
			for hit in outcome.contacts:
				if hit.tick>entry.tick:
					finish=minf(finish,Moves.impact_frame(hit))
					break
			for e in outcome.events:
				if e.tick>entry.tick and e.kind in ["goal","offside","goal_kick","corner","throw","free_kick","intercept","receive","fulltime"]:
					finish=minf(finish,e.tick/4.)
					break
			phases.append({"begin":begin,"finish":finish,"service":service,
				"runs":entry.lanes if service else entry.runners})

func seek(t:float):
	current={}
	# The second team may react later. Its snapshot includes both runners.
	for state in phases:
		if state.begin<=t and t<state.finish and (current.is_empty() or state.begin>current.begin):
			current=state
	queue_redraw()

func _draw():
	if current.is_empty():
		return
	var game=get_parent()
	var camera:Camera3D=game.camera
	var font:=UI.theme().default_font
	var labels:Array[Rect2]=[]
	for run in current.runs:
		if run==null:
			continue
		var i:=int(run.player)
		var source:Vector3=game.squad[i].get_bone_global_pose(0).origin
		source.y=0.055
		var dest:=Moves.vec(run.target)
		var start:=camera.unproject_position(source)
		var end:=camera.unproject_position(dest)
		var ink:=Color("#101c29ee")
		var tint:=Color("#71cfff") if i<int(game.data.pitch.n) else Color("#ff9c62")
		var dir:=start.direction_to(end)
		draw_arc(start,10.,0.,TAU,28,tint,2.4,true)
		if start.distance_to(end)>28.:
			draw_dashed_line(start+dir*11.,end-dir*6.,ink,3.5,7.)
			draw_dashed_line(start+dir*11.,end-dir*6.,tint,2.,7.)
			draw_colored_polygon([end,end-dir*11.+dir.orthogonal()*5.,end-dir*11.-dir.orthogonal()*5.],tint)
		var pos:=camera.unproject_position(source+Vector3.UP*2.55)
		var text:="%s  %d"%[LABELS[run.lane],1+i%int(game.data.pitch.n)]
		var rect:=Rect2(pos-Vector2(37,17),Vector2(74,26))
		for other in labels:
			if rect.intersects(other):
				rect.position.y=other.position.y-28.
		labels.append(rect)
		draw_rect(rect,ink)
		draw_rect(Rect2(rect.position,Vector2(3.,rect.size.y)),tint)
		draw_string(font,rect.position+Vector2(9,19),text,HORIZONTAL_ALIGNMENT_LEFT,-1,16,UI.PAPER)
