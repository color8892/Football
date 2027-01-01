"""Write the unarmed strides of Unreal's own mannequin for the Unreal client.

Run by tools/export_engine_motion.ps1, inside the editor. The file has the format of
tools/export_motion.gd: 19 joints, 60 samples a second, metres, +X left, +Y up, +Z ahead,
without the travel, which is in the track.
"""
import math
import os
import struct

import unreal

FOLDER = "/Game/Characters/Mannequins/Anims/Unarmed"
SIDES = ["Fwd", "Fwd_Left", "Left", "Bwd_Left", "Bwd", "Bwd_Right", "Right", "Fwd_Right"]
# Joints of tools/bake_motion.gd. The top of the head is made from the head.
ARM = ["upperarm", "lowerarm", "hand"]
LEG = ["thigh", "calf", "foot", "ball"]
JOINTS = ["pelvis", "spine_04", "neck_01", "head", "head"]
JOINTS += [f"{b}_l" for b in ARM] + [f"{b}_r" for b in ARM] + [f"{b}_l" for b in LEG] + [f"{b}_r" for b in LEG]
# Hips of the recordings that the client was made for.
HIPS = 0.97


def place(transform):
    v = transform.translation
    return (v.x / 100, v.z / 100, v.y / 100)


def bake(sequence):
    library = unreal.AnimationLibrary
    options = unreal.AnimPoseEvaluationOptions()
    options.set_editor_property("evaluation_type", unreal.AnimDataEvalType.RAW)
    options.set_editor_property("extract_root_motion", False)
    options.set_editor_property("incorporate_root_motion_into_pose", True)
    seconds = library.get_sequence_length(sequence)
    count = math.ceil(seconds * 60)
    space = unreal.AnimPoseSpaces.WORLD
    extensions = unreal.AnimPoseExtensions
    reference = extensions.get_reference_pose(sequence.get_editor_property("skeleton"))
    scale = HIPS / place(extensions.get_bone_pose(reference, "pelvis", space))[1]
    poses, track = [], []
    for i in range(count + 1):
        pose = extensions.get_anim_pose_at_time(sequence, min(seconds * i / count, seconds), options)
        joints = [[c * scale for c in place(extensions.get_bone_pose(pose, b, space))] for b in JOINTS]
        joints[4] = [h + (h - n) * 1.5 for h, n in zip(joints[3], joints[2])]
        hips = (joints[0][0], 0, joints[0][2])
        track.append(hips)
        poses.append([[c - h for c, h in zip(j, hips)] for j in joints])
    return seconds, poses, [[c - s for c, s in zip(t, track[0])] for t in track]


def main():
    out = bytearray(b"MOTION01")
    names = [f"MF_Unarmed_{pace}_{side}" for pace in ("Walk", "Jog") for side in SIDES]
    out += struct.pack("<I", len(names))
    for name in names:
        sequence = unreal.load_asset(f"{FOLDER}/{name.split('_')[2]}/{name}")
        if not sequence:
            raise RuntimeError(f"no {name}")
        seconds, poses, track = bake(sequence)
        text = name.encode()
        out += struct.pack("<I", len(text)) + text + struct.pack("<dII", seconds, len(poses), len(JOINTS))
        for row in [j for pose in poses for j in pose] + track:
            out += struct.pack("<3f", *row)
    with open(os.environ["FOOTBALL_MOTION_OUT"], "wb") as file:
        file.write(out)
    unreal.log(f"{len(names)} strides written")


main()
