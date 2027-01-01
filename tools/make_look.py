"""Make the materials of the Unreal client: grass, paint, stands, crowd, boards and kit.

Runs inside the editor; tools/make_look.ps1 starts it. What it makes goes to
Content/Look and is part of the repository. Change a material here, not in the editor.
Photographed surfaces and the sky are free of rights (CC0); tools/make_look.ps1 says where
they come from and fetches them when they are not in Content/Look yet.
"""
import os
import sys

import unreal

FOLDER = "/Game/Look"
LIBRARY = unreal.MaterialEditingLibrary
PROPERTY = unreal.MaterialProperty
KINDS = unreal.CustomMaterialOutputType
SAMPLE = unreal.MaterialSamplerType

# Smooth noise of one value a metre. A custom node cannot hold plain functions.
NOISE = """
struct FNoise
{
    float Hash(float2 q) { q = frac(q * float2(0.1031, 0.1030)); q += dot(q, q.yx + 33.33); return frac((q.x + q.y) * q.x); }
    float At(float2 q)
    {
        float2 i = floor(q), f = frac(q);
        f = f * f * (3. - 2. * f);
        return lerp(lerp(Hash(i), Hash(i + float2(1, 0)), f.x), lerp(Hash(i + float2(0, 1)), Hash(i + 1.), f.x), f.y);
    }
    /* Detail finer than a pixel fades to its mean. */
    float Fine(float2 q, float w) { return lerp(At(q), 0.5, saturate(w * 1.6 - 0.3)); }
} noise;
float2 p = P.xy * 0.01;
float w = max(length(ddx(p)), length(ddy(p)));
"""

GRASS = NOISE + """
float2 a = abs(p);
float broad = noise.At(p * 0.11 + 7.) * 0.6 + noise.At(p * 0.37) * 0.4;
float tuft = noise.Fine(p * 3.1, w * 3.1);

/* A photograph of lawn, 1.6 m wide. Laid a second time, turned, in patches so that it does not repeat. */
float2 first = p / 1.6, second = float2(p.x * 0.799 - p.y * 0.602, p.x * 0.602 + p.y * 0.799) / 1.6 + 0.37;
float patch = smoothstep(0.35, 0.65, noise.At(p * 0.9 + 3.));
float3 lawn = lerp(Texture2DSample(Photo, PhotoSampler, first).rgb, Texture2DSample(Photo, PhotoSampler, second).rgb, patch);
float2 lean = UnpackNormalMap(Texture2DSample(Relief, ReliefSampler, first)).xy;
float2 other = UnpackNormalMap(Texture2DSample(Relief, ReliefSampler, second)).xy;
lean = lerp(lean, float2(other.x * 0.799 + other.y * 0.602, other.y * 0.799 - other.x * 0.602), patch);

/* Mown bands: the blades lean away from us or towards us. */
float2 reach = Half.xy + 3.;
float s = (p.x + reach.x) / (2. * reach.x) * 20.;
float band = abs(frac(s * 0.5) * 2. - 1.) - 0.5;
float edge = max(fwidth(s), 0.03);
band = smoothstep(-edge, edge, band + (tuft - 0.5) * 0.05);
float inside = step(a.x, reach.x) * step(a.y, reach.y);

float3 c = lerp(float3(0.050, 0.118, 0.018), float3(0.078, 0.165, 0.026), band);
c = lerp(float3(0.045, 0.098, 0.018), c, inside);
/* The photograph gives the blades, its mean is taken out to keep the colour of the bands. */
c *= (0.90 + 0.22 * broad + 0.22 * tuft) * lawn / float3(0.1326, 0.2359, 0.0260);

/* Worn in front of the goals and where the keeper stands. */
float2 mouth = float2(Half.x - a.x - 3.2, p.y) / float2(3.6, 4.6);
float2 spot = float2(Half.x - a.x - 11., p.y) / 0.7;
float worn = exp(-dot(mouth, mouth)) * 0.75 + exp(-dot(spot, spot)) * 0.5 + exp(-dot(p, p) / 1.2) * 0.35;
worn = saturate(worn * (0.35 + broad + tuft * 0.7) - 0.12) * inside;
c = lerp(c, float3(0.155, 0.145, 0.052) * (0.7 + 0.5 * tuft), worn * 0.65);

Rough = 0.92;
Bump = normalize(float3(lean.x + (band - 0.5) * 0.10 * inside, lean.y, 1.));
return c;
"""

PAINT = NOISE + """
/* Chalk on the tips of the blades, grass between them. */
float tuft = noise.Fine(p * 6., w * 6.);
float blade = noise.Fine(float2(p.x * 21., p.y * 34.), w * 34.);
return lerp(float3(0.10, 0.17, 0.05), float3(0.78, 0.80, 0.74), saturate(0.25 + 0.75 * blade + 0.45 * tuft));
"""

CONCRETE = NOISE + """
/* Worn concrete, 2.5 m wide, laid on from above or from the side. */
float3 q = P * 0.01;
float3 n = normalize(N) * Front, size = abs(n);
float3 u = size.z > 0.7 ? float3(1, 0, 0) : size.x > size.y ? float3(0, 1, 0) : float3(1, 0, 0);
float3 v = size.z > 0.7 ? float3(0, 1, 0) : float3(0, 0, 1);
float2 at = float2(dot(q, u), dot(q, v)) / 2.5;
float2 lean = UnpackNormalMap(Texture2DSample(Relief, ReliefSampler, at)).xy;
Bump = normalize(n + lean.x * u + lean.y * v);
Rough = lerp(0.6, 1., Texture2DSample(Gloss, GlossSampler, at).r);
float stain = noise.At(float2(q.x + q.y, q.z) * 0.7);
return Dim * Tint * (0.8 + 0.4 * stain) * Texture2DSample(Photo, PhotoSampler, at).rgb / 0.0923;
"""

SKY = """
/* Below the horizon the picture is made up. There is only the far edge of the grass. */
float3 d = normalize(-Eye);
d.z = max(d.z, 0.01);
/* Turned so that its sun is where the light comes from. */
return Glow * TextureCubeSampleLevel(Photo, PhotoSampler, float3(d.x * Turn.x - d.y * Turn.y, d.x * Turn.y + d.y * Turn.x, d.z), 0.).rgb;
"""

CROWD_MOVE = """
/* Everybody sways a little. Supporters of a side that has scored jump. */
float joy = Side < 0.25 ? Joy.x : Side > 0.75 ? Joy.y : 0.;
float beat = Beat * 6.283;
float up = abs(sin(Clock * (6.5 + Beat * 1.8) + beat)) * 30. + 14. * step(40., H);
return float3(0., sin(Clock * 1.3 + beat) * 0.018 * H, joy * up);
"""

CROWD = """
float3 skin = lerp(float3(0.55, 0.33, 0.22), float3(0.10, 0.055, 0.035), Tone);
float3 hair = lerp(float3(0.20, 0.12, 0.06), float3(0.012, 0.010, 0.010), saturate(Tone * 2.5 + 0.2));
float3 legs = lerp(float3(0.02, 0.03, 0.06), float3(0.10, 0.09, 0.07), frac(Tone * 7.3));
return Dim * (Part < 0.125 ? Shirt : Part < 0.375 ? skin : Part < 0.625 ? hair : legs);
"""

BOARD = """
/* A new page slides in now and then. */
float page = floor(Clock / 9.) + smoothstep(0., 1., min(1., fmod(Clock, 9.)));
return float2(UV.x + page * 0.37, UV.y);
"""

# Where things are on a player is told by the model at rest: facing +Y, left at +X, centimetres.
KIT = """
float away = max(length(ddx(UV)), length(ddy(UV)));
float2 thread = UV * 900.;
float fine = 1. - saturate(away * 900. * 0.6 - 0.2);
float weave = (sin(thread.x * 6.283) * sin(thread.y * 6.283)) * fine;
float3 c = Color.rgb;
float side = abs(N.x);
float x = abs(At.x);
float soft = max(fwidth(At.z), 0.15);
/* Centimetres to the sleeve, leg or sock that ends here, and to the collar. The importer turns V over. */
float2 hem = float2(Edge.x, 1. - Edge.y);
float2 fuzz = max(fwidth(hem), 0.1);
float ends = (1. - smoothstep(Stripe - fuzz.x, Stripe + fuzz.x, hem.x)) * step(0.01, Stripe);
if (Part < 0.5)
{
    float trim = smoothstep(0.80, 0.86, side) * step(x, 24.) * step(At.z, 128.);
    if (Stripe > 0.)
    {
        /* A line down the side seam, instead of a panel. */
        float seam = max(fwidth(At.y), 0.1);
        trim = (1. - smoothstep(1.1 - seam, 1.1 + seam, abs(At.y + 1.))) * step(10., x) * step(x, 24.) * step(At.z, 128.);
        trim = max(trim, max(ends, 1. - smoothstep(2.2 - fuzz.y, 2.2 + fuzz.y, hem.y)));
    }
    else
    {
        trim = max(trim, smoothstep(Cuff - 3.2, Cuff - 3.0, x));
        trim = max(trim, smoothstep(Collar - soft, Collar + soft, At.z + x * 0.35) * step(x, 14.));
    }
    /* A faint broad stripe in the cloth itself. */
    c *= 1. - 0.10 * step(0.5, frac(At.x / 9. + 0.25)) * step(x, 24.);
    c = lerp(c, Trim.rgb, trim);
    bool back = N.y < 0.;
    float2 size = float2(13., 25.);
    float2 from = float2(-At.x, Back - At.z);
    float2 cell = from / size;
    float two = Number >= 10. ? 1. : 0.;
    cell.x += 0.5 + 0.5 * two;
    if (back && cell.x > 0. && cell.x < 1. + two && abs(cell.y) < 0.5)
    {
        float digit = two > 0. && cell.x < 1. ? floor(Number / 10.) : fmod(Number, 10.);
        float2 uv = float2((digit + 0.12 + 0.76 * frac(cell.x)) / 10., cell.y + 0.5);
        float ink = Digits.SampleGrad(DigitsSampler, uv, ddx(from) / size * float2(0.076, 1.), ddy(from) / size * float2(0.076, 1.)).r;
        c = lerp(c, Ink.rgb, smoothstep(0.35, 0.65, ink));
    }
}
else if (Part < 1.5)
{
    c = lerp(c, Trim.rgb, max(ends, smoothstep(0.86, 0.90, side) * step(Stripe, 0.)));
}
else if (Part < 2.5)
{
    float top = At.z - Hoop;
    c = lerp(c, Trim.rgb, Stripe > 0. ? ends : smoothstep(-soft, soft, top) * (1. - smoothstep(2.5 - soft, 2.5 + soft, top)));
}
else if (Stripe > 0.)
{
    /* The sole. */
    c = lerp(Trim.rgb, c, smoothstep(2.2 - soft, 2.2 + soft, At.z));
}
/* Loose threads catch the light where the cloth turns away. */
float rim = pow(1. - saturate(dot(Eye, Facing)), 3.);
Rough = Roughness;
Weave = float3(weave * 0.10, weave * 0.10, 0.);
return c * (1. + 0.06 * weave) + rim * 0.10 * (c + 0.04) * (Part < 2.5 ? 1. : 0.);
"""


def made(material, kind, **values):
    node = LIBRARY.create_material_expression(material, kind, 0, 0)
    for name, value in values.items():
        node.set_editor_property(name, value)
    return node


def picture(material, name, asset, kind):
    return made(material, unreal.MaterialExpressionTextureObjectParameter, parameter_name=name,
                texture=unreal.load_asset(FOLDER + "/" + asset), sampler_type=kind)


def scalar(material, name, value=0.):
    return made(material, unreal.MaterialExpressionScalarParameter, parameter_name=name, default_value=value)


def vector(material, name, *value):
    node = made(material, unreal.MaterialExpressionVectorParameter, parameter_name=name, default_value=unreal.LinearColor(*value))
    return node, "RGB"


def code(material, text, output, inputs, extra=()):
    node = made(material, unreal.MaterialExpressionCustom, code=text, output_type=output)
    names = []
    for name in inputs:
        pin = unreal.CustomInput()
        pin.set_editor_property("input_name", name)
        names.append(pin)
    node.set_editor_property("inputs", names)
    outs = []
    for name, kind in extra:
        out = unreal.CustomOutput()
        out.set_editor_property("output_name", name)
        out.set_editor_property("output_type", kind)
        outs.append(out)
    node.set_editor_property("additional_outputs", outs)
    for name, source in inputs.items():
        source, pin = source if isinstance(source, tuple) else (source, "")
        link(source, pin, node, name)
    return node


def link(source, pin, target, name):
    if not LIBRARY.connect_material_expressions(source, pin, target, name):
        fail("%s has no way from '%s' to '%s'" % (target.get_outer().get_name(), pin, name))


def put(source, pin, where):
    if not LIBRARY.connect_material_property(source, pin, where):
        fail("%s: no output '%s'" % (source.get_outer().get_name(), pin))


def fail(message):
    unreal.log_error(message)
    sys.exit(1)


def begin(name):
    path = FOLDER + "/" + name
    if unreal.EditorAssetLibrary.does_asset_exist(path):
        unreal.EditorAssetLibrary.delete_asset(path)
    return unreal.AssetToolsHelpers.get_asset_tools().create_asset(name, FOLDER, unreal.Material, unreal.MaterialFactoryNew())


def end(material):
    LIBRARY.recompile_material(material)
    if not unreal.EditorAssetLibrary.save_loaded_asset(material, False):
        fail("%s could not be saved" % material.get_name())
    unreal.log("LOOK made " + material.get_name())


def constant(material, value, where):
    put(made(material, unreal.MaterialExpressionConstant, r=value), "", where)


def place(material):
    """Where a point is in the world, in centimetres. A stadium is small enough for plain numbers."""
    world = made(material, unreal.MaterialExpressionWorldPosition)
    near = made(material, unreal.MaterialExpressionTruncateLWC)
    link(world, "", near, "")
    return near


def through(material, source, pin=""):
    """Worked out at the corners, as some things are known only there."""
    node = made(material, unreal.MaterialExpressionVertexInterpolator)
    link(source, pin, node, "")
    return node


def fetched():
    """Takes in the photographs that tools/make_look.ps1 has downloaded just now."""
    Compression = unreal.TextureCompressionSettings
    for name, kind, colours in (
            ("GrassColor", Compression.TC_DEFAULT, True), ("GrassNormal", Compression.TC_NORMALMAP, False),
            ("ConcreteColor", Compression.TC_DEFAULT, True), ("ConcreteNormal", Compression.TC_NORMALMAP, False),
            ("ConcreteRough", Compression.TC_MASKS, False), ("DaySky", Compression.TC_HDR_COMPRESSED, False)):
        source = os.environ.get("FOOTBALL_" + name.upper())
        if source:
            task = unreal.AssetImportTask()
            for key, value in (("filename", source), ("destination_path", FOLDER), ("destination_name", name),
                               ("automated", True), ("replace_existing", True), ("save", False)):
                task.set_editor_property(key, value)
            unreal.AssetToolsHelpers.get_asset_tools().import_asset_tasks([task])
        texture = unreal.load_asset(FOLDER + "/" + name)
        if not texture:
            fail(name + " is missing")
        if source:
            texture.set_editor_property("compression_settings", kind)
            texture.set_editor_property("srgb", colours)
            if not unreal.EditorAssetLibrary.save_loaded_asset(texture, False):
                fail(name + " could not be saved")
            unreal.log("LOOK took in %s, %s" % (name, texture.get_class().get_name()))


def grass():
    material = begin("Grass")
    half = vector(material, "Half", 52.5, 34., 0., 0.)
    node = code(material, GRASS, KINDS.CMOT_FLOAT3, {
        "P": place(material), "Half": half,
        "Photo": picture(material, "Photo", "GrassColor", SAMPLE.SAMPLERTYPE_COLOR),
        "Relief": picture(material, "Relief", "GrassNormal", SAMPLE.SAMPLERTYPE_NORMAL)},
                [("Rough", KINDS.CMOT_FLOAT1), ("Bump", KINDS.CMOT_FLOAT3)])
    put(node, "return", PROPERTY.MP_BASE_COLOR)
    put(node, "Rough", PROPERTY.MP_ROUGHNESS)
    put(node, "Bump", PROPERTY.MP_NORMAL)
    constant(material, 0.15, PROPERTY.MP_SPECULAR)
    end(material)


def paint():
    material = begin("Paint")
    put(code(material, PAINT, KINDS.CMOT_FLOAT3, {"P": place(material)}), "", PROPERTY.MP_BASE_COLOR)
    constant(material, 0.85, PROPERTY.MP_ROUGHNESS)
    constant(material, 0.2, PROPERTY.MP_SPECULAR)
    end(material)


def concrete():
    material = begin("Concrete")
    tint = made(material, unreal.MaterialExpressionVertexColor)
    node = code(material, CONCRETE, KINDS.CMOT_FLOAT3, {
        "P": place(material), "Tint": (tint, ""), "Dim": scalar(material, "Dim", 1.),
        "N": made(material, unreal.MaterialExpressionVertexNormalWS), "Front": made(material, unreal.MaterialExpressionTwoSidedSign),
        "Photo": picture(material, "Photo", "ConcreteColor", SAMPLE.SAMPLERTYPE_COLOR),
        "Relief": picture(material, "Relief", "ConcreteNormal", SAMPLE.SAMPLERTYPE_NORMAL),
        "Gloss": picture(material, "Gloss", "ConcreteRough", SAMPLE.SAMPLERTYPE_MASKS)},
        [("Rough", KINDS.CMOT_FLOAT1), ("Bump", KINDS.CMOT_FLOAT3)])
    put(node, "return", PROPERTY.MP_BASE_COLOR)
    put(node, "Rough", PROPERTY.MP_ROUGHNESS)
    put(node, "Bump", PROPERTY.MP_NORMAL)
    material.set_editor_property("tangent_space_normal", False)
    constant(material, 0.2, PROPERTY.MP_SPECULAR)
    material.set_editor_property("two_sided", True)
    end(material)


def sky():
    material = begin("Sky")
    material.set_editor_property("shading_model", unreal.MaterialShadingModel.MSM_UNLIT)
    material.set_editor_property("two_sided", True)
    material.set_editor_property("is_sky", True)
    put(code(material, SKY, KINDS.CMOT_FLOAT3, {
        "Eye": made(material, unreal.MaterialExpressionCameraVectorWS), "Glow": scalar(material, "Glow", 1.),
        "Turn": vector(material, "Turn", 1., 0., 0., 0.),
        "Photo": picture(material, "Photo", "DaySky", SAMPLE.SAMPLERTYPE_LINEAR_COLOR)}), "", PROPERTY.MP_EMISSIVE_COLOR)
    end(material)


def crowd():
    material = begin("Crowd")
    own = {}
    for index, name in enumerate(("R", "G", "B", "Beat", "Side", "Tone")):
        own[name] = made(material, unreal.MaterialExpressionPerInstanceCustomData, data_index=index, const_default_value=0.5)
    shirt = code(material, "return float3(R, G, B);", KINDS.CMOT_FLOAT3, {k: own[k] for k in "RGB"})
    part = made(material, unreal.MaterialExpressionTextureCoordinate)
    split = code(material, "return UV.x;", KINDS.CMOT_FLOAT1, {"UV": part})
    look = code(material, CROWD, KINDS.CMOT_FLOAT3, {
        "Shirt": through(material, shirt), "Tone": through(material, own["Tone"]), "Part": split,
        "Dim": scalar(material, "Dim", 1.)})
    put(look, "", PROPERTY.MP_BASE_COLOR)
    height = code(material, "return UV.y;", KINDS.CMOT_FLOAT1, {"UV": part})
    move = code(material, CROWD_MOVE, KINDS.CMOT_FLOAT3, {
        "Side": own["Side"], "Beat": own["Beat"], "H": height,
        "Clock": scalar(material, "Clock"), "Joy": vector(material, "Joy", 0., 0., 0., 0.)})
    put(move, "", PROPERTY.MP_WORLD_POSITION_OFFSET)
    constant(material, 0.9, PROPERTY.MP_ROUGHNESS)
    constant(material, 0.1, PROPERTY.MP_SPECULAR)
    LIBRARY.set_material_usage(material, unreal.MaterialUsage.MATUSAGE_INSTANCED_STATIC_MESHES)
    end(material)


def board():
    material = begin("Board")
    uv = code(material, BOARD, KINDS.CMOT_FLOAT2, {
        "UV": made(material, unreal.MaterialExpressionTextureCoordinate), "Clock": scalar(material, "Clock")})
    words = made(material, unreal.MaterialExpressionTextureSampleParameter2D, parameter_name="Words",
                 texture=unreal.load_asset("/Engine/EngineResources/DefaultTexture"))
    link(uv, "", words, "UVs")
    front = made(material, unreal.MaterialExpressionTwoSidedSign)
    glow = code(material, "return Words * Glow * saturate(Front);", KINDS.CMOT_FLOAT3, {
        "Words": (words, "RGB"), "Glow": scalar(material, "Glow", 1.), "Front": front})
    put(glow, "", PROPERTY.MP_EMISSIVE_COLOR)
    constant(material, 0.02, PROPERTY.MP_BASE_COLOR)
    constant(material, 0.5, PROPERTY.MP_ROUGHNESS)
    material.set_editor_property("two_sided", True)
    end(material)


def kit():
    material = begin("Kit")
    rest = through(material, made(material, unreal.MaterialExpressionPreSkinnedPosition))
    turned = through(material, made(material, unreal.MaterialExpressionPreSkinnedNormal))
    digits = made(material, unreal.MaterialExpressionTextureObjectParameter, parameter_name="Digits",
                  texture=unreal.load_asset("/Engine/EngineResources/Black"))
    uv = made(material, unreal.MaterialExpressionTextureCoordinate)
    node = code(material, KIT, KINDS.CMOT_FLOAT3, {
        "At": rest, "N": turned, "UV": uv, "Digits": digits,
        "Color": vector(material, "Color", 1., 1., 1., 1.), "Trim": vector(material, "Trim", 1., 1., 1., 1.),
        "Ink": vector(material, "Ink", 1., 1., 1., 1.),
        "Part": scalar(material, "Part"), "Number": scalar(material, "Number", 1.),
        "Roughness": scalar(material, "Roughness", 0.8),
        "Cuff": scalar(material, "Cuff", 70.), "Collar": scalar(material, "Collar", 150.), "Hoop": scalar(material, "Hoop", 40.),
        "Back": scalar(material, "Back", 124.), "Stripe": scalar(material, "Stripe"),
        "Edge": made(material, unreal.MaterialExpressionTextureCoordinate, coordinate_index=1),
        "Eye": made(material, unreal.MaterialExpressionCameraVectorWS),
        "Facing": made(material, unreal.MaterialExpressionVertexNormalWS)},
        [("Rough", KINDS.CMOT_FLOAT1), ("Weave", KINDS.CMOT_FLOAT3)])
    put(node, "return", PROPERTY.MP_BASE_COLOR)
    put(node, "Rough", PROPERTY.MP_ROUGHNESS)
    folds = made(material, unreal.MaterialExpressionTextureSampleParameter2D, parameter_name="Folds",
                 texture=unreal.load_asset("/Engine/EngineMaterials/DefaultNormal"),
                 sampler_type=unreal.MaterialSamplerType.SAMPLERTYPE_NORMAL)
    both = code(material, "return normalize(float3(Folds.xy * 1.15 + Weave.xy, Folds.z));", KINDS.CMOT_FLOAT3,
                {"Folds": (folds, "RGB"), "Weave": (node, "Weave")})
    put(both, "", PROPERTY.MP_NORMAL)
    constant(material, 0.2, PROPERTY.MP_SPECULAR)
    LIBRARY.set_material_usage(material, unreal.MaterialUsage.MATUSAGE_SKELETAL_MESH)
    end(material)


fetched()
for make in (grass, paint, concrete, sky, crowd, board, kit):
    make()
