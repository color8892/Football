"""Bring Kellan in his football kit into the Unreal client.

Runs inside the editor; tools/import_kellan.ps1 starts it, once in a copy of Epic's sample to get
its models and pictures out, and once in the client to take in what tools/build_kellan.py made of
them. Everything stays in Content/Local, which git ignores.
"""
import os
import sys

import unreal

WORK = os.environ.get("FOOTBALL_KELLAN", "").replace("\\", "/")
SAMPLE = "/Game/MetaHumans/"
MODELS = {"face": SAMPLE + "Kellan/Face/Kellan_FaceMesh", "full": SAMPLE + "Common/Common/Mocap/m_med_nrw_body_mocap",
          "shoes": SAMPLE + "Common/Male/Medium/NormalWeight/Shoes/RunningShoes/m_med_nrw_shs_runningshoes_High"}
PICTURES = ["Body/Textures/T_Body_BaseColor", "Body/Textures/T_Body_Normal"]
PICTURES += [f"Face/Textures/T_HeadLOD{k}" for k in ("1_BaseColor", "3_BaseColor", "5_BaseColor", "3_Normal")]
FOLDER = "/Game/Local/Kellan"
PARTS = {"Skin", "Head", "Eyes", "Shirt", "Shorts", "Socks", "Shoes"}
# Each has half the triangles of the one before.
LEVELS = 4

LIBRARY = unreal.MaterialEditingLibrary
ASSETS = unreal.EditorAssetLibrary
PROPERTY = unreal.MaterialProperty

EYE = """
/* The eyeball is laid out around its front. */
float r = length(UV - 0.5);
float angle = atan2(UV.y - 0.5, UV.x - 0.5);
float3 white = lerp(float3(0.62, 0.55, 0.50), float3(0.45, 0.25, 0.20), smoothstep(0.20, 0.45, r));
float3 iris = float3(0.060, 0.028, 0.012) * (0.75 + 0.5 * frac(sin(floor(angle * 24.) * 12.9898) * 43758.5)) * lerp(0.9, 1.6, smoothstep(0.05, 0.13, r));
float3 c = lerp(iris, white, smoothstep(0.140, 0.155, r));
c *= lerp(0.35, 1., smoothstep(0.0, 0.02, abs(r - 0.147)));
return c * smoothstep(0.045, 0.055, r);
"""


def fail(message):
    unreal.log_error(message)
    sys.exit(1)


def export():
    for name, path in MODELS.items():
        options = unreal.FbxExportOption()
        options.level_of_detail = name != "full"
        options.export_morph_targets = False
        options.collision = False
        give(path, name + ".fbx", options)
    for path in PICTURES:
        give(SAMPLE + "Kellan/" + path, path.split("/")[-1] + ".png")


def give(path, file, options=None):
    asset = unreal.load_asset(path)
    if not asset:
        fail("The sample has no " + path)
    task = unreal.AssetExportTask()
    for key, value in (("object", asset), ("filename", f"{WORK}/{file}"), ("automated", True), ("prompt", False),
                       ("replace_identical", True), ("options", options)):
        if value is not None:
            task.set_editor_property(key, value)
    if not unreal.Exporter.run_asset_export_task(task):
        fail("Could not write " + file)


def picture(name, file, compression, colours, size=1024):
    task = unreal.AssetImportTask()
    for key, value in (("filename", f"{WORK}/{file}"), ("destination_path", FOLDER), ("destination_name", name),
                       ("automated", True), ("replace_existing", True), ("save", False)):
        task.set_editor_property(key, value)
    unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks([task])
    texture = unreal.load_asset(f"{FOLDER}/{name}")
    if not texture:
        fail("Could not take in " + file)
    texture.set_editor_property("compression_settings", compression)
    texture.set_editor_property("srgb", colours)
    texture.set_editor_property("max_texture_size", size)
    return texture


def made(material, kind, **values):
    node = LIBRARY.create_material_expression(material, kind, 0, 0)
    for name, value in values.items():
        node.set_editor_property(name, value)
    return node


def begin(name):
    return unreal.AssetToolsHelpers.get_asset_tools().create_asset(name, FOLDER, unreal.Material, unreal.MaterialFactoryNew())


def end(material, roughness, specular):
    rough = made(material, unreal.MaterialExpressionScalarParameter, parameter_name="Roughness", default_value=roughness)
    LIBRARY.connect_material_property(rough, "", PROPERTY.MP_ROUGHNESS)
    LIBRARY.connect_material_property(made(material, unreal.MaterialExpressionConstant, r=specular), "", PROPERTY.MP_SPECULAR)
    LIBRARY.set_material_usage(material, unreal.MaterialUsage.MATUSAGE_SKELETAL_MESH)
    LIBRARY.recompile_material(material)
    return material


def custom(material, text, inputs):
    node = made(material, unreal.MaterialExpressionCustom, code=text, output_type=unreal.CustomMaterialOutputType.CMOT_FLOAT3)
    pins = []
    for name in inputs:
        pin = unreal.CustomInput()
        pin.set_editor_property("input_name", name)
        pins.append(pin)
    node.set_editor_property("inputs", pins)
    for name, (source, out) in inputs.items():
        if not LIBRARY.connect_material_expressions(source, out, node, name):
            fail("No way to " + name)
    LIBRARY.connect_material_property(node, "", PROPERTY.MP_BASE_COLOR)


def skin(name, colour, normal):
    """The picture in the tone of the player. Its alpha says where hair is, which has its own."""
    material = begin(name)
    white = unreal.LinearColor(1, 1, 1, 1)
    photo = made(material, unreal.MaterialExpressionTextureSample, texture=colour)
    custom(material, "return Photo * lerp(Color, Hair, Mask);", {
        "Photo": (photo, "RGB"), "Mask": (photo, "A"),
        "Color": (made(material, unreal.MaterialExpressionVectorParameter, parameter_name="Color", default_value=white), "RGB"),
        "Hair": (made(material, unreal.MaterialExpressionVectorParameter, parameter_name="Hair", default_value=white), "RGB")})
    folds = made(material, unreal.MaterialExpressionTextureSample, texture=normal, sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_NORMAL)
    LIBRARY.connect_material_property(folds, "RGB", PROPERTY.MP_NORMAL)
    return end(material, 0.5, 0.35)


def model(parts):
    """The model with its bones, in an empty folder, and the names of its parts."""
    name = FOLDER.split("/")[-1]
    if ASSETS.does_directory_exist(FOLDER):
        ASSETS.delete_directory(FOLDER)
    pipeline = unreal.InterchangeGenericAssetsPipeline()
    pipeline.use_source_name_for_asset = False
    pipeline.asset_name = name
    pipeline.common_meshes_properties.keep_sections_separate = True
    pipeline.common_meshes_properties.recompute_normals = False
    pipeline.common_meshes_properties.recompute_tangents = True
    pipeline.mesh_pipeline.import_static_meshes = False
    pipeline.mesh_pipeline.create_physics_asset = False
    pipeline.mesh_pipeline.import_morph_targets = False
    pipeline.animation_pipeline.import_animations = False
    pipeline.material_pipeline.import_materials = False
    task = unreal.ImportAssetParameters()
    task.is_automated = True
    task.replace_existing = True
    task.override_pipelines = [unreal.SoftObjectPath(pipeline.get_path_name())]
    manager = unreal.InterchangeManager.get_interchange_manager_scripted()
    if not manager.import_asset(FOLDER, manager.create_source_data(f"{WORK}/{name}.fbx"), task):
        fail("The model could not be taken in")
    mesh = ASSETS.load_asset(f"{FOLDER}/{name}")
    names = [str(s.material_slot_name) for s in mesh.materials] if isinstance(mesh, unreal.SkeletalMesh) else []
    if set(names) != parts:
        fail(f"The model has the parts {names}")
    return mesh, names


def finish(mesh):
    # Somebody lying down or diving reaches far beyond the standing model.
    for side in ("positive_bounds_extension", "negative_bounds_extension"):
        mesh.set_editor_property(side, unreal.Vector(120, 180, 60))

    editor = unreal.get_editor_subsystem(unreal.SkeletalMeshEditorSubsystem)
    if not editor.regenerate_lod(mesh, LEVELS, False, False):
        fail("No simpler versions could be made")
    unreal.log("MODEL points at each distance: %s" % [editor.get_num_verts(mesh, i) for i in range(editor.get_lod_count(mesh))])
    if not ASSETS.save_directory(FOLDER, only_if_is_dirty=False):
        fail("Nothing could be saved")
    unreal.log(FOLDER + " taken in")


def take_in():
    mesh, names = model(PARTS)
    Compression = unreal.TextureCompressionSettings
    body = skin("Skin", picture("BodyColor", "BodyColor.png", Compression.TC_DEFAULT, True),
                picture("BodyNormal", "T_Body_Normal.png", Compression.TC_NORMALMAP, False))
    head = skin("Head", picture("HeadColor", "HeadColor.png", Compression.TC_DEFAULT, True),
                picture("HeadNormal", "T_HeadLOD3_Normal.png", Compression.TC_NORMALMAP, False))
    picture("Folds", "Folds.png", Compression.TC_NORMALMAP, False)
    eyes = begin("Eyes")
    custom(eyes, EYE, {"UV": (made(eyes, unreal.MaterialExpressionTextureCoordinate), "")})
    end(eyes, 0.12, 0.5)
    cloth = begin("Cloth")
    colour = made(cloth, unreal.MaterialExpressionVectorParameter, parameter_name="Color", default_value=unreal.LinearColor(1, 1, 1, 1))
    LIBRARY.connect_material_property(colour, "", PROPERTY.MP_BASE_COLOR)
    end(cloth, 0.8, 0.2)
    mesh.set_editor_property("materials", [unreal.SkeletalMaterial(
        material_interface={"Skin": body, "Head": head, "Eyes": eyes}.get(n, cloth), material_slot_name=n) for n in names])
    finish(mesh)


if __name__ == "__main__":
    if not WORK:
        fail("tools/import_kellan.ps1 starts this")
    export() if os.environ.get("FOOTBALL_KELLAN_STEP") == "export" else take_in()
