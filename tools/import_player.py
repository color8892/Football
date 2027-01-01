"""Import the local character model into the Unreal client.

Runs inside the editor; tools/import_player.ps1 starts it. The model is not part
of the repository, so everything lands in Content/Local, which git ignores.
Without it the client shows its simple figures.
"""
import os
import sys

import unreal

FOLDER = "/Game/Local/Player"
NAME = "Player"
TEXTURE_SIZE = 2048
# The pieces of the model in the order of the file. FootBall.Body.Skin checks it.
PARTS = ("Body", "Eyelashes", "Hair", "Shirt", "Shoes", "Shorts", "Socks")


def fail(message):
    unreal.log_error(message)
    sys.exit(1)


def bring_in(source):
    pipeline = unreal.InterchangeGenericAssetsPipeline()
    pipeline.use_source_name_for_asset = False
    pipeline.asset_name = NAME
    common = pipeline.common_meshes_properties
    common.keep_sections_separate = True
    common.recompute_normals = False
    pipeline.common_skeletal_meshes_and_animations_properties.import_only_animations = False
    meshes = pipeline.mesh_pipeline
    meshes.import_static_meshes = False
    meshes.create_physics_asset = False
    meshes.import_morph_targets = False
    pipeline.animation_pipeline.import_animations = False
    task = unreal.ImportAssetParameters()
    task.is_automated = True
    task.replace_existing = True
    task.override_pipelines = [unreal.SoftObjectPath(pipeline.get_path_name())]
    manager = unreal.InterchangeManager.get_interchange_manager_scripted()
    if not manager.import_asset(FOLDER, manager.create_source_data(source), task):
        fail("The model could not be imported: " + source)


def node(material, kind, x, y, **values):
    made = unreal.MaterialEditingLibrary.create_material_expression(material, kind, x, y)
    for name, value in values.items():
        made.set_editor_property(name, value)
    return made


def make_material(name, normal, diffuse=None, masked=False):
    """A colour, over a picture when there is one, with the folds of the model."""
    library = unreal.MaterialEditingLibrary
    tools = unreal.AssetToolsHelpers.get_asset_tools()
    material = tools.create_asset(name, FOLDER, unreal.Material, unreal.MaterialFactoryNew())
    color = node(material, unreal.MaterialExpressionVectorParameter, -600, 0,
                 parameter_name="Color", default_value=unreal.LinearColor(1, 1, 1, 1))
    if diffuse:
        picture = node(material, unreal.MaterialExpressionTextureSample, -900, 200, texture=diffuse)
        both = node(material, unreal.MaterialExpressionMultiply, -300, 0)
        library.connect_material_expressions(color, "", both, "A")
        library.connect_material_expressions(picture, "RGB", both, "B")
        library.connect_material_property(both, "", unreal.MaterialProperty.MP_BASE_COLOR)
        if masked:
            material.set_editor_property("blend_mode", unreal.BlendMode.BLEND_MASKED)
            material.set_editor_property("opacity_mask_clip_value", 0.4)
            material.set_editor_property("two_sided", True)
            library.connect_material_property(picture, "A", unreal.MaterialProperty.MP_OPACITY_MASK)
    else:
        library.connect_material_property(color, "", unreal.MaterialProperty.MP_BASE_COLOR)
    rough = node(material, unreal.MaterialExpressionScalarParameter, -600, 500,
                 parameter_name="Roughness", default_value=0.85)
    library.connect_material_property(rough, "", unreal.MaterialProperty.MP_ROUGHNESS)
    shine = node(material, unreal.MaterialExpressionConstant, -600, 600, r=0.2)
    library.connect_material_property(shine, "", unreal.MaterialProperty.MP_SPECULAR)
    folds = node(material, unreal.MaterialExpressionTextureSample, -900, 700, texture=normal,
                 sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_NORMAL)
    library.connect_material_property(folds, "RGB", unreal.MaterialProperty.MP_NORMAL)
    library.set_material_usage(material, unreal.MaterialUsage.MATUSAGE_SKELETAL_MESH)
    library.recompile_material(material)
    return material


def main():
    source = os.environ.get("FOOTBALL_MODEL", "")
    if not os.path.isfile(source):
        fail("No model file at '%s'" % source)
    library = unreal.EditorAssetLibrary
    if library.does_directory_exist(FOLDER):
        library.delete_directory(FOLDER)
    bring_in(os.path.abspath(source))
    mesh = library.load_asset(FOLDER + "/" + NAME)
    if not isinstance(mesh, unreal.SkeletalMesh) or len(mesh.materials) != len(PARTS):
        fail("This is not the expected model: it needs the parts " + ", ".join(PARTS))

    pictures = {}
    for name in ("1001_Diffuse", "1001_Normal", "1002_Diffuse", "1002_Normal"):
        pictures[name] = library.load_asset("%s/Ch38_%s" % (FOLDER, name))
        pictures[name].set_editor_property("max_texture_size", TEXTURE_SIZE)
    cloth = make_material("Cloth", pictures["1001_Normal"])
    skin = make_material("Skin", pictures["1001_Normal"], pictures["1001_Diffuse"])
    hair = make_material("Hair", pictures["1002_Normal"], pictures["1002_Diffuse"], True)
    slots = []
    for slot, part in zip(mesh.materials, PARTS):
        unreal.log("PLAYER %s is %s" % (slot.material_slot_name, part))
        slots.append(unreal.SkeletalMaterial(
            material_interface={"Body": skin, "Hair": hair, "Eyelashes": hair}.get(part, cloth),
            material_slot_name=part))
    mesh.set_editor_property("materials", slots)
    # Somebody lying down or diving reaches far beyond the standing model.
    for side in ("positive_bounds_extension", "negative_bounds_extension"):
        mesh.set_editor_property(side, unreal.Vector(120, 180, 60))

    for unused in ("Ch38_body", "Ch38_hair", "Ch38_1001_Glossiness", "Ch38_1001_Specular"):
        library.delete_asset("%s/%s" % (FOLDER, unused))
    if not library.save_directory(FOLDER, only_if_is_dirty=False):
        fail("The imported files could not be saved")
    unreal.log("PLAYER imported %d files to %s" % (len(library.list_assets(FOLDER)), FOLDER))


main()
