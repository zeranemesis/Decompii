//! La bannière d'un jeu 3DS, celle que le menu HOME anime sur l'écran du haut : un modèle CGFX, ses animations et un jingle CWAV.
//! `stage.rs` la dessine. Un décalage faux rend zéro au lieu de planter : le fichier vient d'une copie que l'on n'a pas vérifiée.
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

/// Trois lignes de quatre : rotation et échelle, puis déplacement.
pub type Matrix = [[f32; 4]; 3];
pub const IDENTITY: Matrix = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]];

/// Position, normale, tangente, couleur, trois coordonnées de texture, quatre os et leurs poids.
pub const VERTEX: usize = 27;

pub struct Banner {
    /// Ce que toutes les langues partagent, puis ce que la langue ajoute.
    pub scenes: Vec<Scene>,
    pub sound: Option<Sound>,
}

#[derive(Default)]
pub struct Scene {
    pub textures: HashMap<String, Texture>,
    pub luts: HashMap<(String, String), Vec<f32>>,
    pub lights: HashMap<String, Light>,
    /// Les lumières de chaque jeu de lumières, par numéro.
    pub sets: HashMap<u32, Vec<String>>,
    pub models: Vec<Model>,
    pub bones: Vec<Track>,
    pub looks: Vec<Track>,
    pub glows: Vec<(String, Track)>,
}

pub struct Texture {
    pub size: [u32; 2],
    /// Une image, ou les six faces d'un cube ; RVBA, première ligne en bas.
    pub faces: Vec<Vec<u8>>,
}

#[derive(Clone, PartialEq)]
pub enum Glow {
    Fragment,
    Hemisphere,
    Vertex,
    Ambient,
}

#[derive(Clone)]
pub struct Light {
    pub glow: Glow,
    /// 0 directionnelle, 1 ponctuelle, 2 projecteur.
    pub shape: u32,
    /// Ambiante, diffuse, spéculaires ; pour un hémisphère, sol puis ciel.
    pub colors: [[f32; 4]; 4],
    pub place: [f32; 3],
    pub direction: [f32; 3],
    pub lerp: f32,
    pub range: Option<([f32; 2], (String, String))>,
    pub cone: Option<Lut>,
    pub two_sided: bool,
}

#[derive(Clone)]
pub struct Lut {
    pub input: u32,
    pub scale: f32,
    pub name: (String, String),
}

pub struct Model {
    pub scale: [f32; 3],
    pub turn: [f32; 3],
    pub place: [f32; 3],
    pub bones: Vec<Bone>,
    /// 1 Maya, 2 SoftImage.
    pub scaling: u32,
    pub materials: Vec<Material>,
    pub parts: Vec<Part>,
}

pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub compensate: bool,
    pub scale: [f32; 3],
    pub turn: [f32; 3],
    pub place: [f32; 3],
    pub undo: Matrix,
    pub billboard: u32,
}

pub struct Part {
    pub material: usize,
    pub priority: u8,
    pub bones: Vec<usize>,
    /// 0 un seul os, 1 un os par sommet, 2 quatre os pondérés.
    pub skin: u32,
    pub colored: bool,
    pub tangents: bool,
    pub vertices: Vec<f32>,
    pub indices: Vec<u16>,
    pub center: [f32; 3],
}

pub struct Material {
    pub name: String,
    pub flags: u32,
    pub layer: u32,
    /// Constantes 0 à 5, émission, ambiante, diffuse, spéculaires 0 et 1 : l'ordre où les étages les désignent.
    pub colors: [[f32; 4]; 11],
    pub vertex_scale: f32,
    pub regs: HashMap<u16, u32>,
    pub depth: u32,
    pub lean: Option<f32>,
    pub coords: Vec<Coord>,
    pub shared_second: bool,
    pub maps: [Option<String>; 3],
    pub constants: [usize; 6],
    pub shine: u32,
    pub fresnel: u32,
    pub bump: Option<usize>,
    pub bump_kind: u32,
    pub renormalize: bool,
    pub luts: [Option<Lut>; 6],
    pub lights: u32,
}

#[derive(Clone)]
pub struct Coord {
    pub source: u32,
    /// 0 coordonnées, 1 cube, 2 sphère.
    pub mapping: u32,
    pub maker: u32,
    pub scale: [f32; 2],
    pub turn: f32,
    pub shift: [f32; 2],
}

pub struct Track {
    pub path: String,
    pub kind: u32,
    /// Durée en images, à 60 par seconde ; `None` si elle ne boucle pas.
    pub frames: f32,
    pub looped: bool,
    pub curves: Vec<Option<Curve>>,
    /// Échelles, rotations et places image par image.
    pub baked: [Vec<[f32; 4]>; 3],
    pub maps: Vec<String>,
}

pub struct Curve {
    start: f32,
    end: f32,
    after: u8,
    /// Comment rejoindre la clé suivante (0 hermite, 1 palier, 2 linéaire), puis image, valeur, pentes d'arrivée et de départ.
    keys: Vec<(u8, [f32; 4])>,
}

#[derive(Debug, PartialEq)]
pub struct Sound {
    pub rate: u32,
    pub channels: Vec<Vec<i16>>,
}

impl Curve {
    pub fn at(&self, frame: f32) -> f32 {
        let (Some(first), Some(last)) = (self.keys.first(), self.keys.last()) else { return 0.0 };
        let (span, mut t) = (self.end - self.start, frame);
        if t > self.end && span > 0.0 {
            let turns = (t - self.start) / span;
            t = match self.after {
                1 => self.start + turns.fract() * span,
                2 if turns as i32 % 2 == 1 => self.end - turns.fract() * span,
                2 => self.start + turns.fract() * span,
                _ => t,
            };
        }
        let next = self.keys.partition_point(|k| k.1[0] <= t);
        if next == 0 {
            return first.1[1];
        }
        let (Some((shape, a)), Some((_, b))) = (self.keys.get(next - 1), self.keys.get(next)) else { return last.1[1] };
        let (gone, w) = (t - a[0], (t - a[0]) / (b[0] - a[0]));
        match shape {
            1 => a[1],
            2 => a[1] + (b[1] - a[1]) * w,
            _ => a[1] + (a[1] - b[1]) * (2.0 * w - 3.0) * w * w + gone * (w - 1.0) * (a[3] * (w - 1.0) + b[2] * w),
        }
    }
}

impl Track {
    pub fn frame(&self, time: f32) -> f32 {
        let at = time * 60.0;
        if self.looped && self.frames > 0.0 { at % self.frames } else { at.min(self.frames) }
    }

    pub fn curve(&self, i: usize, frame: f32) -> Option<f32> {
        Some(self.curves.get(i)?.as_ref()?.at(frame))
    }
}

/// Un fichier en petit-boutiste dont les adresses sont relatives à l'endroit où elles sont écrites.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn get<const N: usize>(&self, at: usize) -> [u8; N] {
        self.0.get(at..at.saturating_add(N)).and_then(|b| b.try_into().ok()).unwrap_or([0; N])
    }
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes(self.get(at))
    }
    fn u32(&self, at: usize) -> u32 {
        u32::from_le_bytes(self.get(at))
    }
    fn f32(&self, at: usize) -> f32 {
        Some(f32::from_le_bytes(self.get(at))).filter(|v| v.is_finite()).unwrap_or(0.0)
    }
    fn vec<const N: usize>(&self, at: usize) -> [f32; N] {
        std::array::from_fn(|i| self.f32(at + i * 4))
    }
    fn matrix(&self, at: usize) -> Matrix {
        std::array::from_fn(|i| self.vec(at + i * 16))
    }
    /// Où mène l'adresse écrite ici ; `usize::MAX / 2`, où tout se lit zéro, si elle est vide.
    fn to(&self, at: usize) -> usize {
        match self.u32(at) as i32 {
            0 => usize::MAX / 2,
            v => at.wrapping_add_signed(v as isize).min(usize::MAX / 2),
        }
    }
    fn text(&self, at: usize) -> String {
        let bytes = self.0.get(self.to(at)..).unwrap_or(&[]);
        String::from_utf8_lossy(&bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(0)]).into_owned()
    }
    /// Un nombre d'éléments, borné par ce que le fichier peut contenir.
    fn count(&self, at: usize) -> usize {
        (self.u32(at) as usize).min(self.0.len() / 4)
    }
    /// Une liste d'adresses : le nombre, puis où elle est.
    fn list(&self, at: usize) -> Vec<usize> {
        let first = self.to(at + 4);
        (0..self.count(at)).map(|i| self.to(first + i * 4)).filter(|&p| p < self.0.len()).collect()
    }
    /// Un dictionnaire : le nombre, puis où il est.
    fn dict(&self, at: usize) -> Vec<(String, usize)> {
        let first = self.to(at + 4) + 0x1C;
        (0..self.count(at)).map(|i| first + i * 16).map(|e| (self.text(e + 8), self.to(e + 12))).filter(|e| e.1 < self.0.len()).collect()
    }
    fn raw(&self, at: usize) -> &[u8] {
        let first = self.to(at + 4);
        self.0.get(first..first.saturating_add(self.u32(at) as usize)).unwrap_or(&[])
    }
    /// Des commandes du processeur graphique, rangées par registre.
    fn commands(&self, at: usize, words: usize, mut write: impl FnMut(u16, u32)) {
        let (mut i, words) = (0, words.min(self.0.len() / 4));
        while i + 1 < words {
            let (value, head) = (self.u32(at + i * 4), self.u32(at + i * 4 + 4));
            let (mut reg, more) = (head as u16, (head >> 20 & 0x7FF) as usize);
            write(reg, value);
            i += 2;
            for _ in 0..more.min(words - i) {
                reg = reg.wrapping_add((head >> 31) as u16);
                write(reg, self.u32(at + i * 4));
                i += 1;
            }
            i += i & 1;
        }
    }
}

fn unpack(b: &[u8]) -> Option<Vec<u8>> {
    let size = u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize;
    if size & 0xFF != 0x11 || size >> 8 > 32 << 20 {
        return None;
    }
    let (size, mut at, mut out) = (size >> 8, 4, Vec::with_capacity(size >> 8));
    while out.len() < size {
        let flags = *b.get(at)?;
        at += 1;
        for bit in (0..8).rev() {
            if out.len() >= size {
                break;
            }
            if flags >> bit & 1 == 0 {
                out.push(*b.get(at)?);
                at += 1;
                continue;
            }
            let v = |i: usize| b.get(at + i).map(|&v| v as usize);
            let (len, back, used) = match v(0)? >> 4 {
                0 => (((v(0)? & 15) << 4 | v(1)? >> 4) + 0x11, (v(1)? & 15) << 8 | v(2)?, 3),
                1 => (((v(0)? & 15) << 12 | v(1)? << 4 | v(2)? >> 4) + 0x111, (v(2)? & 15) << 8 | v(3)?, 4),
                n => (n + 1, (v(0)? & 15) << 8 | v(1)?, 2),
            };
            at += used;
            for _ in 0..len {
                out.push(*out.get(out.len().checked_sub(back + 1)?)?);
            }
        }
    }
    Some(out)
}

/// Le bloc `banner` de la copie d'un jeu.
fn extract(rom: &Path) -> Option<Vec<u8>> {
    let mut f = File::open(rom).ok()?;
    let mut read = |at: u64, len: usize| {
        let mut out = vec![0; len];
        f.seek(SeekFrom::Start(at)).ok()?;
        f.read_exact(&mut out).ok()?;
        Some(out)
    };
    let mut head = read(0, 0x200)?;
    let mut base = 0;
    if &head[0x100..0x104] == b"NCSD" {
        base = Bytes(&head).u32(0x120) as u64 * 0x200;
        head = read(base, 0x200)?;
    }
    if &head[0x100..0x104] != b"NCCH" {
        return None;
    }
    let exefs = base + Bytes(&head).u32(0x1A0) as u64 * 0x200;
    let table = read(exefs, 0xA0)?;
    let entry = table.chunks_exact(16).find(|e| &e[..8] == b"banner\0\0")?;
    let (at, len) = (Bytes(entry).u32(8), Bytes(entry).u32(12));
    read(exefs + 0x200 + at as u64, Some(len as usize).filter(|&l| l < 16 << 20)?)
}

impl Banner {
    pub fn open(rom: &Path, language: &str) -> Option<Banner> {
        Banner::read(&extract(rom)?, language)
    }

    pub fn read(b: &[u8], language: &str) -> Option<Banner> {
        let file = Bytes(b);
        if b.get(..4)? != b"CBMD" {
            return None;
        }
        // Les langues d'Europe, dans l'ordre du fichier ; les autres régions suivent.
        let wanted = ["en", "fr", "de", "it", "es", "nl", "pt", "ru", "ja"].iter().position(|l| *l == language).map_or(1, |i| i + 1);
        let model = |i: usize| Some(file.u32(8 + i * 4) as usize).filter(|&at| at > 0).and_then(|at| unpack(b.get(at..)?));
        let local = [wanted, 1, 10].into_iter().chain(1..14).find_map(model);
        let scenes: Vec<Scene> = [model(0), local].iter().flatten().filter_map(|b| scene(b)).collect();
        let sound = b.get(Some(file.u32(0x84) as usize).filter(|&at| at > 0)?..).and_then(sound);
        (!scenes.is_empty()).then_some(Banner { scenes, sound })
    }
}

fn scene(b: &[u8]) -> Option<Scene> {
    let f = Bytes(b);
    if b.get(..4)? != b"CGFX" {
        return None;
    }
    let part = |i: usize| f.dict(f.u16(6) as usize + 8 + i * 8);
    let mut out = Scene { models: part(0).iter().map(|m| model(&f, m.1)).collect(), ..Default::default() };
    for (name, at) in part(1) {
        out.textures.insert(name, texture(&f, at)?);
    }
    for (table, at) in part(2) {
        for (name, at) in f.dict(at + 0x18) {
            out.luts.insert((table.clone(), name), lut(&f, at));
        }
    }
    out.lights = part(6).into_iter().filter_map(|(name, at)| Some((name, light(&f, at)?))).collect();
    for (_, at) in part(8) {
        for set in f.list(at + 0x20) {
            out.sets.entry(f.u32(set)).or_default().extend(f.list(set + 4).iter().map(|&l| f.text(l + 4)));
        }
    }
    out.bones = part(9).iter().flat_map(|a| tracks(&f, a.1)).collect();
    out.looks = part(10).iter().flat_map(|a| tracks(&f, a.1)).collect();
    out.glows = part(13).into_iter().flat_map(|(name, at)| tracks(&f, at).into_iter().map(move |t| (name.clone(), t))).collect();
    Some(out)
}

fn lut_name(f: &Bytes, at: usize) -> Option<(String, String)> {
    let found = f.to(at);
    (found < f.0.len()).then(|| (f.text(found + 4), f.text(found + 8)))
}

fn lut_use(f: &Bytes, at: usize) -> Option<Lut> {
    let at = f.to(at);
    let scale = [1.0, 2.0, 4.0, 8.0, 1.0, 1.0, 0.25, 0.5][f.u32(at + 4) as usize & 7];
    Some(Lut { input: f.u32(at), scale, name: lut_name(f, at + 8)? })
}

/// 512 valeurs, pour une entrée de -1 à 1.
fn lut(f: &Bytes, at: usize) -> Vec<f32> {
    let (mut table, mut i) = ([0.0; 256], 0);
    f.commands(f.to(at + 0x10), f.count(at + 0x0C) / 4, |reg, value| match reg {
        0x1C5 => i = value as usize & 0xFF,
        0x1C8..=0x1CF => {
            table[i & 0xFF] = (value & 0xFFF) as f32 / 4095.0;
            i += 1;
        }
        _ => {}
    });
    let absolute = f.u32(at + 8) & 0xFF != 0;
    (0..512)
        .map(|i| match i {
            _ if absolute => table[(i as usize).saturating_sub(256)],
            256.. => table[(i - 256) / 2],
            _ => table[128 + i / 2],
        })
        .collect()
}

fn light(f: &Bytes, at: usize) -> Option<Light> {
    let mut l = Light {
        glow: Glow::Ambient,
        shape: f.u32(at + 0xB8),
        colors: [[0.0; 4]; 4],
        place: f.vec(at + 0x48),
        direction: [0.0, -1.0, 0.0],
        lerp: 0.0,
        range: None,
        cone: None,
        two_sided: false,
    };
    if f.u32(at + 0xB4) & 0xFF == 0 {
        return None;
    }
    match f.u32(at) {
        0x400000A2 => {
            l.glow = Glow::Fragment;
            l.colors = std::array::from_fn(|i| f.vec(at + 0xBC + i * 16));
            l.direction = f.vec(at + 0x10C);
            let flags = f.u32(at + 0x130);
            l.two_sided = flags & 2 != 0;
            l.range = lut_name(f, at + 0x118).filter(|_| flags & 4 != 0).map(|name| (f.vec(at + 0x120), name));
            l.cone = lut_use(f, at + 0x11C).filter(|_| l.shape == 2);
        }
        0x40000122 => {
            l.glow = Glow::Hemisphere;
            (l.colors[0], l.colors[1]) = (f.vec(at + 0xB8), f.vec(at + 0xC8));
            (l.direction, l.lerp) = (f.vec(at + 0xD8), f.f32(at + 0xE4));
        }
        0x40000222 => {
            l.glow = Glow::Vertex;
            (l.colors[0], l.colors[1]) = (f.vec(at + 0xBC), f.vec(at + 0xCC));
            l.direction = f.vec(at + 0xDC);
        }
        0x40000422 => l.colors[0] = f.vec(at + 0xB8),
        _ => return None,
    }
    Some(l)
}

fn model(f: &Bytes, at: usize) -> Model {
    let (mut bones, mut scaling) = (vec![], 0);
    if f.u32(at) & 0x80 != 0 {
        let skeleton = f.to(at + 0xE0);
        scaling = f.u32(skeleton + 0x24);
        let all = f.dict(skeleton + 0x18);
        bones = all
            .iter()
            .map(|(name, b)| Bone {
                name: name.clone(),
                // Un parent est toujours rangé avant ses enfants ; le reste serait une boucle.
                parent: Some(f.u32(b + 0x0C) as usize).filter(|&p| p < f.u32(b + 8) as usize),
                compensate: f.u32(b + 4) & 1 << 5 != 0,
                scale: f.vec(b + 0x20),
                turn: f.vec(b + 0x2C),
                place: f.vec(b + 0x38),
                undo: f.matrix(b + 0xA4),
                billboard: f.u32(b + 0xD4),
            })
            .collect();
        // Les pièces désignent un os par son numéro, pas par sa place dans le dictionnaire.
        let mut order: Vec<u32> = all.iter().map(|b| f.u32(b.1 + 8)).collect();
        for i in 0..bones.len() {
            while (order[i] as usize) < bones.len() && order[i] as usize != i && order[order[i] as usize] != order[i] {
                let to = order[i] as usize;
                bones.swap(i, to);
                order.swap(i, to);
            }
        }
    }
    let shapes = f.list(at + 0xC4);
    let parts = f.list(at + 0xB4).into_iter().filter(|m| f.get::<1>(m + 0x24)[0] != 0).filter_map(|m| Some((m, *shapes.get(f.u32(m + 0x18) as usize)?)));
    Model {
        // La matrice qui suit n'est pas toujours calculée : la console la refait à partir de ces trois-là.
        scale: f.vec(at + 0x30),
        turn: f.vec(at + 0x3C),
        place: f.vec(at + 0x48),
        bones,
        scaling,
        materials: f.dict(at + 0xBC).iter().map(|(name, m)| material(f, name, *m)).collect(),
        parts: parts.flat_map(|(m, shape)| pieces(f, m, shape)).collect(),
    }
}

fn pieces(f: &Bytes, mesh: usize, shape: usize) -> Vec<Part> {
    let mut vertices = vec![];
    let mut seen = [false; 12];
    // Où va chaque attribut dans un sommet, et combien de nombres il a.
    let slots = [(0, 3), (3, 3), (6, 3), (9, 4), (13, 2), (15, 2), (17, 2), (19, 4), (23, 4)];
    for buffer in f.list(shape + 0x38) {
        match f.u32(buffer) {
            0x4000_0002 => {
                let (raw, stride) = (f.raw(buffer + 0x14), f.u32(buffer + 0x24) as usize);
                if stride == 0 {
                    continue;
                }
                let rows = raw.len() / stride;
                vertices.resize(vertices.len().max(rows * VERTEX), 0.0);
                for a in f.list(buffer + 0x28) {
                    let name = f.u32(a + 4) as usize;
                    let Some(&(slot, room)) = slots.get(name) else { continue };
                    seen[name] = true;
                    let (kind, scale, offset) = (f.u32(a + 0x24), f.f32(a + 0x2C), f.u32(a + 0x30) as usize);
                    let wide = match kind {
                        0x1400 | 0x1401 => 1,
                        0x1402 | 0x1403 => 2,
                        _ => 4,
                    };
                    for row in 0..rows {
                        for i in 0..room.min(f.u32(a + 0x28) as usize) {
                            let (raw, p) = (Bytes(raw), row * stride + offset + i * wide);
                            let v = match kind {
                                0x1400 => raw.get::<1>(p)[0] as i8 as f32,
                                0x1401 => raw.get::<1>(p)[0] as f32,
                                0x1402 => raw.u16(p) as i16 as f32,
                                0x1403 => raw.u16(p) as f32,
                                _ => raw.f32(p),
                            };
                            vertices[row * VERTEX + slot + i] = v * scale;
                        }
                    }
                }
            }
            0x8000_0000 => {
                let name = f.u32(buffer + 4) as usize;
                let Some(&(slot, room)) = slots.get(name) else { continue };
                seen[name] = true;
                let first = f.to(buffer + 0x1C);
                for vertex in vertices.chunks_exact_mut(VERTEX) {
                    for i in 0..room.min(f.u32(buffer + 0x18) as usize) {
                        vertex[slot + i] = f.f32(first + i * 4);
                    }
                }
            }
            _ => {}
        }
    }
    let shift: [f32; 3] = f.vec(shape + 0x20);
    for vertex in vertices.chunks_exact_mut(VERTEX) {
        (0..3).for_each(|i| vertex[i] += shift[i]);
    }
    let count = vertices.len() / VERTEX;
    let center = f.vec(f.to(shape + 0x1C) + 4);
    let parts = f.list(shape + 0x2C).into_iter().map(|part| {
        let faces = f.list(part + 0x0C).into_iter().flat_map(|face| f.list(face));
        let indices = faces.flat_map(|d| {
            let raw = f.raw(d + 8);
            if f.u32(d) == 0x1403 { raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() } else { raw.iter().map(|&i| i as u16).collect::<Vec<_>>() }
        });
        Part {
            material: f.u32(mesh + 0x1C) as usize,
            priority: f.get::<1>(mesh + 0x25)[0],
            bones: (0..f.count(part)).map(|i| f.u32(f.to(part + 4) + i * 4) as usize).collect(),
            skin: f.u32(part + 8),
            colored: seen[3],
            tangents: seen[2],
            vertices: vertices.clone(),
            indices: indices.filter(|&i| (i as usize) < count).collect(),
            center,
        }
    });
    parts.collect()
}

fn material(f: &Bytes, name: &str, at: usize) -> Material {
    let mut regs = HashMap::new();
    for (at, words) in [(at + 0x110, 2), (at + 0x11C, 4), (at + 0x140, 6)] {
        f.commands(at, words, |reg, value| _ = regs.insert(reg, value));
    }
    let shader = f.to(at + 0x288);
    for stage in 0..6 {
        f.commands(shader + 0x30 + stage * 28, 6, |reg, value| _ = regs.insert(reg, value));
    }
    f.commands(shader + 0xD4, 2, |reg, value| _ = regs.insert(reg, value));
    f.commands(shader + 0xDC, 6, |reg, value| _ = regs.insert(reg, value));
    let maps = std::array::from_fn(|i| {
        let mapper = f.to(at + 0x274 + i * 4);
        f.commands(mapper + 0x10, 14, |reg, value| _ = regs.entry(reg).or_insert(value));
        let map = f.to(mapper + 8);
        (map < f.0.len()).then(|| f.text(map + if f.u32(map) == 0x2000_0004 { 0x18 } else { 0x0C }))
    });
    let color = |i: usize| f.vec(at + 0x24 + i * 16);
    let luts = f.to(shader + 0x28);
    let used = f.u32(at + 0x168).min(3) as usize;
    Material {
        name: name.into(),
        flags: f.u32(at + 0x18),
        layer: f.u32(at + 0x20),
        colors: [5, 6, 7, 8, 9, 10, 0, 1, 2, 3, 4].map(color),
        vertex_scale: f.f32(at + 0x24 + 28),
        regs,
        depth: f.u32(at + 0x118),
        lean: (f.u32(at + 0x104) & 0xFF != 0).then(|| f.f32(at + 0x10C)),
        coords: (0..used)
            .map(|i| at + 0x16C + i * 88)
            .map(|c| Coord { source: f.u32(c), mapping: f.u32(c + 4), maker: f.u32(c + 12), scale: f.vec(c + 16), turn: f.f32(c + 24), shift: f.vec(c + 28) })
            .collect(),
        shared_second: (1..4).contains(&f.u32(at + 0x1C)),
        maps,
        constants: std::array::from_fn(|i| f.u32(shader + 0x2C + i * 28).min(10) as usize),
        shine: f.u32(shader + 0x10),
        fresnel: f.u32(shader + 0x18),
        bump: (f.u32(shader + 0x20) != 0).then(|| f.u32(shader + 0x1C).min(2) as usize),
        bump_kind: f.u32(shader + 0x20),
        renormalize: f.u32(shader + 0x24) & 0xFF != 0,
        luts: std::array::from_fn(|i| lut_use(f, luts + i * 4)),
        lights: f.u32(at + 0x298),
    }
}

fn tracks(f: &Bytes, at: usize) -> Vec<Track> {
    let (looped, frames) = (f.u32(at + 0x10) & 1 != 0, f.f32(at + 0x14));
    let one = |(path, e): (String, usize)| {
        let (flags, kind, body) = (f.u32(e), f.u32(e + 0x10), e + 0x14);
        let mut t = Track { path, kind, frames, looped, curves: vec![], baked: Default::default(), maps: vec![] };
        let curves = |count: usize, fixed: u32| (0..count).map(|i| curve(f, body + i * 4, flags >> (fixed as usize + i) & 1 != 0, flags >> (fixed as usize + count + i) & 1 != 0)).collect();
        match kind {
            0 => t.curves = curves(1, 0),
            3 => t.curves = curves(2, 0),
            4 => t.curves = curves(3, 0),
            5 => t.curves = curves(10, 6),
            6 => t.curves = curves(4, 0),
            7 => {
                t.curves = vec![curve(f, body, false, false)];
                t.maps = f.list(body + 4).iter().map(|&m| f.text(m + 0x18)).collect();
            }
            8 => {
                // Écrits dans l'ordre rotation, place, échelle.
                for (i, (slot, bit, wide)) in [(1, 1, 4), (2, 0, 3), (0, 2, 3)].into_iter().enumerate() {
                    let data = f.to(body + i * 4);
                    if flags >> (bit + 3) & 1 != 0 || data >= f.0.len() {
                        continue;
                    }
                    let count = if f.u32(data + 12) != 0 { 1.0 } else { f.f32(data + 4) - f.f32(data) };
                    let room = (f.0.len() - data) / ((wide + 1) * 4);
                    t.baked[slot] = (0..(count as usize).min(room)).map(|k| data + 16 + k * (wide + 1) * 4).map(|p| if wide == 4 { f.vec(p) } else { let v: [f32; 3] = f.vec(p); [v[0], v[1], v[2], 0.0] }).collect();
                }
            }
            _ => {}
        }
        t
    };
    f.dict(at + 0x18).into_iter().map(one).collect()
}

fn curve(f: &Bytes, at: usize, fixed: bool, missing: bool) -> Option<Curve> {
    let constant = |v| Some(Curve { start: 0.0, end: 0.0, after: 0, keys: vec![(1, [0.0, v, 0.0, 0.0])] });
    if missing {
        return None;
    }
    if fixed {
        return constant(f.f32(at));
    }
    let group = f.to(at);
    if group >= f.0.len() {
        return None;
    }
    if f.u32(group + 12) & 2 != 0 {
        return constant(f.f32(group + 16));
    }
    let mut out = Curve { start: f.f32(group), end: f.f32(group + 4), after: f.get::<1>(group + 9)[0], keys: vec![] };
    for s in (0..f.count(group + 16)).map(|i| f.to(group + 20 + i * 4)).take_while(|&s| s < f.0.len()) {
        let (format, count) = (f.u32(s + 8), f.count(s + 12));
        let packing = format >> 5;
        let shape = match (packing, format & 4) {
            (6 | 7, 0) => 1,
            (6 | 7, _) => 2,
            _ => 0,
        };
        let (scale, offset, first) = if matches!(packing, 0 | 3 | 6) { (1.0, 0.0, s + 20) } else { (f.f32(s + 20), f.f32(s + 24), s + 28) };
        let signed = |v: u32, low: u32| ((v << (20 - low)) as i32 >> 20) as f32 / 32.0;
        let size = [16, 8, 6, 12, 6, 4, 8, 4][packing as usize & 7];
        for k in (0..count.min(f.0.len() / size)).map(|i| first + i * size) {
            let word = f.u32(k);
            let [frame, value, a, b] = match packing {
                0 => f.vec(k),
                1 => [(word & 0xFFF) as f32, (word >> 12) as f32, f.u16(k + 4) as i16 as f32 / 256.0, f.u16(k + 6) as i16 as f32 / 256.0],
                2 => {
                    let slopes = f.u32(k + 2) >> 8;
                    [(word & 0xFF) as f32, (word >> 8 & 0xFFFF) as f32, signed(slopes, 0), signed(slopes, 12)]
                }
                3 => [f.f32(k), f.f32(k + 4), f.f32(k + 8), f.f32(k + 8)],
                4 => {
                    let slope = f.u16(k + 4) as i16 as f32 / 256.0;
                    [f.u16(k) as f32 / 32.0, f.u16(k + 2) as f32, slope, slope]
                }
                5 => [(word & 0xFF) as f32, (word >> 8 & 0xFFF) as f32, signed(word >> 8, 12), signed(word >> 8, 12)],
                6 => [f.f32(k), f.f32(k + 4), 0.0, 0.0],
                _ => [(word & 0xFFF) as f32, (word >> 12) as f32, 0.0, 0.0],
            };
            // Les images d'un segment se comptent depuis son début.
            out.keys.push((shape, [f.f32(s) + frame, value * scale + offset, a, b]));
        }
    }
    Some(out)
}

fn texture(f: &Bytes, at: usize) -> Option<Texture> {
    let (h, w, format) = (f.u32(at + 0x18), f.u32(at + 0x1C), f.u32(at + 0x34));
    if !(8..=1024).contains(&w) || !(8..=1024).contains(&h) || (w | h) & 7 != 0 {
        return None;
    }
    let faces = if f.u32(at) == 0x2000_0009 { 6 } else { 1 };
    let faces = (0..faces).map(|i| decode(f.raw(f.to(at + 0x38 + i * 4) + 8), w as usize, h as usize, format)).collect();
    Some(Texture { size: [w, h], faces })
}

fn decode(raw: &[u8], w: usize, h: usize, format: u32) -> Vec<u8> {
    let mut out = vec![0; w * h * 4];
    let raw = Bytes(raw);
    let five = |v: u16, low: u32| ((v >> low & 31) * 255 / 31) as u8;
    for tile in 0..w * h / 64 {
        let (left, top) = (tile % (w / 8) * 8, tile / (w / 8) * 8);
        for i in 0..64 {
            // Dans un carreau de 8, les pixels suivent une courbe en Z.
            let x = i & 1 | i >> 1 & 2 | i >> 2 & 4;
            let y = i >> 1 & 1 | i >> 2 & 2 | i >> 3 & 4;
            let n = tile * 64 + i;
            let byte = |at: usize| raw.get::<1>(at)[0];
            let half = |at: usize| (byte(at / 2) >> (at % 2 * 4) & 15) * 17;
            let v = raw.u16(n * 2);
            let pixel = match format {
                0 => [byte(n * 4 + 3), byte(n * 4 + 2), byte(n * 4 + 1), byte(n * 4)],
                1 => [byte(n * 3 + 2), byte(n * 3 + 1), byte(n * 3), 255],
                2 => [five(v, 11), five(v, 6), five(v, 1), (v & 1) as u8 * 255],
                3 => [five(v, 11), ((v >> 5 & 63) * 255 / 63) as u8, five(v, 0), 255],
                4 => [(v >> 12) as u8 * 17, (v >> 8 & 15) as u8 * 17, (v >> 4 & 15) as u8 * 17, (v & 15) as u8 * 17],
                5 => [byte(n * 2 + 1), byte(n * 2 + 1), byte(n * 2 + 1), byte(n * 2)],
                6 => [byte(n * 2 + 1), byte(n * 2), 0, 255],
                7 => [byte(n), byte(n), byte(n), 255],
                8 => [0, 0, 0, byte(n)],
                9 => [byte(n) >> 4, byte(n) >> 4, byte(n) >> 4, byte(n) & 15].map(|v| v * 17),
                10 => [half(n), half(n), half(n), 255],
                11 => [0, 0, 0, half(n)],
                12 | 13 => {
                    let block = (tile * 4 + (y / 4) * 2 + x / 4) * if format == 13 { 16 } else { 8 };
                    let alpha = if format == 13 { half(block * 2 + (x & 3) * 4 + (y & 3)) } else { 255 };
                    let [r, g, b] = etc1(u64::from_le_bytes(raw.get(block + if format == 13 { 8 } else { 0 })), x & 3, y & 3);
                    [r, g, b, alpha]
                }
                _ => [255, 0, 255, 255],
            };
            let at = ((h - 1 - top - y) * w + left + x) * 4;
            out[at..at + 4].copy_from_slice(&pixel);
        }
    }
    out
}

fn etc1(b: u64, x: usize, y: usize) -> [u8; 3] {
    const SHADES: [[i32; 2]; 8] = [[2, 8], [5, 17], [9, 29], [13, 42], [18, 60], [24, 80], [33, 106], [47, 183]];
    let second = if b >> 32 & 1 != 0 { y > 1 } else { x > 1 };
    let shade = SHADES[(b >> if second { 34 } else { 37 } & 7) as usize];
    let bit = x * 4 + y;
    let step = shade[(b >> bit & 1) as usize] * if b >> (bit + 16) & 1 != 0 { -1 } else { 1 };
    [56, 48, 40].map(|low| {
        let base = if b >> 33 & 1 != 0 {
            let first = (b >> (low + 3) & 31) as i32;
            let v = if second { first + ((b >> low & 7) as i32 ^ 4) - 4 } else { first };
            (v << 3 | v >> 2) & 0xFF
        } else {
            (b >> if second { low } else { low + 4 } & 15) as i32 * 17
        };
        (base + step).clamp(0, 255) as u8
    })
}

fn sound(b: &[u8]) -> Option<Sound> {
    let f = Bytes(b);
    if b.get(..4)? != b"CWAV" {
        return None;
    }
    let (info, data) = (f.u32(0x18) as usize, f.u32(0x24) as usize);
    let (kind, rate, samples) = (f.get::<1>(info + 8)[0], f.u32(info + 12), f.u32(info + 20) as usize);
    let list = info + 0x1C;
    let samples = samples.min(48000 * 10);
    let one = |i: usize| {
        let channel = list + f.u32(list + 4 + i * 8 + 4) as usize;
        let (at, extra) = (data + 8 + f.u32(channel + 4) as usize, channel + f.u32(channel + 12) as usize);
        match kind {
            0 => (0..samples).map(|i| (f.get::<1>(at + i)[0] as i8 as i16) << 8).collect(),
            1 => (0..samples).map(|i| f.u16(at + i * 2) as i16).collect(),
            _ => dsp(&f, at, extra, samples),
        }
    };
    let channels: Vec<Vec<i16>> = (0..f.count(list).min(2)).map(one).collect();
    (kind < 3 && (4000..=96000).contains(&rate) && !channels.is_empty()).then_some(Sound { rate, channels })
}

fn dsp(f: &Bytes, at: usize, extra: usize, samples: usize) -> Vec<i16> {
    let signed = |at: usize| f.u16(at) as i16 as i32;
    let (mut a, mut b) = (signed(extra + 34), signed(extra + 36));
    let mut out = Vec::with_capacity(samples);
    for i in 0..samples {
        let frame = at + i / 14 * 8;
        let head = f.get::<1>(frame)[0] as usize;
        let (c1, c2) = (signed(extra + (head >> 4 & 7) * 4), signed(extra + (head >> 4 & 7) * 4 + 2));
        let byte = f.get::<1>(frame + 1 + i % 14 / 2)[0];
        let nibble = ((if i % 2 == 0 { byte & 0xF0 } else { byte << 4 }) as i8 >> 4) as i32;
        let v = ((((nibble << (head & 15)) << 11) + 1024 + c1 * a + c2 * b) >> 11).clamp(-32768, 32767);
        (a, b) = (v, a);
        out.push(v as i16);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacks_runs() {
        // Trois octets tels quels, puis six copies de ce qui précède de trois.
        assert_eq!(unpack(&[0x11, 9, 0, 0, 0b0001_0000, b'a', b'b', b'c', 0x50, 0x02]).unwrap(), b"abcabcabc");
        assert!(unpack(&[0x11, 9, 0, 0, 0b1000_0000, 0x50, 0x02]).is_none());
    }

    #[test]
    fn curves_pass_through_their_keys() {
        let mut c = Curve { start: 0.0, end: 10.0, after: 0, keys: vec![(0, [0.0, 1.0, 0.0, 0.0]), (0, [10.0, 3.0, 0.0, 0.0])] };
        assert_eq!([c.at(-1.0), c.at(0.0), c.at(5.0), c.at(10.0), c.at(99.0)], [1.0, 1.0, 2.0, 3.0, 3.0]);
        c.keys[0].0 = 1;
        assert_eq!(c.at(9.0), 1.0);
        (c.keys[0].0, c.after) = (2, 1);
        assert_eq!(c.at(15.0), 2.0);
    }

    #[test]
    fn packed_keys_count_from_their_segment() {
        // Une courbe à un segment, des images 16 à 54, en clés de 48 bits : image sur 5 bits de fraction, valeur, pente.
        let mut b = vec![0u8; 68];
        let mut put = |at: usize, v: &[u8]| b[at..at + v.len()].copy_from_slice(v);
        put(0, &4u32.to_le_bytes());
        put(8, &54f32.to_le_bytes());
        put(20, &1u32.to_le_bytes());
        put(24, &4u32.to_le_bytes());
        put(28, &16f32.to_le_bytes());
        put(32, &54f32.to_le_bytes());
        put(36, &0x88u32.to_le_bytes());
        put(40, &2u32.to_le_bytes());
        put(48, &0.5f32.to_le_bytes());
        put(52, &1f32.to_le_bytes());
        put(56, &[0, 0, 2, 0, 0, 0, 0xC0, 4, 6, 0, 0, 0]);
        let c = curve(&Bytes(&b), 0, false, false).unwrap();
        assert_eq!([c.at(0.0), c.at(16.0), c.at(35.0), c.at(54.0)], [2.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn garbage_is_refused_without_a_crash() {
        assert!(Banner::read(b"CBMD", "fr").is_none());
        let mut b = vec![0xFF; 0x400];
        b[..4].copy_from_slice(b"CGFX");
        b[6..8].copy_from_slice(&0x14u16.to_le_bytes());
        let _ = scene(&b);
        b[..4].copy_from_slice(b"CWAV");
        let _ = sound(&b);
    }
}
