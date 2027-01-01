"""Dress Kellan of Epic's Game Animation Sample for football.

Runs in Blender; tools/import_kellan.ps1 starts it. What the sample has of him under his
clothes is only head, hands and ankles, so arms and legs come from the undressed body of the
same build. Shirt, shorts and socks are made from that body: cut out, loosened and dropped
onto it as cloth. All that is for playing remains in Content/Local.

  blender -b -P tools/build_kellan.py -- FOLDER     with the .fbx and .png files of the sample
"""
import os
import sys

import bmesh
import bpy
import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

FOLDER = sys.argv[sys.argv.index("--") + 1]
# The running shoes reach below the floor of the sample. He is made as tall as the other model.
LIFT, SCALE = 0.0207, 1.02
# The ball of the foot moves back with the shorter shoe.
BALL = 0.84
SIDES = (("Left", "l", 1), ("Right", "r", -1))

# The bones that the client moves: where they are, for spine and head as in the model that the poses
# were made for, and which one they hang on. Everything that the
# sample hangs further down joins the nearest of these.
BONES = {"Hips": ("pelvis", None), "Spine": ((0, -0.034, 1.03), "Hips"), "Spine1": ((0, -0.034, 1.15), "Spine"),
         "Spine2": ((0, -0.010, 1.29), "Spine1"), "Neck": ((0, 0.016, 1.433), "Spine2"), "Head": ((0, 0.005, 1.493), "Neck")}
JOINED = {"pelvis": "Hips", "spine_01": "Spine", "spine_02": "Spine", "spine_03": "Spine1", "spine_04": "Spine1",
          "spine_05": "Spine2", "neck_01": "Neck", "neck_02": "Neck", "head": "Head"}
for side, s, _ in SIDES:
    for name, source, parent in (("Shoulder", "clavicle", "Spine2"), ("Arm", "upperarm", side + "Shoulder"),
                                 ("ForeArm", "lowerarm", side + "Arm"), ("Hand", "hand", side + "ForeArm"),
                                 ("UpLeg", "thigh", "Hips"), ("Leg", "calf", side + "UpLeg"),
                                 ("Foot", "foot", side + "Leg"), ("ToeBase", "ball", side + "Foot")):
        BONES[side + name] = (f"{source}_{s}", parent)
        JOINED[f"{source}_{s}"] = side + name
    for finger in ("thumb", "index", "middle", "ring", "pinky"):
        for k in (1, 2, 3):
            name = f"{side}Hand{finger.title()}"
            BONES[f"{name}{k}"] = (f"{finger}_0{k}_{s}", f"{name}{k - 1}" if k > 1 else side + "Hand")
            JOINED[f"{finger}_0{k}_{s}"] = f"{name}{k}"


def bring(name, lod=""):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.fbx(filepath=os.path.join(FOLDER, name + ".fbx"))
    new = [o for o in bpy.data.objects if o not in before]
    rig = next(o for o in new if o.type == "ARMATURE")
    mesh = next(o for o in new if o.type == "MESH" and o.name.endswith(lod))
    joints = {b.name: rig.matrix_world @ b.head_local for b in rig.data.bones}
    above = {b.name: b.parent.name if b.parent else None for b in rig.data.bones}
    # Weights of the many small bones go to the one that the client moves.
    target = {}
    for group in mesh.vertex_groups:
        bone = group.name
        while bone is not None and bone not in JOINED:
            bone = above.get(bone)
        target[group.index] = JOINED.get(bone, "Hips" if name != "face" else "Head")
    weights = []
    for v in mesh.data.vertices:
        sums = {}
        for g in v.groups:
            sums[target[g.group]] = sums.get(target[g.group], 0) + g.weight
        weights.append(sums)
    mesh.parent = None
    mesh.data.transform(mesh.matrix_world)
    mesh.matrix_world.identity()
    for modifier in list(mesh.modifiers):
        mesh.modifiers.remove(modifier)
    mesh.vertex_groups.clear()
    for bone in BONES:
        mesh.vertex_groups.new(name=bone)
    for i, sums in enumerate(weights):
        for bone, w in sums.items():
            mesh.vertex_groups[bone].add([i], w, "REPLACE")
    for o in new:
        if o is not mesh:
            bpy.data.objects.remove(o)
    mesh.name = name
    return mesh, joints


def active(o):
    bpy.ops.object.select_all(action="DESELECT")
    o.select_set(True)
    bpy.context.view_layer.objects.active = o


def apply(o, kind, **values):
    active(o)
    modifier = o.modifiers.new("m", kind)
    for key, value in values.items():
        setattr(modifier, key, value)
    bpy.ops.object.modifier_apply(modifier=modifier.name)


def copy(o, name):
    new = o.copy()
    new.data = o.data.copy()
    new.name = name
    bpy.context.collection.objects.link(new)
    return new


def edit(o, work):
    bm = bmesh.new()
    bm.from_mesh(o.data)
    work(bm)
    bm.to_mesh(o.data)
    bm.free()


def cut(bm, at, normal, where=lambda c: True):
    """Takes away what lies beyond a plane, with a clean edge."""
    at, normal = Vector(at), Vector(normal).normalized()
    faces = [f for f in bm.faces if where(f.calc_center_median())]
    geometry = faces + list({e for f in faces for e in f.edges}) + list({v for f in faces for v in f.verts})
    bmesh.ops.bisect_plane(bm, geom=geometry, plane_co=at, plane_no=normal, dist=1e-5)
    gone = [f for f in bm.faces if where(f.calc_center_median()) and (f.calc_center_median() - at).dot(normal) > 1e-5]
    bmesh.ops.delete(bm, geom=gone, context="FACES")


def tidy(bm, near=0.005):
    """A cut leaves slivers along the edge. Their corners are drawn together along it."""
    bmesh.ops.remove_doubles(bm, verts=[v for v in bm.verts if v.is_boundary], dist=near)
    for v in [v for v in bm.verts if not v.is_boundary]:
        for e in v.link_edges:
            other = e.other_vert(v)
            if other.is_boundary and e.calc_length() < near:
                v.co = other.co
                break
    bmesh.ops.remove_doubles(bm, verts=bm.verts, dist=1e-4)
    bmesh.ops.dissolve_degenerate(bm, edges=bm.edges, dist=1e-4)
    bmesh.ops.delete(bm, geom=[e for e in bm.edges if not e.link_faces], context="EDGES")


def even(o, times=12):
    """Open edges run smoothly, and what lies next to them follows."""
    def work(bm):
        rim = [v for v in bm.verts if v.is_boundary]
        beside = {v: [e.other_vert(v) for e in v.link_edges if e.is_boundary] for v in rim}
        old = {v: v.co.copy() for v in rim}
        for k in range(2 * times):
            # Every second step back out, or the opening would become narrower.
            share = -0.52 if k % 2 else 0.5
            new = {v: v.co * (1 - share) + sum((n.co for n in beside[v]), Vector()) * (share / len(beside[v])) for v in rim}
            for v, c in new.items():
                v.co = c
        moved = {}
        for v in rim:
            for e in v.link_edges:
                n = e.other_vert(v)
                if not n.is_boundary:
                    moved.setdefault(n, []).append(v.co - old[v])
        for v, by in moved.items():
            v.co += sum(by, Vector()) / len(by) * 0.6
    edit(o, work)


def largest(bm, count=1):
    left, parts = set(bm.faces), []
    while left:
        part, queue = set(), [left.pop()]
        while queue:
            f = queue.pop()
            part.add(f)
            for e in f.edges:
                for n in e.link_faces:
                    if n in left:
                        left.discard(n)
                        queue.append(n)
        parts.append(part)
    parts.sort(key=len, reverse=True)
    bmesh.ops.delete(bm, geom=[f for p in parts[count:] for f in p], context="FACES")


def smooth(o, times, pinned=True):
    """Evens out muscles. Open edges keep their place unless they may move too."""
    me = o.data
    at = np.array([v.co for v in me.vertices])
    edges = np.array([e.vertices for e in me.edges])
    uses = np.zeros(len(me.edges), int)
    lookup = {tuple(sorted(e.vertices)): e.index for e in me.edges}
    for p in me.polygons:
        for key in p.edge_keys:
            uses[lookup[tuple(sorted(key))]] += 1
    rim = np.zeros(len(at), bool)
    rim[edges[uses == 1].ravel()] = True
    for _ in range(times):
        total, n = np.zeros_like(at), np.zeros(len(at))
        for a, b in ((0, 1), (1, 0)):
            np.add.at(total, edges[:, a], at[edges[:, b]])
            np.add.at(n, edges[:, a], 1)
        new = at + 0.5 * (total / np.maximum(n, 1)[:, None] - at)
        at = np.where(rim[:, None], at, new) if pinned else new
    me.vertices.foreach_set("co", at.ravel())
    me.update()


def coarse(full, name, triangles):
    """The body with fewer triangles. Cut after this, edges stay clean."""
    o = copy(full, name)
    o.modifiers.clear()
    apply(o, "TRIANGULATE")
    apply(o, "DECIMATE", ratio=triangles / len(o.data.polygons))
    return o


def swell(o, far):
    """Away from the body, before the cloth falls back onto it."""
    for v, n in [(v, v.normal.copy()) for v in o.data.vertices]:
        v.co += n * far(v.co)
    o.data.update()


def outside(o, tree, gap, where=lambda c: True):
    """Nothing of the cloth nearer to the body than that."""
    for v in o.data.vertices:
        if not where(v.co):
            continue
        near, normal, _, _ = tree.find_nearest(v.co)
        if (v.co - near).dot(normal) < gap:
            v.co = near + normal * gap


def around(o, trees, gap, below):
    """The hem of the shirt spans the hollows of what is under it."""
    turns = np.radians(np.arange(-60, 61, 10))
    for v in o.data.vertices:
        if v.co.z > below:
            continue
        x, y = v.co.x, v.co.y + 0.02
        angle = np.arctan2(y, x)
        need = 0.
        for turn in turns:
            way = Vector((np.cos(angle + turn), np.sin(angle + turn), 0))
            for tree in trees:
                hit = tree.ray_cast(Vector((0, -0.02, v.co.z)) + way * 0.28, -way, 0.27)[0]
                if hit:
                    need = max(need, Vector((hit.x, hit.y + 0.02)).length * np.cos(turn))
        grow = max(1., (need + gap) / np.hypot(x, y))
        v.co.x, v.co.y = x * grow, y * grow - 0.02


def drop(o, body, pins, frames, **cloth):
    """Lets the cloth fall onto the body. Pins: 1 holds a point, 0 lets it go."""
    group = o.vertex_groups.new(name="pin")
    for i, w in enumerate(pins):
        group.add([i], float(w), "REPLACE")
    scene = bpy.context.scene
    modifier = o.modifiers.new("cloth", "CLOTH")
    s = modifier.settings
    s.quality = 6
    s.mass = 0.25
    s.tension_stiffness = s.compression_stiffness = 8
    s.shear_stiffness = 6
    s.bending_stiffness = 0.05
    s.air_damping = 3
    s.vertex_group_mass = "pin"
    for key, value in cloth.items():
        setattr(s, key, value)
    c = modifier.collision_settings
    c.distance_min = 0.004
    c.use_self_collision = True
    c.self_distance_min = 0.003
    modifier.point_cache.frame_start, modifier.point_cache.frame_end = 1, frames
    scene.frame_start, scene.frame_end = 1, frames
    for frame in range(1, frames + 1):
        scene.frame_set(frame)
    active(o)
    bpy.ops.object.modifier_apply(modifier=modifier.name)
    o.vertex_groups.remove(o.vertex_groups["pin"])
    scene.frame_set(1)


def rims(o):
    """The open edges, each as a list of pairs of points."""
    bm = bmesh.new()
    bm.from_mesh(o.data)
    left = {e for e in bm.edges if e.is_boundary}
    loops = []
    while left:
        loop, queue = [], [left.pop()]
        while queue:
            e = queue.pop()
            loop.append(tuple(v.co.copy() for v in e.verts))
            for v in e.verts:
                for n in v.link_edges:
                    if n in left:
                        left.discard(n)
                        queue.append(n)
        loops.append(loop)
    bm.free()
    return loops


def away(o, loops):
    """How far each corner is from these edges."""
    points = np.array([a.lerp(b, t) for loop in loops for a, b in loop for t in (0, 0.25, 0.5, 0.75)])
    at = np.array([v.co for v in o.data.vertices])
    return np.array([np.sqrt(((points - p) ** 2).sum(1).min()) for p in at])


def trim(o, wanted):
    """A second set of coordinates: centimetres to the edges that get a stripe, and to the collar."""
    loops = rims(o)
    layer = o.data.uv_layers.new(name="Edge")
    sets = []
    for choose in wanted:
        chosen = [l for l in loops if choose(sum((a + b for a, b in l), Vector()) / (2 * len(l)))]
        sets.append(away(o, chosen) * 100 if chosen else np.full(len(o.data.vertices), 99.))
    for loop in o.data.loops:
        layer.data[loop.index].uv = (sets[0][loop.vertex_index], sets[1][loop.vertex_index])


def hem(o, depth):
    """Turns the open edges in, so that the cloth has a thickness."""
    def work(bm):
        bm.normal_update()
        edges = [e for e in bm.edges if e.is_boundary]
        normals = {v: v.normal.copy() for e in edges for v in e.verts}
        back = {}
        for v in normals:
            inner = [e.other_vert(v).co - v.co for e in v.link_edges if not e.is_boundary]
            back[v] = sum(inner, Vector()).normalized() if inner else Vector()
        # Evened out along the edge, and kept in the cloth, or the fold would be ragged and show through.
        beside = {v: [e.other_vert(v) for e in v.link_edges if e.is_boundary] for v in normals}
        for _ in range(12):
            normals = {v: (n * 2 + sum((normals[b] for b in beside[v]), Vector())).normalized() for v, n in normals.items()}
            back = {v: (n * 2 + sum((back[b] for b in beside[v]), Vector())).normalized() for v, n in back.items()}
        for v, n in normals.items():
            back[v] = (back[v] - n * back[v].dot(n)).normalized()
        made = bmesh.ops.extrude_edge_only(bm, edges=edges)["geom"]
        for new in (g for g in made if isinstance(g, bmesh.types.BMVert)):
            old = min(normals, key=lambda v: (v.co - new.co).length_squared)
            new.co = new.co - normals[old] * 0.003 + back[old] * depth
    edit(o, work)


def weigh(o, source):
    """Takes the weights of the body below, and evens them out."""
    o.vertex_groups.clear()
    for bone in BONES:
        o.vertex_groups.new(name=bone)
    apply(o, "DATA_TRANSFER", object=source, use_vert_data=True, data_types_verts={"VGROUP_WEIGHTS"},
          vert_mapping="POLYINTERP_NEAREST", layers_vgroup_select_src="ALL", layers_vgroup_select_dst="NAME")
    me = o.data
    w = np.zeros((len(me.vertices), len(BONES)))
    for v in me.vertices:
        for g in v.groups:
            w[v.index, g.group] = g.weight
    edges = np.array([e.vertices for e in me.edges])
    for _ in range(6):
        total, n = np.zeros_like(w), np.zeros(len(w))
        for a, b in ((0, 1), (1, 0)):
            np.add.at(total, edges[:, a], w[edges[:, b]])
            np.add.at(n, edges[:, a], 1)
        w = 0.5 * w + 0.5 * total / np.maximum(n, 1)[:, None]
    for v in me.vertices:
        for i, group in enumerate(o.vertex_groups):
            if w[v.index, i] > 0.005:
                group.add([v.index], w[v.index, i], "REPLACE")
            else:
                group.remove([v.index])


def finish(o, slot, triangles):
    """One material, few enough triangles and at most four bones to a point."""
    o.data.materials.clear()
    o.data.materials.append(bpy.data.materials.get(slot) or bpy.data.materials.new(slot))
    for p in o.data.polygons:
        p.material_index = 0
        p.use_smooth = True
    apply(o, "TRIANGULATE")
    if len(o.data.polygons) > triangles:
        apply(o, "DECIMATE", ratio=triangles / len(o.data.polygons))
    if "Edge" not in o.data.uv_layers:
        layer = o.data.uv_layers.new(name="Edge")
        for d in layer.data:
            d.uv = (99, 99)
    o.data.uv_layers[0].name = "UV"
    o.data.uv_layers.active_index = 0
    active(o)
    bpy.ops.object.vertex_group_limit_total(group_select_mode="ALL", limit=4)
    bpy.ops.object.vertex_group_normalize_all(group_select_mode="ALL", lock_active=False)
    if o.data.has_custom_normals:
        bpy.ops.mesh.customdata_custom_splitnormals_clear()
    print(f"KELLAN {slot}: {len(o.data.polygons)} triangles")
    return o


def falloff(x, a, b):
    t = np.clip((x - a) / (b - a), 0, 1)
    return t * t * (3 - 2 * t)


def pixels(name, size=1024):
    image = bpy.data.images.load(os.path.join(FOLDER, name + ".png"))
    image.colorspace_settings.name = "Non-Color"
    if image.size[0] != size:
        image.scale(size, size)
    return np.array(image.pixels[:], np.float32).reshape(size, size, 4)


def paint(name, values):
    image = bpy.data.images.new(name, values.shape[1], values.shape[0], alpha=True)
    image.colorspace_settings.name = "Non-Color"
    image.alpha_mode = "CHANNEL_PACKED"
    image.pixels.foreach_set(values.astype(np.float32).ravel())
    image.filepath_raw = os.path.join(FOLDER, name + ".png")
    image.file_format = "PNG"
    image.save()


def pictures():
    """The colour of skin and hair, with where the hair is in the alpha channel."""
    bald, hairy, far = pixels("T_HeadLOD1_BaseColor"), pixels("T_HeadLOD3_BaseColor"), pixels("T_HeadLOD5_BaseColor")
    light = lambda a: a[..., :3].mean(-1)
    # Only the picture for far away has the eyebrows. The first row is the lowest.
    v, u = np.mgrid[0:1024, 0:1024] / 1024
    brow = falloff(light(hairy) - light(far), 0.03, 0.08) * ((v > 0.62) & (v < 0.72) & (u > 0.27) & (u < 0.73))
    head = hairy * (1 - brow[..., None]) + far * brow[..., None]
    head[..., 3] = np.maximum(falloff(light(bald) - light(hairy), 0.03, 0.12), brow) * (v > 0.3)
    paint("HeadColor", head)
    body = pixels("T_Body_BaseColor")
    body[..., 3] = 0
    paint("BodyColor", body)

    # Folds of cloth: a noise of hand's width, drawn out and bent by a wider one, with sharp backs.
    dice = np.random.default_rng(7)
    f = np.fft.fftfreq(1024, 1 / 1024)
    def noise(along, across):
        spectrum = np.fft.fft2(dice.standard_normal((1024, 1024))) * np.exp(-(f[:, None] / across) ** 2 - (f[None, :] / along) ** 2)
        n = np.fft.ifft2(spectrum).real
        return n / n.std()
    bend = [(noise(5, 5) * 26).astype(int) for _ in range(2)]
    rows, columns = np.mgrid[0:1024, 0:1024]
    height = np.zeros((1024, 1024))
    for share, along, across in ((1.0, 7, 16), (0.45, 22, 12), (0.25, 30, 34)):
        height += share * np.exp(-np.abs(noise(along, across)[(rows + bend[0]) % 1024, (columns + bend[1]) % 1024]) * 1.3)
    height = np.fft.ifft2(np.fft.fft2(height) * np.exp(-(f[:, None] ** 2 + f[None, :] ** 2) / 70 ** 2)).real
    slope = lambda axis: (np.roll(height, -1, axis) - np.roll(height, 1, axis)) * 3.5
    normal = np.dstack((-slope(1), slope(0), np.ones_like(height)))
    normal /= np.linalg.norm(normal, axis=2)[..., None]
    paint("Folds", np.dstack((normal * 0.5 + 0.5, np.ones_like(height))))


def give_out(player, heads, name):
    """Hangs the model on its bones, both in centimetres, and writes it."""
    data = bpy.data.armatures.new("Root")
    rig = bpy.data.objects.new("Root", data)
    bpy.context.collection.objects.link(rig)
    active(rig)
    bpy.ops.object.mode_set(mode="EDIT")
    ends = {"Hips": "Spine", "Spine": "Spine1", "Spine1": "Spine2", "Spine2": "Neck", "Neck": "Head"}
    for side, _, _ in SIDES:
        ends.update({side + a: side + b for a, b in (("Shoulder", "Arm"), ("Arm", "ForeArm"), ("ForeArm", "Hand"), ("Hand", "HandMiddle1"),
                                                     ("UpLeg", "Leg"), ("Leg", "Foot"), ("Foot", "ToeBase"))})
        ends.update({f"{side}Hand{f}{k}": f"{side}Hand{f}{k + 1}" for f in ("Thumb", "Index", "Middle", "Ring", "Pinky") for k in (1, 2)})
    for bone_name, (_, parent) in BONES.items():
        bone = data.edit_bones.new(bone_name)
        bone.head = heads[bone_name]
        if bone_name in ends:
            bone.tail = heads[ends[bone_name]]
        elif bone_name.endswith("3"):
            bone.tail = heads[bone_name] * 2 - heads[bone_name[:-1] + "2"]
        else:
            bone.tail = heads[bone_name] + (Vector((0, 0, 18)) if bone_name == "Head" else Vector((0, -7, 0)))
        bone.parent = data.edit_bones.get(parent) if parent else None
    bpy.ops.object.mode_set(mode="OBJECT")
    player.parent = rig
    player.modifiers.new("rig", "ARMATURE").object = rig
    scene = bpy.context.scene
    scene.unit_settings.system = "METRIC"
    scene.unit_settings.scale_length = 0.01
    active(player)
    rig.select_set(True)
    bpy.ops.export_scene.fbx(filepath=os.path.join(FOLDER, name + ".fbx"), use_selection=True, object_types={"ARMATURE", "MESH"},
                             add_leaf_bones=False, bake_anim=False, mesh_smooth_type="FACE", use_tspace=False,
                             armature_nodetype="ROOT")
    bpy.ops.wm.save_as_mainfile(filepath=os.path.join(FOLDER, name + ".blend"))
    print(f"{name} written, {len(player.data.polygons)} triangles")



def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    pictures()
    full, joints = bring("full")
    face, _ = bring("face", "LOD1")
    shoes, _ = bring("shoes", "LOD1")
    shoes.data.uv_layers[0].name = face.data.uv_layers[0].name = full.data.uv_layers[0].name = "UV"
    tree = BVHTree.FromObject(full, bpy.context.evaluated_depsgraph_get())
    full.modifiers.new("collision", "COLLISION")
    full.collision.thickness_outer = 0.004
    full.collision.cloth_friction = 8

    arm = {s: (joints[f"upperarm_{s}"], joints[f"lowerarm_{s}"], joints[f"hand_{s}"]) for _, s, _ in SIDES}
    leg = {s: (joints[f"thigh_{s}"], joints[f"calf_{s}"], joints[f"foot_{s}"]) for _, s, _ in SIDES}
    along = {s: (a[1] - a[0]).normalized() for s, a in arm.items()}
    down = {s: (a[1] - a[0]).normalized() for s, a in leg.items()}
    shin = {s: (a[2] - a[1]).normalized() for s, a in leg.items()}
    is_arm = lambda sign: (lambda c: c.x * sign > 0.175 and (c.z > 1.05 or c.x * sign > 0.3))
    is_leg = lambda sign: (lambda c: c.x * sign > 0 and c.z < 0.86)

    # Wide shorts to above the knee.
    shorts = coarse(full, "shorts", 26000)
    def work(bm):
        cut(bm, (0, 0, 0.985), (0, 0, 1))
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if abs(f.calc_center_median().x) > 0.3], context="FACES")
        for _, s, sign in SIDES:
            cut(bm, leg[s][0].lerp(leg[s][1], 0.84), down[s], is_leg(sign))
        largest(bm)
        tidy(bm)
    edit(shorts, work)
    smooth(shorts, 60)
    swell(shorts, lambda c: 0.014 * float(falloff(-c.z, -0.96, -0.88)))
    for v in shorts.data.vertices:
        c = v.co
        sign, s = (1, "l") if c.x > 0 else (-1, "r")
        t = (c - leg[s][0]).dot(down[s]) / 0.41
        loose = 1 + 0.42 * float(falloff(t, 0.05, 0.75))
        axis = leg[s][0] + down[s] * (t * 0.41)
        new = axis + (c - axis) * loose
        new.x = max(new.x * sign, min(abs(c.x), 0.004)) * sign
        v.co = new
    shorts.data.update()
    outside(shorts, tree, 0.006)
    at = np.array([v.co for v in shorts.data.vertices])
    drop(shorts, full, falloff(at[:, 2], 0.90, 0.95), 30)
    outside(shorts, tree, 0.005)
    smooth(shorts, 2)
    even(shorts)
    outside(shorts, tree, 0.009)
    trim(shorts, (lambda c: c.z < 0.8, lambda c: False))
    hem(shorts, 0.012)
    # The waist is never seen and must not show through the shirt.
    edit(shorts, lambda bm: cut(bm, (0, 0, 0.92), (0, 0, 1)))
    weigh(shorts, full)
    over = BVHTree.FromObject(shorts, bpy.context.evaluated_depsgraph_get())
    finish(shorts, "Shorts", 6000)

    # The shirt, to three quarters of the upper arm, worn over the shorts.
    shirt = coarse(full, "shirt", 26000)
    def work(bm):
        for _, s, sign in SIDES:
            cut(bm, arm[s][0].lerp(arm[s][1], 0.80), along[s], is_arm(sign))
        cut(bm, (0, 0, 0.835), (0, 0, -1))
        cut(bm, (0, 0.012, 1.468), (0, -0.5, 1), lambda c: abs(c.x) < 0.16)
        largest(bm)
        tidy(bm)
    edit(shirt, work)
    smooth(shirt, 20)
    swell(shirt, lambda c: 0.014 * float(falloff(-c.z, -1.44, -1.36)))
    for v in shirt.data.vertices:
        c = v.co
        sign, s = (1, "l") if c.x > 0 else (-1, "r")
        t = (c - arm[s][0]).dot(along[s]) / 0.27
        if is_arm(sign)(c) and t > 0:
            axis = arm[s][0] + along[s] * (t * 0.27)
            c = axis + (c - axis) * (1 + 0.40 * float(falloff(t, 0., 0.7)))
        else:
            wide = float(falloff(-c.z, -1.36, -1.0))
            c = Vector((c.x * (1 + 0.10 * wide), (c.y + 0.02) * (1 + 0.20 * wide) - 0.02, c.z))
        v.co = c
    shirt.data.update()
    outside(shirt, tree, 0.006)
    around(shirt, (tree, over), 0.010, 1.0)
    at = np.array([v.co for v in shirt.data.vertices])
    drop(shirt, full, falloff(at[:, 2], 1.41, 1.45), 36)
    outside(shirt, tree, 0.005)
    smooth(shirt, 2)
    even(shirt)
    outside(shirt, tree, 0.006)
    around(shirt, (tree, over), 0.010, 1.0)
    trim(shirt, (lambda c: abs(c.x) > 0.15, lambda c: c.z > 1.4))
    hem(shirt, 0.012)
    weigh(shirt, full)
    finish(shirt, "Shirt", 9000)

    # Socks to below the knee, over the shin pads.
    socks = copy(full, "socks")
    def work(bm):
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.calc_center_median().z > 0.60], context="FACES")
        for _, s, sign in SIDES:
            cut(bm, leg[s][1].lerp(leg[s][2], 0.10), -shin[s], is_leg(sign))
        cut(bm, (0, 0, 0.055), (0, 0, -1))
        largest(bm, 2)
    edit(socks, work)
    smooth(socks, 6)
    outside(socks, tree, 0.004)
    even(socks)
    trim(socks, (lambda c: c.z > 0.3, lambda c: False))
    hem(socks, 0.008)
    finish(socks, "Socks", 2200)

    # What shows of the skin. The picture of the body holds his socks; ours are longer.
    skin = copy(full, "skin")
    def work(bm):
        layer = bm.loops.layers.uv.active
        gone = []
        for f in bm.faces:
            c = f.calc_center_median()
            s = "l" if c.x > 0 else "r"
            on_arm = is_arm(1 if s == "l" else -1)(c) and c.z < 1.42 and (c - arm[s][0]).dot(along[s]) > 0.40 * 0.27
            on_leg = 0.43 < c.z < 0.74 and abs(c.x) < 0.3
            if f.loops[0][layer].uv.x < 1 or not (on_arm or on_leg):
                gone.append(f)
        bmesh.ops.delete(bm, geom=gone, context="FACES")
    edit(skin, work)
    for d in skin.data.uv_layers[0].data:
        d.uv.x -= 1
    finish(skin, "Skin", 9000)

    # The head without what nobody sees from outside.
    eyes = copy(face, "eyes")
    names = [m.name for m in face.data.materials]
    def keep(wanted):
        def work(bm):
            bmesh.ops.delete(bm, geom=[f for f in bm.faces if not wanted(names[f.material_index])], context="FACES")
        return work
    edit(face, keep(lambda n: n.startswith("Fbx Default")))
    edit(eyes, keep(lambda n: "eyeLeft" in n or "eyeRight" in n))
    # Under the shirt there is no second chest.
    edit(face, lambda bm: bmesh.ops.delete(bm, geom=[f for f in bm.faces if f.calc_center_median().z < 1.40 and abs(f.calc_center_median().x) > 0.06
                                                     or abs(f.calc_center_median().x) > 0.115], context="FACES"))
    finish(face, "Head", 5200)
    finish(eyes, "Eyes", 500)
    # Boots are shorter and slimmer than running shoes. The simulator's foot ends 18 cm ahead of the ankle.
    for v in shoes.data.vertices:
        ankle = leg["l" if v.co.x > 0 else "r"][2]
        low = 1 - float(falloff(v.co.z, 0.03, 0.085))
        v.co.y = ankle.y + (v.co.y - ankle.y) * (1 - (0.19 if v.co.y < ankle.y else 0.) * low)
        middle = ankle.x + (ankle.y - v.co.y) * 0.13 * (1 if v.co.x > 0 else -1)
        v.co.x = middle + (v.co.x - middle) * (1 - 0.08 * low)
    finish(shoes, "Shoes", 4200)

    bpy.data.objects.remove(full)
    parts = [skin, face, eyes, shirt, shorts, socks, shoes]
    active(parts[0])
    for p in parts:
        p.select_set(True)
    bpy.ops.object.join()
    player = bpy.context.view_layer.objects.active
    player.name = player.data.name = "Kellan"

    # In centimetres, as Unreal has it.
    grow = lambda p: (Vector(p) + Vector((0, 0, LIFT))) * SCALE * 100
    for v in player.data.vertices:
        v.co = grow(v.co)
    heads = {n: grow(joints[at] if isinstance(at, str) else at) for n, (at, _) in BONES.items()}
    for side, _, _ in SIDES:
        foot, ball = heads[side + "Foot"], heads[side + "ToeBase"]
        ball.y = foot.y + (ball.y - foot.y) * BALL
    give_out(player, heads, "Kellan")


if __name__ == "__main__":
    main()
