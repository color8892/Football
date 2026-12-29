extends RefCounted

# Poses that `football-motion` matched to a replay, read from the file next to
# it. Joints are in the order of tools/bake_motion.gd, in metres around the
# point on the ground below the hips, in the direction the player faces.
const JOINTS=19
const WIDTH=(JOINTS*3+2)*2
var raw:PackedByteArray
var players:int
var frames:int
var names:Array
var start:int

# Null without a file, or when it belongs to another replay.
static func open(path:String,replay:Dictionary,size:int):
	if not FileAccess.file_exists(path):
		return null
	var out:=new()
	out.raw=FileAccess.get_file_as_bytes(path)
	if out.raw.size()<24 or out.raw.slice(0,5).get_string_from_ascii()!="POSE1":
		push_warning("Not a pose file: "+path)
		return null
	out.players=out.raw.decode_u32(8)
	out.frames=out.raw.decode_u32(12)
	out.start=24+out.raw.decode_u32(20)
	if size!=out.raw.decode_u32(16) or out.frames!=replay.frames.size() or out.players!=replay.frames[0].players.size() or out.raw.size()!=out.start+out.frames*out.players*WIDTH:
		push_warning("The poses do not belong to this replay: "+path)
		return null
	out.names=JSON.parse_string(out.raw.slice(24,out.start).get_string_from_utf8())
	return out

func at(frame:int,player:int)->int:
	return start+(frame*players+player)*WIDTH

# Left minus right ankle along the player's forward axis. Read just
# these two channels when preparing the upper-body response.
func stride_lead(frame:int,player:int)->float:
	var base:=at(frame,player)
	return (raw.decode_s16(base+13*6+4)-raw.decode_s16(base+17*6+4))*0.0001

func pose(frame:int,next:int,u:float,player:int)->PackedVector3Array:
	var a:=at(frame,player)
	var b:=at(next,player)
	var out:=PackedVector3Array()
	out.resize(JOINTS)
	for j in JOINTS:
		var k:=j*6
		var p:=Vector3(raw.decode_s16(a+k),raw.decode_s16(a+k+2),raw.decode_s16(a+k+4))
		var q:=Vector3(raw.decode_s16(b+k),raw.decode_s16(b+k+2),raw.decode_s16(b+k+4))
		out[j]=p.lerp(q,u)*0.0001
	return out

# How far legs and trunk belong to the physics: 1 where the ball is met.
func tied(frame:int,next:int,u:float,player:int)->Vector2:
	var a:=at(frame,player)+JOINTS*6
	var b:=at(next,player)+JOINTS*6
	return Vector2(raw.decode_s16(a),raw.decode_s16(a+2)).lerp(Vector2(raw.decode_s16(b),raw.decode_s16(b+2)),u)*0.001
