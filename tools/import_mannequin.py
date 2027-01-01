"""Bring the faceless mannequin of Epic's Game Animation Sample into the Unreal client.

Runs inside the editor; tools/import_mannequin.ps1 starts it, once in a copy of the sample to get
him out, and once in the client to take in what tools/build_mannequin.py made of him.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import unreal

import import_kellan as kellan

SAMPLE = "/Game/Characters/UEFN_Mannequin/"
kellan.FOLDER = "/Game/Local/Mannequin"
LIBRARY = unreal.MaterialEditingLibrary

# Where the number goes is told by the model at rest: facing +Y, left at +X, centimetres.
LOOK = """
float3 c = lerp(Trim.rgb, Color.rgb, Surface.g);
c = lerp(c, Trim.rgb, Surface.b);
if (N.y < 0. && abs(At.x) < 16.)
{
    float2 size = float2(12., 23.);
    float2 from = float2(-At.x, Back - At.z);
    float2 cell = from / size;
    float two = Number >= 10. ? 1. : 0.;
    cell.x += 0.5 + 0.5 * two;
    if (cell.x > 0. && cell.x < 1. + two && abs(cell.y) < 0.5)
    {
        float digit = two > 0. && cell.x < 1. ? floor(Number / 10.) : fmod(Number, 10.);
        float2 uv = float2((digit + 0.12 + 0.76 * frac(cell.x)) / 10., cell.y + 0.5);
        float ink = Digits.SampleGrad(DigitsSampler, uv, ddx(from) / size * float2(0.076, 1.), ddy(from) / size * float2(0.076, 1.)).r;
        c = lerp(c, Ink.rgb, smoothstep(0.35, 0.65, ink));
    }
}
return c * Surface.r * 1.25;
"""


def export():
    options = unreal.FbxExportOption()
    options.level_of_detail = True
    options.export_morph_targets = False
    options.collision = False
    kellan.give(SAMPLE + "Meshes/SKM_UEFN_Mannequin", "source.fbx", options)
    for name, file in (("D", "T_Shade"), ("Mask_Bicolor", "T_Mask"), ("N", "T_Normal")):
        kellan.give(f"{SAMPLE}Textures/T_UEFN_Mannequin_{name}", file + ".png")


def take_in():
    mesh, names = kellan.model({"Mannequin"})
    Compression = unreal.TextureCompressionSettings
    surface = kellan.picture("Surface", "Surface.png", Compression.TC_MASKS, False)
    normal = kellan.picture("Normal", "T_Normal.png", Compression.TC_NORMALMAP, False)
    material = kellan.begin("Look")
    made = lambda kind, **values: kellan.made(material, kind, **values)
    colour = lambda name: (made(unreal.MaterialExpressionVectorParameter, parameter_name=name, default_value=unreal.LinearColor(1, 1, 1, 1)), "RGB")
    number = lambda name, value: (made(unreal.MaterialExpressionScalarParameter, parameter_name=name, default_value=value), "")

    def through(kind):
        """Worked out for each corner: a skinned mesh knows its rest pose only there."""
        node = made(unreal.MaterialExpressionVertexInterpolator)
        if not LIBRARY.connect_material_expressions(made(kind), "", node, ""):
            kellan.fail("No rest pose")
        return node, ""

    kellan.custom(material, LOOK, {
        "Surface": (made(unreal.MaterialExpressionTextureSample, texture=surface, sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_MASKS), "RGB"),
        "At": through(unreal.MaterialExpressionPreSkinnedPosition), "N": through(unreal.MaterialExpressionPreSkinnedNormal),
        "Color": colour("Color"), "Trim": colour("Trim"), "Ink": colour("Ink"), "Number": number("Number", 1), "Back": number("Back", 124),
        "Digits": (made(unreal.MaterialExpressionTextureObjectParameter, parameter_name="Digits", texture=unreal.load_asset("/Engine/EngineResources/Black")), "")})
    bumps = made(unreal.MaterialExpressionTextureSample, texture=normal, sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_NORMAL)
    LIBRARY.connect_material_property(bumps, "RGB", unreal.MaterialProperty.MP_NORMAL)
    kellan.end(material, 0.45, 0.4)
    mesh.set_editor_property("materials", [unreal.SkeletalMaterial(material_interface=material, material_slot_name=n) for n in names])
    kellan.finish(mesh)


if not kellan.WORK:
    kellan.fail("tools/import_mannequin.ps1 starts this")
export() if os.environ.get("FOOTBALL_KELLAN_STEP") == "export" else take_in()
