// The character-shading spec (openspec AE, specs/guacamole/character-shading)
// as one shader: each `@if` is one of tfbmulti2's feature bits, set per
// material key by `material.rs`'s specialize (`key.rs` names the defs). The
// remaster works it in linear light: the disc's colours arrive decoded (sRGB
// texture views, colours converted on the CPU), tints and vertex colours as
// stored, the directional sum on stored values into linear light after it
// adds (AG.286), and nothing is clamped on the way out.
//
// Lighting is in view space: the eye direction and the rim lookup are
// view-space by construction, and a turntable's rig is fixed to its camera.
// Every vector the uniform holds is view space, but for a level's lights
// (AG.21): with `misc.w` 1 the directional lights' travels and the point
// lights' positions are the world's, turned into view space by the view
// drawn for, so a camera that moves rewrites no material. With `misc.w` 2
// every light and the fog come off the scene's buffer instead, in the
// world's frame too, so a light the scripts move (AH.65) or a zone's
// transition (AS.148) rewrites one buffer.
//
// WESL flattens a block an `@if` holds into the block around it, so each
// such block's names are its own. The `CHAR_OFF_*` defs are AS.300's
// isolation switches (`character::isolate`), set only in a test-hooks build
// that asks for them.

import bevy_pbr::render::mesh_view_bindings::{view, lights};
import bevy_pbr::render::mesh_view_bindings as view_bindings;
import bevy_pbr::render::mesh_view_types;
import bevy_pbr::render::mesh_functions;
import bevy_pbr::render::shadows;
import bevy_pbr::render::skinning;

struct Character {
    light_travel: array<vec4<f32>, 3>,
    light_ambient: array<vec4<f32>, 3>,
    light_diffuse: array<vec4<f32>, 3>,
    light_specular: array<vec4<f32>, 3>,
    // Each light's ambient and diffuse as stored, what the directional sum
    // adds (AG.286).
    light_ambient_stored: array<vec4<f32>, 3>,
    light_diffuse_stored: array<vec4<f32>, 3>,
    point_position: array<vec4<f32>, 3>,
    point_colour: array<vec4<f32>, 3>,
    // x over (d + 0.001), y over (d + 0.001)^2.
    point_falloff: array<vec4<f32>, 3>,
    fog_colour: vec4<f32>,
    // x near, y far.
    fog_range: vec4<f32>,
    placement_tint: vec4<f32>,
    // RGB as stored and its amount.
    replace: vec4<f32>,
    // x the original's full shadow on stored values, y the power that takes
    // it into linear light (AG.23).
    shadow: vec4<f32>,
    // x the shadow mode, y the alpha test's reference.
    misc: vec4<f32>,
    // x layer 1's fixed alpha, y layer 2's, z layer 3's strength, w the rim's.
    fixed_alpha: vec4<f32>,
    // x the spec exponent, y the detail weight.
    layer1: vec4<f32>,
    layer2: vec4<f32>,
    // Over, add and multiply.
    layer2_weights: vec4<f32>,
    layer3_weights: vec4<f32>,
    rim_weights: vec4<f32>,
    // x the lookup's scale, y the colour/alpha split, z a multiply's strength.
    rim: vec4<f32>,
    material_tint: vec4<f32>,
    uv_u: array<vec4<f32>, 3>,
    uv_v: array<vec4<f32>, 3>,
    // An effect's own (AG.24): a grass shell's height up its stack, its
    // height map's and blade map's tilings and its blades' floor; a warp's
    // bend.
    effect: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> character: Character;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var colour_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var colour_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var normal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var normal_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var spec_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var spec_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var second_colour_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(8) var second_colour_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(9) var second_normal_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(10) var second_normal_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(11) var second_spec_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(12) var second_spec_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(13) var third_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(14) var third_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(15) var rim_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(16) var rim_sampler: sampler;

// A scene's lights and fog, as the uniform's arrays.
struct SceneLights {
    position: array<vec4<f32>, 3>,
    colour: array<vec4<f32>, 3>,
    falloff: array<vec4<f32>, 3>,
    travel: array<vec4<f32>, 3>,
    ambient: array<vec4<f32>, 3>,
    diffuse: array<vec4<f32>, 3>,
    specular: array<vec4<f32>, 3>,
    ambient_stored: array<vec4<f32>, 3>,
    diffuse_stored: array<vec4<f32>, 3>,
    fog_colour: vec4<f32>,
    fog_range: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(19) var<storage, read> scene_lights: SceneLights;

// What a part without vertex colours takes in their place.
const HALF_GREY: vec4<f32> = vec4<f32>(0.5, 0.5, 0.5, 1.0);
// Specular's floor, under the exponent.
const SPECULAR_FLOOR: f32 = 0.00001;

struct Vertex {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv0: vec2<f32>,
    @if(CHAR_UV1)
    @location(3) uv1: vec2<f32>,
    @if(CHAR_NORMAL_MAP)
    @location(4) tangent: vec4<f32>,
    @if(CHAR_VERTEX_COLOUR)
    @location(5) colour: vec4<f32>,
    @if(SKINNED)
    @location(6) joint_indices: vec4<u32>,
    @if(SKINNED)
    @location(7) joint_weights: vec4<f32>,
    @if(CHAR_UV2)
    @location(8) uv2: vec2<f32>,
}

// What the vertex stage interpolates to a pixel: only what the spec reads.
struct Interpolants {
    @builtin(position) clip_position: vec4<f32>,
    // View space.
    @location(0) position: vec3<f32>,
    // Unit length at each vertex; the fragment stage takes it as interpolated.
    @location(1) normal: vec3<f32>,
    // Sets 0 and 1 after their transforms.
    @location(2) uv01: vec4<f32>,
    @if(CHAR_NORMAL_MAP)
    @location(3) tangent: vec3<f32>,
    @if(CHAR_NORMAL_MAP)
    @location(4) bitangent: vec3<f32>,
    @if(CHAR_VERTEX_COLOUR)
    @location(5) colour: vec4<f32>,
    @if(CHAR_EYE)
    @location(6) eye: vec3<f32>,
    @if(CHAR_UV2)
    @location(7) uv2: vec2<f32>,
}

// A texture-coordinate set through its own 2x3 transform, numbered as the set.
fn uv_transform(index: u32, uv: vec2<f32>) -> vec2<f32> {
    let p = vec3<f32>(uv, 1.0);
    return vec2<f32>(dot(character.uv_u[index].xyz, p), dot(character.uv_v[index].xyz, p));
}

@vertex
fn vertex(v: Vertex) -> Interpolants {
    var out: Interpolants;
@if(SKINNED)
    let world_from_local = skinning::skin_model(v.joint_indices, v.joint_weights, v.instance_index);
@else
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);

    let world = world_from_local * vec4<f32>(v.position, 1.0);
    out.clip_position = view.clip_from_world * world;
    out.position = (view.view_from_world * world).xyz;

@if(SKINNED)
    let world_normal = skinning::skin_normals(world_from_local, v.normal);
@else
    let world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
    out.normal = normalize((view.view_from_world * vec4<f32>(world_normal, 0.0)).xyz);

@if(CHAR_NORMAL_MAP) {
    let world_tangent = mesh_functions::mesh_tangent_local_to_world(
        world_from_local,
        v.tangent,
        v.instance_index,
    );
    out.tangent = normalize((view.view_from_world * vec4<f32>(world_tangent.xyz, 0.0)).xyz);
    out.bitangent = cross(out.normal, out.tangent) * world_tangent.w;
}

    var uv1 = vec2<f32>(0.0);
@if(CHAR_UV1)
    uv1 = uv_transform(1u, v.uv1);
    out.uv01 = vec4<f32>(uv_transform(0u, v.uv0), uv1);
@if(CHAR_UV2)
    out.uv2 = uv_transform(2u, v.uv2);
@if(CHAR_VERTEX_COLOUR)
    out.colour = v.colour;
    // Toward the eye, unit length at each vertex; only with a spec map and
    // fog or a point light on (no eye direction, no specular).
@if(CHAR_EYE)
    out.eye = normalize(-out.position);
    return out;
}

// a + (b - a) t: the spec's mixes, in the order the CPU model computes them.
fn lerp3(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    return a + (b - a) * t;
}

// A normal map's normal: X from alpha against the tangent, Y from green
// along the bitangent, Z from both, over the frame as interpolated.
fn mapped_normal(texel: vec4<f32>, normal: vec3<f32>, tangent: vec3<f32>, bitangent: vec3<f32>) -> vec3<f32> {
    let x = 2.0 * texel.a - 1.0;
    let y = 2.0 * texel.g - 1.0;
    var z = sqrt(abs(1.0 - x * x - y * y));
@if(CHAR_OFF_ABS)
    z = sqrt(max(1.0 - x * x - y * y, 0.0));
    return normalize(y * bitangent - x * tangent + z * normal);
}

// Whether the lights and the fog come off the scene's buffer (`misc.w` 2).
fn lights_from_scene() -> bool {
    return character.misc.w > 1.5;
}


// Directional light `i`'s travel in view space ([`light_travel`] and
// [`point_position`] read the uniform's frame off `misc.w`).
fn light_travel(i: u32) -> vec3<f32> {
    var travel = character.light_travel[i].xyz;
    if lights_from_scene() {
        travel = scene_lights.travel[i].xyz;
    }
    if character.misc.w > 0.5 {
        return (view.view_from_world * vec4<f32>(travel, 0.0)).xyz;
    }
    return travel;
}

// Directional light `i`'s colours, off the uniform or the scene's buffer.
fn light_diffuse(i: u32) -> vec3<f32> {
    if lights_from_scene() {
        return scene_lights.diffuse[i].rgb;
    }
    return character.light_diffuse[i].rgb;
}

fn light_specular(i: u32) -> vec3<f32> {
    if lights_from_scene() {
        return scene_lights.specular[i].rgb;
    }
    return character.light_specular[i].rgb;
}

fn light_ambient_stored(i: u32) -> vec3<f32> {
    if lights_from_scene() {
        return scene_lights.ambient_stored[i].rgb;
    }
    return character.light_ambient_stored[i].rgb;
}

fn light_diffuse_stored(i: u32) -> vec3<f32> {
    if lights_from_scene() {
        return scene_lights.diffuse_stored[i].rgb;
    }
    return character.light_diffuse_stored[i].rgb;
}

// The fog's colour and its near and far along the view: the uniform's or
// the level's off the scene's buffer.
fn fog_colour() -> vec3<f32> {
    if lights_from_scene() {
        return scene_lights.fog_colour.rgb;
    }
    return character.fog_colour.rgb;
}

fn fog_range() -> vec4<f32> {
    if lights_from_scene() {
        return scene_lights.fog_range;
    }
    return character.fog_range;
}

// Point light `j`'s position in view space.
fn point_position(j: u32) -> vec3<f32> {
    var at = character.point_position[j].xyz;
    if lights_from_scene() {
        at = scene_lights.position[j].xyz;
    }
    if character.misc.w > 0.5 {
        return (view.view_from_world * vec4<f32>(at, 1.0)).xyz;
    }
    return at;
}

// The dot with the direction toward the light, the reverse of its travel.
fn facing(n: vec3<f32>, travel: vec3<f32>) -> f32 {
    return -dot(n, travel);
}

// A layer's alpha: the colour map's, ramping to the fixed alpha from -0.001.
fn layer_alpha(colour_alpha: f32, fixed_alpha: f32) -> f32 {
    let k = clamp((fixed_alpha + 0.001) * 10000.0, 0.0, 1.0);
    return colour_alpha + k * (fixed_alpha - colour_alpha);
}

// One layer's lighting and specular. `mapped` and `spec` are its normal and
// spec maps' samples (ignored without those features), `layer` its exponent
// and detail weight, `g` the geometric normal as interpolated.
fn lit_layer(
    c: vec4<f32>,
    mapped: vec3<f32>,
    spec: vec3<f32>,
    layer: vec4<f32>,
    g: vec3<f32>,
    vertex_colour: vec4<f32>,
    eye: vec3<f32>,
) -> vec3<f32> {
    var n = g;
@if(CHAR_NORMAL_MAP)
    n = mapped;

    var base = c.rgb;
    // A lit part: the original multiplies its stored colour by twice the
    // lights summed on stored values, so the sum goes into linear light once
    // it's added up (AG.286), at the power the shadow's term takes too.
@if(CHAR_DIRECTIONAL) {
    var lights = vec3<f32>(0.0);
    for (var i = 0u; i < 3u; i++) {
        let diffuse = light_diffuse_stored(i) * max(facing(n, light_travel(i)), 0.0);
        lights += light_ambient_stored(i) + diffuse;
    }
    base = c.rgb * pow(max(2.0 * lights, vec3<f32>(0.0)), vec3<f32>(character.shadow.y));
@if(CHAR_OFF_LIGHTS)
    base = c.rgb;
}
    // Unlit parts show the colour map at full strength, plus what the normal
    // map turns toward or away from each light.
@if(!CHAR_DIRECTIONAL && CHAR_NORMAL_MAP) {
    var detail = vec3<f32>(0.0);
    for (var i = 0u; i < 3u; i++) {
        let travel = light_travel(i);
        let difference = max(facing(mapped, travel), 0.0) - max(facing(g, travel), 0.0);
        detail += light_diffuse(i) * difference;
    }
    base = c.rgb + detail * layer.y;
}
    var lit = 2.0 * (base * vertex_colour.rgb);
@if(CHAR_TRY_VC_POWER)
    lit = base * pow(max(2.0 * vertex_colour.rgb, vec3<f32>(0.0)), vec3<f32>(character.shadow.y));

    // Specular after the vertex colour, so it doesn't scale it.
@if(CHAR_SPEC_MAP) {
    var sheen = vec3<f32>(0.0);
    for (var i = 0u; i < 3u; i++) {
        let travel = light_travel(i);
        var r = travel;
@if(CHAR_NORMAL_MAP || CHAR_GEOMETRIC_NORMAL)
        r = normalize(travel - n * (2.0 * dot(travel, n)));
        let s = pow(max(dot(eye, r), SPECULAR_FLOOR), layer.x);
        sheen += light_specular(i) * s;
    }
    lit += spec * sheen;
}
    return lit;
}

// How much of the level's shadow light reaches a view-space position
// (AG.23): Bevy's filtered sample of the first directional light's
// cascades, the one the level draws them with
// (`character::shadow::shadow_light`), 1 lit and 0 wholly shadowed; 1 in a
// view no such light reaches.
fn shadow_visibility(position: vec3<f32>, normal: vec3<f32>, frag_coord: vec2<f32>) -> f32 {
    if lights.n_directional_lights == 0u {
        return 1.0;
    }
    let flags = lights.directional_lights[0].flags;
    if (flags & mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u {
        return 1.0;
    }
    let world = view.world_from_view * vec4<f32>(position, 1.0);
    let world_normal = normalize((view.world_from_view * vec4<f32>(normal, 0.0)).xyz);
    return shadows::fetch_directional_shadow(0u, world, world_normal, position.z, frag_coord);
}

// The shadow-receive term's sample for a visibility (`remaster::shadow_sample`):
// the original's term on stored values, from its full shadow to 1, into
// linear light, halved, grey on every channel.
fn shadow_sample(visibility: f32) -> vec4<f32> {
    let stored = character.shadow.x + (1.0 - character.shadow.x) * clamp(visibility, 0.0, 1.0);
    return vec4<f32>(0.5 * pow(stored, character.shadow.y));
}

// Point light `j`: its colour by the normal's facing to it and its falloff,
// unscaled by the colour map.
fn point_light(j: u32, n: vec3<f32>, position: vec3<f32>) -> vec3<f32> {
    let to = point_position(j) - position;
    let d = length(to);
    let f = max(dot(n, to) / d, 0.0);
    let de = d + 0.001;
    var terms = character.point_falloff[j].xy;
    var colour = character.point_colour[j].rgb;
    if lights_from_scene() {
        terms = scene_lights.falloff[j].xy;
        colour = scene_lights.colour[j].rgb;
    }
    let falloff = terms.x / de + terms.y / (de * de);
    return colour * (f * falloff);
}

// The spec's colour and alpha for a pixel, every term but the alpha test.
fn shade(in: Interpolants) -> vec4<f32> {
    let g = in.normal;
    var vertex_colour = HALF_GREY;
@if(CHAR_VERTEX_COLOUR)
    vertex_colour = in.colour;
@if(CHAR_OFF_VERTEX_COLOUR)
    vertex_colour = vec4<f32>(HALF_GREY.rgb, vertex_colour.a);
    // Each component clamped at zero.
    var eye = vec3<f32>(0.0);
@if(CHAR_EYE)
    eye = max(in.eye, vec3<f32>(0.0));

    // The first layer.
    let uv0 = in.uv01.xy;
    var c1 = textureSample(colour_map, colour_sampler, uv0);
@if(CHAR_OFF_COLOUR)
    c1 = vec4<f32>(vec3<f32>(0.6), c1.a);
    var mapped1 = vec3<f32>(0.0);
@if(CHAR_NORMAL_MAP)
    mapped1 = mapped_normal(textureSample(normal_map, normal_sampler, uv0), g, in.tangent, in.bitangent);
@if(CHAR_NORMAL_MAP && CHAR_OFF_NORMALS)
    mapped1 = g;
    var spec1 = vec3<f32>(0.0);
@if(CHAR_SPEC_MAP)
    spec1 = textureSample(spec_map, spec_sampler, uv0).rgb;
@if(CHAR_SPEC_MAP && CHAR_OFF_SPEC)
    spec1 = vec3<f32>(0.0);
    var lit = lit_layer(c1, mapped1, spec1, character.layer1, g, vertex_colour, eye);

    // A second layer, lit as the first, blended by its coverage.
@if(CHAR_LAYER2 && !CHAR_OFF_LAYER2) {
    let uv1 = in.uv01.zw;
    let c2 = textureSample(second_colour_map, second_colour_sampler, uv1);
    var mapped2 = vec3<f32>(0.0);
@if(CHAR_NORMAL_MAP)
    mapped2 = mapped_normal(textureSample(second_normal_map, second_normal_sampler, uv1), g, in.tangent, in.bitangent);
@if(CHAR_NORMAL_MAP && (CHAR_OFF_NORMALS || CHAR_OFF_LAYER2_NORMAL))
    mapped2 = g;
    var spec2 = vec3<f32>(0.0);
@if(CHAR_SPEC_MAP)
    spec2 = textureSample(second_spec_map, second_spec_sampler, uv1).rgb;
@if(CHAR_SPEC_MAP && CHAR_OFF_SPEC)
    spec2 = vec3<f32>(0.0);
    let lit2 = lit_layer(c2, mapped2, spec2, character.layer2, g, vertex_colour, eye);
    let coverage = vertex_colour.a * layer_alpha(c2.a, character.fixed_alpha.y) * character.material_tint.a;
    let covered = lit2 * coverage;
    let rest = lit * (1.0 - coverage);
    let w2 = character.layer2_weights;
    lit = w2.x * (covered + rest) + w2.y * (lit + covered) + w2.z * (lit * covered + rest);
}

    // Tints: four times the placement's and the material's, neutral at 128.
    var tint = 4.0 * character.placement_tint.rgb * character.material_tint.rgb;
@if(CHAR_TRY_TINT_POWER)
    tint = pow(max(tint, vec3<f32>(0.0)), vec3<f32>(character.shadow.y));
    var colour = lit * tint;
    var alpha = layer_alpha(c1.a, character.fixed_alpha.x) * vertex_colour.a * character.placement_tint.a * character.material_tint.a;

    // A third layer, after the tints; alpha stays. It reads the second set
    // when there's no second layer.
@if(CHAR_LAYER3 && !CHAR_OFF_LAYER3) {
    var uv3 = in.uv01.zw;
@if(CHAR_UV2)
    uv3 = in.uv2;
    let strength3 = character.fixed_alpha.z;
    let third = textureSample(third_map, third_sampler, uv3).rgb * strength3;
    let w3 = character.layer3_weights;
    colour = w3.x * (third + colour * (1.0 - strength3)) + w3.y * (colour + third) + w3.z * (colour * third);
}

@if(CHAR_SHADOWS && !CHAR_OFF_SHADOWS) {
    let shadow = shadow_sample(shadow_visibility(in.position, g, in.clip_position.xy));
    let mode = character.misc.x;
    colour = colour * 2.0 * (vec3<f32>(shadow.a) + (2.0 - mode) * (shadow.rgb - vec3<f32>(shadow.a)));
}

    // The rim and point lights take the mapped normal, else the geometric.
    var n = g;
@if(CHAR_NORMAL_MAP)
    n = mapped1;

@if(CHAR_RIM) {
    let rim_scale = character.rim.x;
    let split = character.rim.y;
    let rim_strength = character.fixed_alpha.w;
    let rim_uv = vec2<f32>((0.5 + 0.5 * n.x) * rim_scale, (0.5 - 0.5 * n.y) * rim_scale);
    let rim_sample = textureSample(rim_map, rim_sampler, rim_uv);
    let under = vec4<f32>(colour, alpha);
    let w4 = character.rim_weights;
    var blended = vec4<f32>(0.0);
    // A multiply's colour takes rim.z for its strength: the strength, or
    // its power in linear light on a level's material (AG.79).
@if(!CHAR_GLOSS_MAP) {
    let rim = rim_sample * rim_strength;
    let multiply = vec4<f32>(rim_sample.rgb * character.rim.z, rim.a);
    blended = w4.x * (rim + under * (1.0 - rim_strength)) + w4.y * (under + rim) + w4.z * (under * multiply);
}
    // A gloss map (AG.22): the third layer's texture, at its set, read as
    // stored; its red times the gloss strength is the share of the rim's
    // strength each pixel takes, and k the strength it leaves.
@if(CHAR_GLOSS_MAP) {
    var gloss_uv = in.uv01.zw;
@if(CHAR_UV2)
    gloss_uv = in.uv2;
    let gloss = textureSample(third_map, third_sampler, gloss_uv).r * character.fixed_alpha.z;
    let glossed = rim_sample * (gloss * rim_strength);
    let k = rim_strength * (1.0 - gloss);
    blended = w4.x * (under * k + glossed) + w4.y * (under + glossed) + w4.z * (under * (k / 2.0 + glossed));
}
    colour = lerp3(colour, blended.rgb, 1.0 - split);
    alpha = alpha + (blended.a - alpha) * split;
}

@if(CHAR_POINT_LIGHTS_1)
    colour += point_light(0u, n, in.position);
@if(CHAR_POINT_LIGHTS_2)
    colour += point_light(1u, n, in.position);
@if(CHAR_POINT_LIGHTS_3)
    colour += point_light(2u, n, in.position);

    // The replace colour by its amount, mixed on stored values as the
    // original's (AS.614, `guac_ir::shading::replace_mix`): the colour out
    // to stored at the working space's power, toward the replace colour
    // as stored, and back; then fog by depth along the view.
    if character.replace.a > 0.0 {
        let p = character.shadow.y;
        let stored = pow(max(colour, vec3<f32>(0.0)), vec3<f32>(1.0 / p));
        let mixed = lerp3(stored, character.replace.rgb, character.replace.a);
        colour = pow(max(mixed, vec3<f32>(0.0)), vec3<f32>(p));
    }
@if(CHAR_FOG && !CHAR_OFF_FOG) {
    let shaded_before_fog = colour;
    let depth = -in.position.z;
    let range = fog_range();
    let fog = clamp((depth - range.x) / (range.y - range.x), 0.0, 1.0);
    colour = lerp3(colour, fog_colour(), fog);
@if(CHAR_TRY_FOG_STORED) {
    let p = character.shadow.y;
    let mixed = lerp3(pow(max(shaded_before_fog, vec3<f32>(0.0)), vec3<f32>(1.0 / p)), pow(max(fog_colour(), vec3<f32>(0.0)), vec3<f32>(1.0 / p)), fog);
    colour = pow(max(mixed, vec3<f32>(0.0)), vec3<f32>(p));
}
}

    return vec4<f32>(colour, alpha);
}

@fragment
fn fragment(in: Interpolants) -> @location(0) vec4<f32> {
    let shaded = shade(in);
    // An alpha test passes only above its reference.
@if(CHAR_ALPHA_TEST) {
    if shaded.a <= character.misc.y {
        discard;
    }
}
    return shaded;
}

// A grass shell (AG.24, tfbgrass's stand-in): the colour pass's colour
// (tfbgrass's own has no term for the height up the stack, so none here),
// cut to the blades that reach its height up the stack (`effect.x`, 0 the
// ground's shell to 1 the top), above a floor (`effect.w`) even on the
// ground's shell, so the level's own ground shows between the blades and a
// patch thins out over its edges rather than ending on a line. A blade's
// reach is its blade map's value (the normal map's slot, read as stored,
// tiled by `effect.z`) times the square of the height map's (the second
// normal map's slot, tiled by `effect.y`: most blades short, the tall ones
// in clumps) times where the grass grows, the vertex colour's alpha eased
// in. No wind. Look choices, `character::effect`'s.
@fragment
fn grass(in: Interpolants) -> @location(0) vec4<f32> {
    let shaded = shade(in);
    let uv = in.uv01.xy;
    let height = textureSample(second_normal_map, second_normal_sampler, uv * character.effect.y).r;
    let blade = textureSample(normal_map, normal_sampler, uv * character.effect.z).r;
    var density = 1.0;
@if(CHAR_VERTEX_COLOUR)
    density = smoothstep(0.0, 1.0, in.colour.a);
    let reach = blade * height * height * density;
    if reach <= mix(character.effect.w, 1.0, character.effect.x) {
        discard;
    }
    return vec4<f32>(shaded.rgb, 1.0);
}

// A warp (AG.24, tfbwarp's stand-in): the frame Bevy copied before its
// transmissive phase, read where this pixel is, bent by the ripple map (the
// normal map's slot, read as stored, through set 0's transform, which its
// scroll moves) by `effect.x` of the frame either way, across by its green
// and down by its red, as tfbwarp reads it. A view without the copy (a
// camera without screen-space transmission) draws it black.
@fragment
fn warp(in: Interpolants) -> @location(0) vec4<f32> {
    var behind = vec4<f32>(0.0);
@if(VIEW_TRANSMISSION_TEXTURE) {
    let ripple = textureSample(normal_map, normal_sampler, in.uv01.xy).gr * 2.0 - 1.0;
    let at = (in.clip_position.xy - view.viewport.xy) / view.viewport.zw + ripple * character.effect.x;
    behind = textureSample(view_bindings::view_transmission_texture, view_bindings::view_transmission_sampler, at);
}
    return vec4<f32>(behind.rgb, 1.0);
}

// The glow pass (AE.11): the part's glow alpha, layer 1's alpha switched
// hard at a fixed alpha of 0 (not the colour pass's ramp) times the vertex
// and both tints' alphas, and its mask: the glow amount, that alpha when the
// amount is -1, nothing at 0. The alpha test runs on the glow alpha. x the
// mask, y the glow alpha.
fn glow_of(in: Interpolants) -> vec2<f32> {
    var vertex_colour = HALF_GREY;
@if(CHAR_VERTEX_COLOUR)
    vertex_colour = in.colour;
    var first = textureSample(colour_map, colour_sampler, in.uv01.xy).a;
    if character.fixed_alpha.x >= 0.0 {
        first = character.fixed_alpha.x;
    }
    let glow_alpha = first * vertex_colour.a * character.placement_tint.a * character.material_tint.a;
    var mask = character.misc.z;
    if mask < 0.0 {
        mask = glow_alpha;
    }
@if(CHAR_ALPHA_TEST) {
    if glow_alpha <= character.misc.y {
        discard;
    }
}
    return vec2<f32>(mask, glow_alpha);
}

// The mask in red, green and blue, the glow alpha in alpha, as the
// original's glow shader writes them.
@fragment
fn glow_mask(in: Interpolants) -> @location(0) vec4<f32> {
    let g = glow_of(in);
    return vec4<f32>(g.x, g.x, g.x, g.y);
}

// A level's (AH.65): the mask in the frame's alpha, the only channel the
// pipeline writes.
@fragment
fn level_glow(in: Interpolants) -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, glow_of(in).x);
}
