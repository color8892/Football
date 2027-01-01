"""Write running and a sliding tackle of Epic's Game Animation Sample for the Unreal client.

Run by tools/export_sample_motion.ps1, inside the editor. The file has the format of
tools/export_motion.gd: 19 joints, 60 samples a second, metres, +X left, +Y up, +Z ahead.
Everything is seen from the player, also while the player turns: the track adds up how far
the player gets to the left and ahead in each sample.
"""
import math
import os
import re
import struct

import unreal

FOLDER = "/Game/Characters/UEFN_Mannequin/Animations"
WANTED = re.compile(
    r"M_Neutral_((Walk|Run|Sprint)_(Loop_(F|FL|FR|LL|LR|RL|RR|B|BL|BR)|(Start|Stop|Pivot|Turn|Box|Diamond)_\w+_[LR]foot)"
    r"|Transition_\w+_[LR]foot)")
ARM = ["upperarm", "lowerarm", "hand"]
LEG = ["thigh", "calf", "foot", "ball"]
JOINTS = ["pelvis", "spine_04", "neck_01", "head", "head"]
JOINTS += [f"{b}_l" for b in ARM] + [f"{b}_r" for b in ARM] + [f"{b}_l" for b in LEG] + [f"{b}_r" for b in LEG]
# Hips of the recordings that the client was made for.
HIPS = 0.97
# Metres a second below which a player stands. Standing before and after the movement is left out.
STANDS = 0.2
# The sliding tackle: going down with the left foot ahead, then up into a sprint. Seconds in each
# recording. The end of the first is blended into the start of the second.
DOWN = ("Slide/M_Relaxed_Slide_FootOut_Into_Sprint_Rfoot", 0.67, 1.13)
RISE = ("Slide/M_Relaxed_Slide_FootOut_Out_Moving_Sprint", 0.05, 1.05)
BLEND = 9
# How far the hips stay behind on the ground, so that the foot and not the seat is at the ball.
BEHIND = 0.42


def place(v):
    return (v.x / 100, v.z / 100, v.y / 100)


def bake(sequence, whole=False):
    library = unreal.AnimationLibrary
    extensions = unreal.AnimPoseExtensions
    space = unreal.AnimPoseSpaces.WORLD
    options = unreal.AnimPoseEvaluationOptions()
    options.set_editor_property("evaluation_type", unreal.AnimDataEvalType.RAW)
    options.set_editor_property("extract_root_motion", False)
    options.set_editor_property("incorporate_root_motion_into_pose", True)
    seconds = library.get_sequence_length(sequence)
    count = math.ceil(seconds * 60)
    reference = extensions.get_reference_pose(sequence.get_editor_property("skeleton"))
    scale = HIPS / place(extensions.get_bone_pose(reference, "pelvis", space).translation)[1]
    poses, roots = [], []
    for i in range(count + 1):
        pose = extensions.get_anim_pose_at_time(sequence, min(seconds * i / count, seconds), options)
        root = extensions.get_bone_pose(pose, "root", space)
        roots.append(root)
        joints = [[c * scale for c in place(root.inverse_transform_location(extensions.get_bone_pose(pose, b, space).translation))]
                  for b in JOINTS]
        joints[4] = [h + (h - n) * 1.5 for h, n in zip(joints[3], joints[2])]
        hips = (joints[0][0], 0, joints[0][2])
        poses.append([[c - h for c, h in zip(j, hips)] for j in joints])
    track, step = [(0., 0., 0.)], []
    for a, b in zip(roots, roots[1:]):
        x, _, z = (c * scale for c in place(a.inverse_transform_location(b.translation)))
        track.append((track[-1][0] + x, 0., track[-1][2] + z))
        step.append(math.hypot(x, z) * count / seconds)
    first, last = 0, count
    if not whole and "_Loop_" not in sequence.get_name():
        moving = [i for i, pace in enumerate(step) if pace > STANDS]
        if not moving:
            return None
        first, last = moving[0], moving[-1] + 1
    return seconds * (last - first) / count, poses[first:last + 1], track[first:last + 1]


def slide():
    """One clip from a run through the slide and back into a run."""
    parts = []
    for name, begin, end in (DOWN, RISE):
        sequence = unreal.load_asset(f"{FOLDER}/{name}")
        seconds, poses, _ = bake(sequence, True)
        rate = (len(poses) - 1) / seconds
        parts.append(poses[round(begin * rate):round(end * rate) + 1])
    down, rise = parts
    joined = down[:-BLEND]
    for i in range(BLEND):
        u = (i + 1) / (BLEND + 1)
        u = u * u * (3 - 2 * u)
        joined.append([[a + (b - a) * u for a, b in zip(p, q)] for p, q in zip(down[i - BLEND], rise[i])])
    joined += rise[BLEND:]
    for pose in joined:
        low = min(1., max(0., (0.88 - pose[0][1]) / 0.6))
        for joint in pose:
            joint[2] -= BEHIND * low * low * (3 - 2 * low)
    return "slide tackle", (len(joined) - 1) / 60, joined, [(0., 0., 0.)] * len(joined)


def main():
    clips = []
    for path in unreal.EditorAssetLibrary.list_assets(FOLDER, recursive=True):
        name = path.split(".")[-1]
        if not WANTED.fullmatch(name):
            continue
        sequence = unreal.load_asset(path)
        made = bake(sequence) if isinstance(sequence, unreal.AnimSequence) else None
        if made and len(made[1]) > 24:
            clips.append((name, *made))
        else:
            unreal.log_warning(f"{name} left out")
    if not clips:
        raise RuntimeError("no running found")
    clips.append(slide())
    out = bytearray(b"MOTION01" + struct.pack("<I", len(clips)))
    for name, seconds, poses, track in sorted(clips):
        text = name.encode()
        out += struct.pack("<I", len(text)) + text + struct.pack("<dII", seconds, len(poses), len(JOINTS))
        for row in [j for pose in poses for j in pose] + track:
            out += struct.pack("<3f", *row)
    with open(os.environ["FOOTBALL_MOTION_OUT"], "wb") as file:
        file.write(out)
    unreal.log(f"{len(clips)} clips written")


main()
