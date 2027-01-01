"""Prepare the faceless mannequin of Epic's Game Animation Sample for the client.

Runs in Blender; tools/import_mannequin.ps1 starts it. Hangs him on the bones that the client
moves, makes him as tall as the other players and packs what his material needs into one picture.

  blender -b -P tools/build_mannequin.py -- FOLDER     with the .fbx and .png files of the sample
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import bpy
import numpy as np
from mathutils import Vector

import build_kellan as kellan

# His shoulders are then where the poses have them. He also stands a little behind his middle.
SCALE, BACK = 1.06, 0.028
# The foot of the simulator ends 18 cm ahead of the ankle, his own 22.
TOES = 0.85
# In centimetres. The poses were made for a spine like this; his own has other joints.
SPINE = {"Spine": (0, -3.5, 109.0), "Spine1": (0, -3.5, 121.5), "Spine2": (0, -1.0, 134.9), "Neck": (0, 1.6, 148.0),
         "Head": (0, 0.5, 153.5)}


def picture():
    """Red: light and dark of the surface. Green: the panels, the rest is joints. Blue: the soles and bands."""
    shade = kellan.pixels("T_Shade")[..., :3].mean(-1)
    mask = kellan.pixels("T_Mask")
    shade = np.clip(shade / np.median(shade[mask[..., 0] > 0.9]) * 0.75, 0, 1)
    kellan.paint("Surface", np.dstack((shade, mask[..., 0], mask[..., 1], np.ones_like(shade))))


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    picture()
    player, joints = kellan.bring("source", "LOD0")
    player.name = player.data.name = "Mannequin"
    grow = lambda p: Vector((p.x, p.y - BACK / SCALE, p.z)) * SCALE * 100
    heads = {n: Vector(SPINE[n]) if n in SPINE else grow(joints[at]) for n, (at, _) in kellan.BONES.items()}

    def shorter(c, ankle):
        """Only what is low and ahead of the ankle."""
        low = 1 - float(kellan.falloff(c.z, 7., 12.))
        return ankle.y + (c.y - ankle.y) * (1 - (1 - TOES) * low) if c.y < ankle.y else c.y

    for v in player.data.vertices:
        c = grow(v.co)
        if c.z < 12:
            ankle = heads["LeftFoot" if c.x > 0 else "RightFoot"]
            c.y = shorter(c, ankle)
            # His soles are flat. Those of the poses curve up to heel and toe, which then meet the grass.
            off = min(1., abs((ankle.y - c.y - 4.9) / 13.65))
            c.z += 2.2 * (1 - (1 - off * off) ** 0.5) * (1 - float(kellan.falloff(c.z, 1., 7.)))
        v.co = c
    for side in ("Left", "Right"):
        heads[side + "ToeBase"].y = shorter(heads[side + "ToeBase"], heads[side + "Foot"])
    player.data.materials.clear()
    player.data.materials.append(bpy.data.materials.new("Mannequin"))
    for p in player.data.polygons:
        p.material_index = 0
    player.data.uv_layers[0].name = "UV"
    kellan.active(player)
    bpy.ops.object.vertex_group_limit_total(group_select_mode="ALL", limit=4)
    bpy.ops.object.vertex_group_normalize_all(group_select_mode="ALL", lock_active=False)
    kellan.give_out(player, heads, "Mannequin")


main()
