//! Dessine une bannière comme le menu HOME : sa caméra, et les étages de mélange du processeur graphique de la 3DS.
use crate::banner::{Banner, Bone, Coord, Glow, IDENTITY, Light, Material, Matrix, Model, Part, Scene, Track, VERTEX};
use eframe::glow::{self, HasContext};
use std::{collections::HashMap, fmt::Write};

/// La caméra du menu HOME ; trois jeux l'ont laissée dans leur bannière. Elle voit 40 unités de large, et rien à moins de 26,5.
const EYE: [f32; 3] = [0.0, 1.0, 44.786];
const NEAR: f32 = 26.5;
const FAR: f32 = 10000.0;
const LIGHTS: usize = 4;
/// Les tables de lumière : six par matériau, deux par lampe.
const ROWS: usize = 6 + LIGHTS * 2;

const VERTEX_SHADER: &str = r#"
layout(location = 0) in vec3 aPlace;
layout(location = 1) in vec3 aNormal;
layout(location = 2) in vec3 aTangent;
layout(location = 3) in vec4 aColor;
layout(location = 4) in vec2 aUv0;
layout(location = 5) in vec2 aUv1;
layout(location = 6) in vec2 aUv2;
layout(location = 7) in vec4 aBones;
layout(location = 8) in vec4 aWeights;
uniform vec4 uBones[60];
uniform int uSkin;
uniform vec3 uEye;
uniform vec4 uProjection;
uniform vec4 uUv[6];
uniform int uSource[3];
uniform int uMapping[3];
uniform vec4 uAmbient;
uniform vec4 uDiffuse;
uniform float uColored;
uniform int uVertexLights;
uniform vec4 uVertexPlace[4];
uniform vec4 uVertexColor[8];
uniform vec4 uHemisphere[3];
out vec3 vNormal;
out vec3 vTangent;
out vec3 vView;
out vec4 vColor;
out vec3 vUv0;
out vec2 vUv1;
out vec2 vUv2;

vec3 shift(vec4 v, int bone) {
    int i = min(bone, 19) * 3;
    return vec3(dot(uBones[i], v), dot(uBones[i + 1], v), dot(uBones[i + 2], v));
}
vec3 bend(vec4 v) {
    if (uSkin != 2) return shift(v, uSkin == 1 ? int(aBones.x) : 0);
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 4; i++) if (aWeights[i] > 0.0) sum += aWeights[i] * shift(v, int(aBones[i]));
    return sum;
}
vec3 coordinate(int i, vec3 view) {
    vec2 uv = uSource[i] == 0 ? aUv0 : uSource[i] == 1 ? aUv1 : aUv2;
    if (uMapping[i] == 1) return reflect(view, vNormal);
    if (uMapping[i] == 2) uv = vNormal.xy * 0.5 + 0.5;
    return vec3(dot(uUv[i * 2].xyw, vec3(uv, 1.0)), dot(uUv[i * 2 + 1].xyw, vec3(uv, 1.0)), 0.0);
}
void main() {
    vec3 at = bend(vec4(aPlace, 1.0)) - uEye;
    vec3 n = bend(vec4(aNormal, 0.0));
    vNormal = dot(n, n) > 0.0 ? normalize(n) : vec3(0.0, 0.0, 1.0);
    vTangent = bend(vec4(aTangent, 0.0));
    vView = -at;
    bool lit = uColored > 0.0;
    vColor = vec4(0.0, 0.0, 0.0, uDiffuse.a);
    if (lit) vColor = vec4(aColor.rgb * uColored, aColor.a * uDiffuse.a);
    for (int i = 0; i < uVertexLights; i++) {
        vec3 l = uVertexPlace[i].w == 0.0 ? uVertexPlace[i].xyz : normalize(uVertexPlace[i].xyz - at);
        vColor.rgb += uAmbient.rgb * uVertexColor[i * 2].rgb + uDiffuse.rgb * uVertexColor[i * 2 + 1].rgb * max(dot(l, vNormal), 0.0);
        lit = true;
    }
    if (uHemisphere[2].w > 0.0) {
        float up = dot(uHemisphere[2].xyz, vNormal) * uHemisphere[2].w + uHemisphere[2].w;
        vColor.rgb += mix(uHemisphere[0].rgb, uHemisphere[1].rgb, up) * uDiffuse.rgb;
        lit = true;
    }
    if (!lit) vColor = uDiffuse;
    vColor = clamp(vColor, 0.0, 1.0);
    vUv0 = coordinate(0, at);
    vUv1 = coordinate(1, at).xy;
    vUv2 = coordinate(2, at).xy;
    gl_Position = vec4(at.xy * uProjection.xy, at.z * uProjection.z + uProjection.w, -at.z);
}
"#;

const FRAGMENT_START: &str = r#"
uniform sampler2D uMap0;
uniform sampler2D uMap1;
uniform sampler2D uMap2;
uniform samplerCube uCube;
uniform sampler2D uLut;
uniform vec4 uConstant[6];
uniform vec4 uEmission;
uniform vec4 uAmbient;
uniform vec4 uDiffuse;
uniform vec4 uSpecular[2];
uniform vec4 uScene;
uniform int uLights;
uniform vec4 uLightPlace[4];
uniform vec4 uLightAim[4];
uniform vec4 uLightColor[16];
uniform vec4 uLightFade[4];
in vec3 vNormal;
in vec3 vTangent;
in vec3 vView;
in vec4 vColor;
in vec3 vUv0;
in vec2 vUv1;
in vec2 vUv2;
out vec4 oColor;

float lut(int row, float x) {
    return texture(uLut, vec2((clamp(x, -1.0, 1.0) * 0.5 + 0.5) * 511.0 / 512.0 + 0.5 / 512.0, (float(row) + 0.5) / ROWS)).r;
}
void main() {
    vec4 prev = vec4(0.0), buf = vec4(0.0), o = vec4(0.0);
"#;

const LAMP_START: &str = r#"
    vec3 N0 = normalize(vNormal);
    vec3 T = dot(vTangent, vTangent) > 0.0 ? normalize(vTangent) : normalize(abs(N0.y) < 0.99 ? cross(vec3(0.0, 1.0, 0.0), N0) : vec3(1.0, 0.0, 0.0));
    vec3 B = cross(N0, T);
    vec3 N = normalize(T * bump.x + B * bump.y + N0 * bump.z);
    T = normalize(T * lean.x + B * lean.y + N0 * lean.z);
    vec3 V = normalize(vView);
    vec4 pri = vec4(uEmission.rgb + uAmbient.rgb * uScene.rgb, 1.0), sec = vec4(0.0, 0.0, 0.0, 1.0);
    for (int i = 0; i < uLights; i++) {
        vec3 away = uLightPlace[i].xyz + vView;
        vec3 L = uLightPlace[i].w == 0.0 ? uLightPlace[i].xyz : normalize(away);
        vec3 whole = V + L, H = normalize(whole);
        float NL = dot(N, L), lit = uLightAim[i].w > 0.0 ? abs(NL) : max(NL, 0.0);
        float angle[6] = float[6](dot(N, H), dot(V, H), dot(N, V), NL, -dot(L, uLightAim[i].xyz), dot(H - N * dot(N, H), T));
        float shade = 1.0;
        if (uLightFade[i].z >= 0.0) shade *= min(lut(6 + i * 2, angle[int(uLightFade[i].z)]) * uLightFade[i].w, 1.0);
        if (uLightFade[i].x > 0.0) shade *= lut(7 + i * 2, clamp(length(away) * uLightFade[i].x + uLightFade[i].y, 0.0, 1.0));
        float g = min(lit / max(dot(whole, whole), 0.0001), 1.0);
        vec3 s0 = uSpecular[0].rgb * uLightColor[i * 4 + 2].rgb, s1 = uSpecular[1].rgb;
"#;

/// Un fond clair, comme celui du menu HOME : des bannières ont un logo noir. Un triangle qui couvre tout, une lueur au milieu.
const BACK: [&str; 2] = [
    "out vec2 at; void main() { at = vec2(gl_VertexID & 1, gl_VertexID >> 1) * 2.0; gl_Position = vec4(at * 2.0 - 1.0, 0.0, 1.0); }",
    "in vec2 at; uniform float uAlpha; out vec4 oColor;
     void main() {
        vec2 p = (at - vec2(0.5, 0.52)) * vec2(1.1, 1.5);
        vec3 c = mix(vec3(0.80, 0.82, 0.85), vec3(0.97, 0.97, 0.98), at.y) * (1.0 + 0.1 * exp(-dot(p, p) * 5.0));
        // Un grain d'un demi-niveau : sans lui, ce dégradé ferait des marches.
        float grain = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453) - 0.5;
        oColor = vec4(c + grain / 255.0, uAlpha);
     }",
];

struct Program {
    id: glow::Program,
    places: HashMap<String, glow::UniformLocation>,
}

struct Piece {
    scene: usize,
    model: usize,
    part: usize,
    array: glow::VertexArray,
    buffers: [glow::Buffer; 2],
    program: usize,
    samplers: [glow::Sampler; 3],
    luts: Option<glow::Texture>,
}

pub struct Stage {
    gl: glow::Context,
    head: &'static str,
    back: Option<Program>,
    over: Option<Program>,
    empty: Option<glow::VertexArray>,
    scenes: Vec<Scene>,
    textures: HashMap<String, (glow::Texture, bool)>,
    /// Gardés d'une bannière à l'autre : beaucoup ont les mêmes, et les compiler est le plus long.
    programs: Vec<(String, Program)>,
    pieces: Vec<Piece>,
}

fn mul(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum::<f32>() + if c == 3 { a[r][3] } else { 0.0 }))
}

fn scaled(m: &Matrix, s: [f32; 3]) -> Matrix {
    m.map(|r| [r[0] * s[0], r[1] * s[1], r[2] * s[2], r[3]])
}

fn euler([x, y, z]: [f32; 3]) -> Matrix {
    let ((a, b), (c, d), (e, f)) = (x.sin_cos(), y.sin_cos(), z.sin_cos());
    [[d * f, a * c * f - b * e, b * c * f + a * e, 0.0], [d * e, a * c * e + b * f, b * c * e - a * f, 0.0], [-c, a * d, b * d, 0.0]]
}

fn quaternion(q: [f32; 4]) -> Matrix {
    let long = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    let [x, y, z, w] = q.map(|v| v / long);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w), 0.0],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w), 0.0],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y), 0.0],
    ]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let long = v.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    v.map(|v| v / long)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Entre deux images enregistrées : l'écran va plus vite que les 60 images par seconde de la 3DS.
fn between(frames: &[[f32; 4]], frame: f32, turn: bool) -> Option<[f32; 4]> {
    let i = (frame.max(0.0) as usize).min(frames.len().checked_sub(1)?);
    let (a, b) = (frames[i], frames[(i + 1).min(frames.len() - 1)]);
    let w = (frame - i as f32).clamp(0.0, 1.0);
    // Deux quaternions opposés disent la même rotation : on prend le chemin court.
    let sign = if turn && (0..4).map(|k| a[k] * b[k]).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
    Some(std::array::from_fn(|k| a[k] + (b[k] * sign - a[k]) * w))
}

/// Où est chaque os à cet instant.
fn pose(model: &Model, tracks: &[Track], time: f32) -> Vec<Matrix> {
    let by_name: HashMap<&str, &Track> = tracks.iter().map(|t| (t.path.as_str(), t)).collect();
    let mut scales: Vec<[f32; 3]> = vec![];
    let mut turns: Vec<Matrix> = vec![];
    let mut out: Vec<Matrix> = vec![];
    for (i, bone) in model.bones.iter().enumerate() {
        let (mut scale, mut angles, mut place, mut turn) = (bone.scale, bone.turn, bone.place, None);
        if let Some(t) = by_name.get(bone.name.as_str()) {
            let frame = t.frame(time);
            for k in 0..3 {
                scale[k] = t.curve(k, frame).unwrap_or(scale[k]);
                angles[k] = t.curve(3 + k, frame).unwrap_or(angles[k]);
                place[k] = t.curve(7 + k, frame).unwrap_or(place[k]);
            }
            let three = |v: [f32; 4]| [v[0], v[1], v[2]];
            scale = between(&t.baked[0], frame, false).map_or(scale, three);
            turn = between(&t.baked[1], frame, true).map(quaternion);
            place = between(&t.baked[2], frame, false).map_or(place, three);
        }
        let mut turn = turn.unwrap_or_else(|| euler(angles));
        let parent = bone.parent.filter(|&p| p < i);
        if model.scaling == 2 {
            // SoftImage : les échelles se multiplient sans jamais tordre les rotations.
            let mut size = scale;
            if let Some(p) = parent {
                let m = &out[p];
                place = std::array::from_fn(|r| (0..3).map(|k| m[r][k] * place[k]).sum::<f32>() + m[r][3]);
                turn = mul(&turns[p], &turn);
                size = std::array::from_fn(|k| scales[p][k] * scale[k]);
            }
            let mut m = scaled(&turn, size);
            (0..3).for_each(|r| m[r][3] = place[r]);
            scales.push(size);
            turns.push(turn);
            out.push(m);
            continue;
        }
        let mut m = scaled(&turn, scale);
        let by = parent.filter(|_| bone.compensate).map_or([1.0; 3], |p| scales[p]);
        for r in 0..3 {
            m[r][3] = place[r];
            let back = 1.0 / if by[r] == 0.0 { 1.0 } else { by[r] };
            (0..3).for_each(|c| m[r][c] *= back);
        }
        scales.push(scale);
        turns.push(turn);
        out.push(parent.map_or(m, |p| mul(&out[p], &m)));
    }
    out
}

/// Un os « panneau » se tourne vers la caméra ; elle regarde droit devant, ce qui simplifie tout.
fn face(m: &Matrix, bone: &Bone) -> Matrix {
    if !(1..=6).contains(&bone.billboard) {
        return *m;
    }
    let size = std::array::from_fn(|c| (0..3).map(|r| m[r][c] * m[r][c]).sum::<f32>().sqrt());
    let toward = if bone.billboard.is_multiple_of(2) { unit(std::array::from_fn(|r| EYE[r] - m[r][3])) } else { [0.0, 0.0, 1.0] };
    let up = match bone.billboard {
        1 | 2 => [0.0, 1.0, 0.0],
        3 | 4 => euler(bone.turn).map(|r| r[1]),
        _ => unit([m[0][1], m[1][1], m[2][1]]),
    };
    let x = unit(cross(up, toward));
    let (y, z) = if bone.billboard > 4 { (up, cross(x, up)) } else { (cross(toward, x), toward) };
    scaled(&std::array::from_fn(|r| [x[r], y[r], z[r], m[r][3]]), size)
}

/// Les deux lignes qui déplacent des coordonnées de texture, selon le logiciel où le jeu les a réglées.
fn slide(c: &Coord) -> [[f32; 4]; 2] {
    let ([sx, sy], [tx, ty], (sin, cos)) = (c.scale, c.shift, c.turn.sin_cos());
    let [u, v] = match c.maker {
        0 => [sx * (0.5 * sin - 0.5 * cos + 0.5 - tx), sy * (-0.5 * sin - 0.5 * cos + 0.5 - ty)],
        1 => [sx * (-cos * tx - sin * ty), sy * (sin * tx - cos * ty)],
        _ => [sx * cos * (-tx - 0.5) - sx * sin * (ty - 0.5) + 0.5, sy * sin * (-tx - 0.5) + sy * cos * (ty - 0.5) + 0.5],
    };
    [[sx * cos, -sx * sin, 0.0, u], [sy * sin, sy * cos, 0.0, v]]
}

/// Les étages de mélange du jeu, traduits en un programme.
fn fragment(m: &Material) -> String {
    let reg = |r: u16| m.regs.get(&r).copied().unwrap_or(0);
    let mut s = FRAGMENT_START.replace("ROWS", &format!("{ROWS}.0"));
    let cube = m.coords.first().is_some_and(|c| c.mapping == 1);
    let second = if m.shared_second { "vUv1" } else { "vUv2" };
    let [r, g, b, a] = reg(0xFD).to_le_bytes().map(|v| v as f32 / 255.0);
    let _ = writeln!(s, "    vec4 next = vec4({r:?}, {g:?}, {b:?}, {a:?});");
    let _ = writeln!(s, "    vec4 t0 = {};\n    vec4 t1 = texture(uMap1, vUv1);\n    vec4 t2 = texture(uMap2, {second});", if cube { "texture(uCube, vUv0)" } else { "texture(uMap0, vUv0.xy)" });
    if m.flags & 1 != 0 {
        lamp(&mut s, m);
    } else {
        s += "    vec4 pri = vec4(0.0), sec = vec4(0.0);\n";
    }
    for (i, at) in [0xC0, 0xC8, 0xD0, 0xD8, 0xF0, 0xF8].into_iter().enumerate() {
        let (source, operand, mode, scale) = (reg(at), reg(at + 1), reg(at + 2), reg(at + 4));
        let from = |n: u32| match n & 15 {
            0 => "vColor".into(),
            1 => "pri".into(),
            2 => "sec".into(),
            n @ 3..=5 => format!("t{}", n - 3),
            13 => "buf".into(),
            14 => format!("uConstant[{i}]"),
            15 => "prev".into(),
            _ => String::from("vec4(0.0)"),
        };
        let color = |k: u32| {
            let op = operand >> (k * 4) & 15;
            let part = ["rgb", "aaa", "rrr", "rrr", "ggg", "ggg", "bbb", "bbb"][(op >> 1) as usize];
            format!("({}{}.{part})", if op & 1 != 0 { "1.0 - " } else { "" }, from(source >> (k * 4)))
        };
        let alpha = |k: u32| {
            let op = operand >> (12 + k * 4) & 7;
            format!("({}{}.{})", if op & 1 != 0 { "1.0 - " } else { "" }, from(source >> (16 + k * 4)), ["a", "r", "g", "b"][(op >> 1) as usize])
        };
        let dot = format!("4.0 * dot({} - 0.5, {} - 0.5)", color(0), color(1));
        let blend = |mode: u32, [a, b, c]: [String; 3], kind: &str| match mode & 15 {
            0 => a,
            1 => format!("{a} * {b}"),
            2 => format!("{a} + {b}"),
            3 => format!("{a} + {b} - 0.5"),
            4 => format!("mix({b}, {a}, {c})"),
            5 => format!("{a} - {b}"),
            6 | 7 => format!("{kind}({dot})"),
            8 => format!("{a} * {b} + {c}"),
            _ => format!("min({a} + {b}, {kind}(1.0)) * {c}"),
        };
        let rgb = blend(mode, [0, 1, 2].map(color), "vec3");
        let a = if mode & 15 == 7 { dot.clone() } else { blend(mode >> 16, [0, 1, 2].map(alpha), "float") };
        let _ = writeln!(s, "    o = vec4(clamp({rgb}, 0.0, 1.0), clamp({a}, 0.0, 1.0));");
        let _ = writeln!(s, "    prev = min(o * vec4(vec3({}.0), {}.0), 1.0);", 1 << (scale & 3).min(2), 1 << (scale >> 16 & 3).min(2));
        s += "    buf = next;\n";
        // Seuls les quatre premiers étages peuvent écrire dans le tampon, que voient les suivants.
        if i < 4 && reg(0xE0) >> (8 + i) & 1 != 0 {
            s += "    next.rgb = prev.rgb;\n";
        }
        if i < 4 && reg(0xE0) >> (12 + i) & 1 != 0 {
            s += "    next.a = prev.a;\n";
        }
    }
    let test = reg(0x104);
    if test & 1 != 0 {
        let keep = ["false", "true", "a == r", "a != r", "a < r", "a <= r", "a > r", "a >= r"][(test >> 4 & 7) as usize];
        let _ = writeln!(s, "    int a = int(prev.a * 255.0 + 0.5), r = {};\n    if (!({keep})) discard;", test >> 8 & 255);
    }
    s + "    oColor = prev;\n}\n"
}

fn lamp(s: &mut String, m: &Material) {
    let (mut bump, mut lean) = (String::from("vec3(0.0, 0.0, 1.0)"), String::from("vec3(1.0, 0.0, 0.0)"));
    if let Some(map) = m.bump {
        let read = format!("t{map}.xyz * 2.0 - 1.0");
        if m.bump_kind == 1 { bump = read } else { lean = read }
    }
    let _ = writeln!(s, "    vec3 bump = {bump}, lean = {lean};");
    if m.renormalize {
        *s += "    bump.z = sqrt(max(1.0 - dot(bump.xy, bump.xy), 0.0));\n";
    }
    *s += LAMP_START;
    // Réflexion rouge, verte, bleue, distributions 0 et 1, Fresnel : l'ordre du fichier.
    let table = |i: usize| m.luts[i].as_ref().map(|l| format!("min(lut({i}, angle[{}]) * {:?}, 1.0)", l.input.min(5), l.scale));
    if let (true, Some(d)) = (m.shine & 2 != 0, table(3)) {
        let _ = writeln!(s, "        s0 *= {d};");
    }
    if let (true, Some(red)) = (m.shine & 32 != 0, table(0)) {
        let [green, blue] = [1, 2].map(|i| table(i).unwrap_or_else(|| red.clone()));
        let _ = writeln!(s, "        s1 = vec3({red}, {green}, {blue});");
    }
    if let (true, Some(d)) = (m.shine & 4 != 0, table(4)) {
        let _ = writeln!(s, "        s1 *= {d};");
    }
    if m.shine & 8 != 0 {
        *s += "        s0 *= g;\n";
    }
    if m.shine & 16 != 0 {
        *s += "        s1 *= g;\n";
    }
    *s += "        pri.rgb += (uAmbient.rgb * uLightColor[i * 4].rgb + uDiffuse.rgb * uLightColor[i * 4 + 1].rgb * lit) * shade;\n";
    let _ = writeln!(s, "        sec.rgb += (s0 + s1 * uLightColor[i * 4 + 3].rgb) * shade{};", if m.shine & 1 != 0 { " * step(0.0001, NL)" } else { "" });
    if let Some(f) = table(5) {
        for (bit, name) in [(1, "pri"), (2, "sec")] {
            if m.fresnel & bit != 0 {
                let _ = writeln!(s, "        {name}.a = {f};");
            }
        }
    }
    *s += "    }\n    pri = clamp(pri, 0.0, 1.0);\n    sec = clamp(sec, 0.0, 1.0);\n";
}

/// Un matériau tel que ses animations le montrent à cet instant.
struct Look<'a> {
    colors: [[f32; 4]; 11],
    coords: Vec<Coord>,
    maps: [Option<&'a str>; 3],
}

fn look<'a>(m: &'a Material, tracks: &'a [Track], time: f32) -> Look<'a> {
    const COLORS: [&str; 11] = ["Constant0", "Constant1", "Constant2", "Constant3", "Constant4", "Constant5", "Emission", "Ambient", "Diffuse", "Specular0", "Specular1"];
    let mut out = Look { colors: m.colors, coords: m.coords.clone(), maps: std::array::from_fn(|i| m.maps[i].as_deref()) };
    for t in tracks {
        // `Materials["nom"].MaterialColor.Diffuse`, `Materials["nom"].TextureCoordinators[0].Translate`…
        let Some((_, what)) = t.path.strip_prefix("Materials[\"").and_then(|p| p.split_once("\"].")).filter(|w| w.0 == m.name) else { continue };
        let frame = t.frame(time);
        let index = what.split(['[', ']']).nth(1).and_then(|i| i.parse::<usize>().ok()).unwrap_or(0);
        if let Some(name) = what.strip_prefix("MaterialColor.") {
            if let Some(color) = COLORS.iter().position(|n| *n == name).map(|i| &mut out.colors[i]) {
                (0..4).for_each(|k| color[k] = t.curve(k, frame).unwrap_or(color[k]));
            }
        } else if what.starts_with("TextureMappers[") {
            let map = t.curve(0, frame).and_then(|i| t.maps.get(i as usize));
            if let (Some(slot), Some(map)) = (out.maps.get_mut(index), map) {
                *slot = Some(map);
            }
        } else if let Some(c) = out.coords.get_mut(index).filter(|_| what.starts_with("TextureCoordinators[")) {
            let pair = |now: [f32; 2]| [t.curve(0, frame).unwrap_or(now[0]), t.curve(1, frame).unwrap_or(now[1])];
            match what.rsplit('.').next() {
                Some("Scale") => c.scale = pair(c.scale),
                Some("Translate") => c.shift = pair(c.shift),
                Some("Rotate") => c.turn = t.curve(0, frame).unwrap_or(c.turn),
                _ => {}
            }
        }
    }
    out
}

fn complain(why: &str) {
    #[cfg(target_os = "android")]
    crate::android::log(&format!("bannière : {why}"));
    #[cfg(not(target_os = "android"))]
    eprintln!("bannière : {why}");
}

impl Program {
    fn new(gl: &glow::Context, head: &str, vertex: &str, fragment: &str) -> Option<Program> {
        // SAFETY: le contexte est actif dans ce fil, et chaque objet vient de lui.
        unsafe {
            let id = gl.create_program().ok()?;
            for (kind, body) in [(glow::VERTEX_SHADER, vertex), (glow::FRAGMENT_SHADER, fragment)] {
                let shader = gl.create_shader(kind).ok()?;
                gl.shader_source(shader, &format!("{head}{body}"));
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    complain(&gl.get_shader_info_log(shader));
                }
                gl.attach_shader(id, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(id);
            if !gl.get_program_link_status(id) {
                complain(&gl.get_program_info_log(id));
                gl.delete_program(id);
                return None;
            }
            let names = (0..gl.get_active_uniforms(id)).filter_map(|i| gl.get_active_uniform(id, i)).map(|u| u.name.trim_end_matches("[0]").to_string());
            let places = names.filter_map(|n| gl.get_uniform_location(id, &n).map(|at| (n, at))).collect();
            Some(Program { id, places })
        }
    }

    fn vec4(&self, gl: &glow::Context, name: &str, v: &[[f32; 4]]) {
        // SAFETY: voir `new`.
        unsafe { gl.uniform_4_f32_slice(self.places.get(name), v.as_flattened()) }
    }

    fn int(&self, gl: &glow::Context, name: &str, v: &[i32]) {
        // SAFETY: voir `new`.
        unsafe { gl.uniform_1_i32_slice(self.places.get(name), v) }
    }
}

impl Stage {
    /// `gl` doit être actif dans ce fil, et le rester pour chaque appel.
    pub fn new(gl: glow::Context) -> Stage {
        let head = if gl.version().is_embedded { "#version 300 es\nprecision highp float;\nprecision highp int;\nprecision highp sampler2D;\n" } else { "#version 330\n" };
        let back = Program::new(&gl, head, BACK[0], BACK[1]);
        let over = Program::new(&gl, head, BACK[0], "in vec2 at; uniform sampler2D uImage; out vec4 oColor; void main() { oColor = texture(uImage, at); }");
        // SAFETY: le contexte est actif.
        let empty = unsafe { gl.create_vertex_array().ok() };
        Stage { gl, head, back, over, empty, scenes: vec![], textures: HashMap::new(), programs: vec![], pieces: vec![] }
    }

    pub fn show(&mut self, banner: Option<Banner>) {
        self.clear();
        self.scenes = banner.map(|b| b.scenes).unwrap_or_default();
        let gl = &self.gl;
        // La langue passe après le commun : ses images remplacent celles du même nom.
        for (name, t) in self.scenes.iter_mut().flat_map(|s| s.textures.drain()) {
            let cube = t.faces.len() == 6;
            let (kind, first) = if cube { (glow::TEXTURE_CUBE_MAP, glow::TEXTURE_CUBE_MAP_POSITIVE_X) } else { (glow::TEXTURE_2D, glow::TEXTURE_2D) };
            // SAFETY: le contexte est actif ; chaque image est donnée avec sa vraie taille.
            unsafe {
                let Ok(id) = gl.create_texture() else { continue };
                gl.bind_texture(kind, Some(id));
                for (i, face) in t.faces.iter().enumerate() {
                    let pixels = glow::PixelUnpackData::Slice(Some(face));
                    gl.tex_image_2d(first + i as u32, 0, glow::RGBA8 as i32, t.size[0] as i32, t.size[1] as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, pixels);
                }
                gl.generate_mipmap(kind);
                if let Some((old, _)) = self.textures.insert(name, (id, cube)) {
                    gl.delete_texture(old);
                }
            }
        }
        for (s, scene) in self.scenes.iter().enumerate() {
            for (m, model) in scene.models.iter().enumerate() {
                for (p, part) in model.parts.iter().enumerate() {
                    let Some(material) = model.materials.get(part.material) else { continue };
                    let source = fragment(material);
                    let program = self.programs.iter().position(|p| p.0 == source).or_else(|| {
                        self.programs.push((source.clone(), Program::new(gl, self.head, VERTEX_SHADER, &source)?));
                        Some(self.programs.len() - 1)
                    });
                    // SAFETY: le contexte est actif.
                    let (made, samplers) = unsafe { (load(gl, part), [0x83, 0x93, 0x9B].map(|reg| sampler(gl, material, reg))) };
                    let (Some(program), Some((array, buffers)), [Some(a), Some(b), Some(c)]) = (program, made, samplers) else { continue };
                    let luts = (material.flags & 1 != 0).then(|| self.luts(scene, material)).flatten();
                    self.pieces.push(Piece { scene: s, model: m, part: p, array, buffers, program, samplers: [a, b, c], luts });
                }
            }
        }
        self.pieces.sort_by_key(|p| {
            let model = &self.scenes[p.scene].models[p.model];
            let part = &model.parts[p.part];
            let layer = model.materials[part.material].layer;
            // Les pièces transparentes se superposent : la plus lointaine d'abord.
            (layer, part.priority, if layer > 0 { (part.center[2] * 1000.0) as i64 } else { 0 })
        });
    }

    /// Les tables de lumière d'un matériau et de ses lampes, une par ligne.
    fn luts(&self, scene: &Scene, m: &Material) -> Option<glow::Texture> {
        let mut rows = vec![1.0f32; 512 * ROWS];
        let mut put = |row: usize, name: &(String, String)| {
            if let Some(table) = self.scenes.iter().find_map(|s| s.luts.get(name)) {
                rows[row * 512..][..512].copy_from_slice(table);
            }
        };
        for (i, l) in m.luts.iter().enumerate().filter_map(|(i, l)| Some((i, l.as_ref()?))) {
            put(i, &l.name);
        }
        for (i, light) in self.lamps(scene, m.lights, 0.0).iter().filter(|l| l.glow == Glow::Fragment).take(LIGHTS).enumerate() {
            if let Some(cone) = &light.cone {
                put(6 + i * 2, &cone.name);
            }
            if let Some((_, name)) = &light.range {
                put(7 + i * 2, name);
            }
        }
        let bytes: Vec<u8> = rows.iter().flat_map(|v| v.to_ne_bytes()).collect();
        // SAFETY: le contexte est actif, et `rows` fait 512 × ROWS nombres.
        unsafe {
            let id = self.gl.create_texture().ok()?;
            self.gl.bind_texture(glow::TEXTURE_2D, Some(id));
            self.gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R16F as i32, 512, ROWS as i32, 0, glow::RED, glow::FLOAT, glow::PixelUnpackData::Slice(Some(&bytes)));
            for (name, value) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                self.gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            Some(id)
        }
    }

    /// Les lampes d'un jeu de lumières ; un modèle de langue sans les siennes prend celles du commun.
    fn lamps(&self, scene: &Scene, set: u32, time: f32) -> Vec<Light> {
        let scene = if scene.sets.is_empty() { self.scenes.first().unwrap_or(scene) } else { scene };
        let names = scene.sets.get(&set).map(Vec::as_slice).unwrap_or(&[]);
        let one = |name: &String| {
            let mut light = scene.lights.get(name)?.clone();
            for (_, t) in scene.glows.iter().filter(|g| g.0 == *name) {
                let frame = t.frame(time);
                if t.kind == 5 {
                    (0..3).for_each(|k| light.place[k] = t.curve(7 + k, frame).unwrap_or(light.place[k]));
                } else if let Some(i) = ["Ambient", "Diffuse", "Specular0", "Specular1"].iter().position(|n| *n == t.path) {
                    (0..4).for_each(|k| light.colors[i][k] = t.curve(k, frame).unwrap_or(light.colors[i][k]));
                }
            }
            Some(light)
        };
        names.iter().filter_map(one).collect()
    }

    /// Vrai si l'image change avec le temps.
    pub fn moves(&self) -> bool {
        self.scenes.iter().any(|s| !s.bones.is_empty() || !s.looks.is_empty() || !s.glows.is_empty())
    }

    /// `fade` : de 0, le fond seul, à 1, la bannière entière.
    /// `over` : une image à poser par-dessus, et le signal qu'elle est finie.
    pub fn draw(&self, size: [i32; 2], time: f32, fade: f32, over: Option<(glow::Texture, glow::Fence)>) {
        let gl = &self.gl;
        // SAFETY: le contexte est actif, et tous les objets viennent de lui.
        unsafe {
            gl.viewport(0, 0, size[0], size[1]);
            gl.color_mask(true, true, true, true);
            gl.depth_mask(true);
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            self.backdrop(1.0);
            if fade > 0.0 {
                self.banner(size[0] as f32 / size[1].max(1) as f32, time);
            }
            if fade < 1.0 {
                self.backdrop(1.0 - fade);
            }
            if let (Some((image, done)), Some(over)) = (over, &self.over) {
                gl.wait_sync(done, 0, glow::TIMEOUT_IGNORED);
                gl.disable(glow::DEPTH_TEST);
                gl.disable(glow::CULL_FACE);
                gl.enable(glow::BLEND);
                gl.blend_equation(glow::FUNC_ADD);
                gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.use_program(Some(over.id));
                gl.bind_vertex_array(self.empty);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(image));
                over.int(gl, "uImage", &[0]);
                gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            // Une fenêtre translucide laisserait voir ce qu'il y a derrière.
            gl.color_mask(false, false, false, true);
            gl.clear_color(0.0, 0.0, 0.0, 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
        }
    }

    unsafe fn backdrop(&self, alpha: f32) {
        let (gl, Some(back)) = (&self.gl, &self.back) else { return };
        unsafe {
            gl.disable(glow::DEPTH_TEST);
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::BLEND);
            gl.blend_equation(glow::FUNC_ADD);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(back.id));
            gl.bind_vertex_array(self.empty);
            gl.uniform_1_f32(back.places.get("uAlpha"), alpha);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
    }

    unsafe fn banner(&self, aspect: f32, time: f32) {
        let gl = &self.gl;
        let poses: Vec<Vec<Vec<Matrix>>> = self.scenes.iter().map(|s| s.models.iter().map(|m| pose(m, &s.bones, time)).collect()).collect();
        // Toute la largeur que montrait la 3DS, jamais plus : les bords d'un décor ne doivent pas se voir.
        let across = 1.0 / (15f32.to_radians().tan() * 5.0 / 3.0);
        let projection = [across, across * aspect, -(FAR + NEAR) / (FAR - NEAR), -2.0 * FAR * NEAR / (FAR - NEAR)];
        for piece in &self.pieces {
            let scene = &self.scenes[piece.scene];
            let model = &scene.models[piece.model];
            let part = &model.parts[piece.part];
            let m = &model.materials[part.material];
            let now = look(m, &scene.looks, time);
            let program = &self.programs[piece.program].1;
            let reg = |r: u16| m.regs.get(&r).copied().unwrap_or(0);
            let pose = &poses[piece.scene][piece.model];
            let mut whole = scaled(&euler(model.turn), model.scale);
            (0..3).for_each(|r| whole[r][3] = model.place[r]);
            let mut bones = [[0.0; 4]; 60];
            for (i, slot) in bones.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                let found = part.bones.get(i).and_then(|&b| Some((pose.get(b)?, &model.bones[b])));
                let mut at = found.map_or(IDENTITY, |(at, bone)| face(at, bone));
                if let (2, Some((_, bone))) = (part.skin, found) {
                    at = mul(&at, &bone.undo);
                }
                *slot = mul(&whole, &at);
            }
            let (mut uv, mut source, mut mapping) = ([[0.0; 4]; 6], [0; 3], [0; 3]);
            for (i, c) in now.coords.iter().enumerate() {
                uv[i * 2..i * 2 + 2].copy_from_slice(&slide(c));
                (source[i], mapping[i]) = (c.source as i32, c.mapping as i32);
            }
            let c = &now.colors;
            unsafe {
                gl.use_program(Some(program.id));
                program.vec4(gl, "uBones", &bones);
                program.int(gl, "uSkin", &[part.skin as i32]);
                gl.uniform_3_f32_slice(program.places.get("uEye"), &EYE);
                program.vec4(gl, "uProjection", &[projection]);
                program.vec4(gl, "uUv", &uv);
                program.int(gl, "uSource", &source);
                program.int(gl, "uMapping", &mapping);
                program.vec4(gl, "uConstant", &m.constants.map(|i| c[i]));
                program.vec4(gl, "uEmission", &c[6..7]);
                program.vec4(gl, "uAmbient", &c[7..8]);
                program.vec4(gl, "uDiffuse", &c[8..9]);
                program.vec4(gl, "uSpecular", &c[9..11]);
                gl.uniform_1_f32(program.places.get("uColored"), if part.colored { m.vertex_scale } else { 0.0 });
                self.light(program, m, &self.lamps(scene, m.lights, time));

                for unit in 0..3 {
                    let (texture, cube) = now.maps[unit].and_then(|n| self.textures.get(n)).map_or((None, false), |t| (Some(t.0), t.1));
                    gl.active_texture(glow::TEXTURE0 + unit as u32);
                    gl.bind_texture(if cube { glow::TEXTURE_CUBE_MAP } else { glow::TEXTURE_2D }, texture);
                    gl.bind_sampler(unit as u32, Some(piece.samplers[unit]));
                }
                gl.active_texture(glow::TEXTURE3);
                gl.bind_texture(glow::TEXTURE_2D, piece.luts);
                // Deux lecteurs de genres différents ne peuvent pas partager une unité : celui qui ne sert pas va ailleurs.
                let cube = m.coords.first().is_some_and(|c| c.mapping == 1);
                for (name, unit) in [("uMap0", if cube { 4 } else { 0 }), ("uMap1", 1), ("uMap2", 2), ("uLut", 3), ("uCube", if cube { 0 } else { 5 })] {
                    program.int(gl, name, &[unit]);
                }

                let tests = [glow::NEVER, glow::ALWAYS, glow::EQUAL, glow::NOTEQUAL, glow::LESS, glow::LEQUAL, glow::GREATER, glow::GEQUAL];
                gl.enable(glow::DEPTH_TEST);
                gl.depth_func(if reg(0x107) & 1 != 0 { tests[(reg(0x107) >> 4 & 7) as usize] } else { glow::ALWAYS });
                gl.depth_mask(m.depth & 2 != 0);
                match reg(0x40) & 3 {
                    0 | 3 => gl.disable(glow::CULL_FACE),
                    side => {
                        gl.enable(glow::CULL_FACE);
                        gl.cull_face(if side == 1 { glow::FRONT } else { glow::BACK });
                    }
                }
                match m.lean {
                    Some(units) => {
                        gl.enable(glow::POLYGON_OFFSET_FILL);
                        gl.polygon_offset(0.0, units);
                    }
                    None => gl.disable(glow::POLYGON_OFFSET_FILL),
                }
                blend(gl, reg(0x100), reg(0x101), reg(0x103));
                gl.bind_vertex_array(Some(piece.array));
                gl.draw_elements(glow::TRIANGLES, part.indices.len() as i32, glow::UNSIGNED_SHORT, 0);
            }
        }
        unsafe {
            (0..3).for_each(|unit| gl.bind_sampler(unit, None));
            gl.disable(glow::POLYGON_OFFSET_FILL);
        }
    }

    fn light(&self, program: &Program, m: &Material, lamps: &[Light]) {
        let gl = &self.gl;
        let place = |l: &Light| {
            let aim = unit(l.direction);
            if l.shape == 0 { [-aim[0], -aim[1], -aim[2], 0.0] } else { [l.place[0] - EYE[0], l.place[1] - EYE[1], l.place[2] - EYE[2], 1.0] }
        };
        let of = |glow: Glow| lamps.iter().filter(move |l| l.glow == glow).take(LIGHTS);
        if m.flags & 1 != 0 {
            let (mut places, mut aims, mut colors, mut fades) = ([[0.0; 4]; LIGHTS], [[0.0; 4]; LIGHTS], [[0.0; 4]; LIGHTS * 4], [[0.0, 0.0, -1.0, 1.0]; LIGHTS]);
            for (i, l) in of(Glow::Fragment).enumerate() {
                let aim = unit(l.direction);
                places[i] = place(l);
                aims[i] = [aim[0], aim[1], aim[2], l.two_sided as u8 as f32];
                colors[i * 4..i * 4 + 4].copy_from_slice(&l.colors);
                if let Some(([start, end], _)) = l.range {
                    let span = (end - start).max(0.01);
                    (fades[i][0], fades[i][1]) = (1.0 / span, -start / span);
                }
                if let Some(cone) = &l.cone {
                    (fades[i][2], fades[i][3]) = (cone.input.min(5) as f32, cone.scale);
                }
            }
            program.int(gl, "uLights", &[of(Glow::Fragment).count() as i32]);
            program.vec4(gl, "uLightPlace", &places);
            program.vec4(gl, "uLightAim", &aims);
            program.vec4(gl, "uLightColor", &colors);
            program.vec4(gl, "uLightFade", &fades);
            let around = of(Glow::Ambient).fold([0.0; 4], |sum, l| std::array::from_fn(|i| sum[i] + l.colors[0][i]));
            program.vec4(gl, "uScene", &[around]);
        }
        let mut count = 0;
        if m.flags & 2 != 0 {
            let (mut places, mut colors) = ([[0.0; 4]; LIGHTS], [[0.0; 4]; LIGHTS * 2]);
            for (i, l) in of(Glow::Vertex).enumerate() {
                (places[i], colors[i * 2], colors[i * 2 + 1], count) = (place(l), l.colors[0], l.colors[1], i as i32 + 1);
            }
            program.vec4(gl, "uVertexPlace", &places);
            program.vec4(gl, "uVertexColor", &colors);
        }
        program.int(gl, "uVertexLights", &[count]);
        let sky = of(Glow::Hemisphere).next().filter(|_| m.flags & 4 != 0);
        let sky = sky.map_or([[0.0; 4]; 3], |l| [l.colors[0], l.colors[1], [l.direction[0], l.direction[1], l.direction[2], l.lerp]]);
        program.vec4(gl, "uHemisphere", &sky);
    }

    fn clear(&mut self) {
        let gl = &self.gl;
        // SAFETY: ces objets viennent de ce contexte, actif, et ne servent plus.
        unsafe {
            for p in self.pieces.drain(..) {
                gl.delete_vertex_array(p.array);
                p.buffers.into_iter().for_each(|b| gl.delete_buffer(b));
                p.samplers.into_iter().for_each(|s| gl.delete_sampler(s));
                p.luts.into_iter().for_each(|t| gl.delete_texture(t));
            }
            self.textures.drain().for_each(|t| gl.delete_texture(t.1.0));
        }
    }
}

/// # Safety
/// Le contexte doit être actif.
unsafe fn load(gl: &glow::Context, part: &Part) -> Option<(glow::VertexArray, [glow::Buffer; 2])> {
    let vertices: Vec<u8> = part.vertices.iter().flat_map(|v| v.to_ne_bytes()).collect();
    let indices: Vec<u8> = part.indices.iter().flat_map(|v| v.to_ne_bytes()).collect();
    unsafe {
        let array = gl.create_vertex_array().ok()?;
        gl.bind_vertex_array(Some(array));
        let buffers = [gl.create_buffer().ok()?, gl.create_buffer().ok()?];
        for (kind, buffer, bytes) in [(glow::ARRAY_BUFFER, buffers[0], &vertices), (glow::ELEMENT_ARRAY_BUFFER, buffers[1], &indices)] {
            gl.bind_buffer(kind, Some(buffer));
            gl.buffer_data_u8_slice(kind, bytes, glow::STATIC_DRAW);
        }
        let mut at = 0;
        for (i, size) in [3, 3, 3, 4, 2, 2, 2, 4, 4].into_iter().enumerate() {
            gl.enable_vertex_attrib_array(i as u32);
            gl.vertex_attrib_pointer_f32(i as u32, size, glow::FLOAT, false, VERTEX as i32 * 4, at * 4);
            at += size;
        }
        gl.bind_vertex_array(None);
        Some((array, buffers))
    }
}

/// # Safety
/// Le contexte doit être actif.
unsafe fn sampler(gl: &glow::Context, m: &Material, reg: u16) -> Option<glow::Sampler> {
    let value = m.regs.get(&reg).copied().unwrap_or(0);
    let border = m.regs.get(&(reg - 2)).copied().unwrap_or(0).to_le_bytes().map(|v| v as f32 / 255.0);
    let (near, smooth) = (glow::NEAREST as i32, glow::LINEAR as i32);
    unsafe {
        let id = gl.create_sampler().ok()?;
        for (name, low) in [(glow::TEXTURE_WRAP_S, 12), (glow::TEXTURE_WRAP_T, 8)] {
            let wrap = [glow::CLAMP_TO_EDGE, glow::CLAMP_TO_BORDER, glow::REPEAT, glow::MIRRORED_REPEAT][(value >> low & 3) as usize];
            // Sans bordure (OpenGL ES avant 3.2), le second appel est refusé et le premier reste.
            gl.sampler_parameter_i32(id, name, glow::CLAMP_TO_EDGE as i32);
            gl.sampler_parameter_i32(id, name, wrap as i32);
        }
        gl.sampler_parameter_f32_slice(id, glow::TEXTURE_BORDER_COLOR, &border);
        gl.sampler_parameter_i32(id, glow::TEXTURE_MAG_FILTER, if value & 2 != 0 { smooth } else { near });
        // L'écran a plus de points que celui de la 3DS, mais une pièce lointaine scintillerait sans réductions.
        gl.sampler_parameter_i32(id, glow::TEXTURE_MIN_FILTER, if value & 4 != 0 { glow::LINEAR_MIPMAP_LINEAR as i32 } else { near });
        Some(id)
    }
}

/// # Safety
/// Le contexte doit être actif.
unsafe fn blend(gl: &glow::Context, operation: u32, function: u32, color: u32) {
    const FACTORS: [u32; 16] = [
        glow::ZERO,
        glow::ONE,
        glow::SRC_COLOR,
        glow::ONE_MINUS_SRC_COLOR,
        glow::DST_COLOR,
        glow::ONE_MINUS_DST_COLOR,
        glow::SRC_ALPHA,
        glow::ONE_MINUS_SRC_ALPHA,
        glow::DST_ALPHA,
        glow::ONE_MINUS_DST_ALPHA,
        glow::CONSTANT_COLOR,
        glow::ONE_MINUS_CONSTANT_COLOR,
        glow::CONSTANT_ALPHA,
        glow::ONE_MINUS_CONSTANT_ALPHA,
        glow::SRC_ALPHA_SATURATE,
        glow::ONE,
    ];
    let factor = |low: u32| FACTORS[(function >> low & 15) as usize];
    let equation = |low: u32| [glow::FUNC_ADD, glow::FUNC_SUBTRACT, glow::FUNC_REVERSE_SUBTRACT, glow::MIN, glow::MAX][(function >> low & 7).min(4) as usize];
    let [r, g, b, a] = color.to_le_bytes().map(|v| v as f32 / 255.0);
    unsafe {
        if operation >> 8 & 1 == 0 {
            return gl.disable(glow::BLEND);
        }
        gl.enable(glow::BLEND);
        gl.blend_equation_separate(equation(0), equation(8));
        gl.blend_func_separate(factor(16), factor(20), factor(24), factor(28));
        gl.blend_color(r, g, b, a);
    }
}
