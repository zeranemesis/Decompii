//! Le Mii du joueur, au format de la 3DS (92 octets, voir 3dbrew). Il vit dans le dossier de ctrnative, qui le donne à
//! tous les jeux 3DS : Decompii et ctrnative partagent donc un seul et même Mii.
use crate::{engines::ENGINES, library::write_atomic};
use std::{fs, io, path::PathBuf};

const SIZE: usize = 0x5C;
/// Longueur d'un nom de Mii, en unités UTF-16.
pub const MAX_NAME: usize = 10;

/// Un réglage : où il est rangé, et sa plus grande valeur sur une vraie 3DS.
#[derive(Clone, Copy)]
pub struct Field {
    pub label: &'static str,
    at: usize,
    bit: u32,
    bits: u32,
    pub max: u32,
    pub step: u32,
    /// Le jeu compte vers le bas : « + » doit pourtant remonter le trait.
    pub up: bool,
}

const fn f(label: &'static str, at: usize, bit: u32, bits: u32, max: u32) -> Field {
    Field { label, at, bit, bits, max, step: 1, up: false }
}

const fn y(at: usize, bit: u32, max: u32) -> Field {
    Field { label: later!("Hauteur"), at, bit, bits: 5, max, step: 1, up: true }
}

pub const SEX: Field = f(later!("Silhouette"), 0x18, 0, 1, 1);
pub const FAVOURITE: Field = f(later!("Couleur préférée"), 0x18, 10, 4, 11);
pub const HEIGHT: Field = Field { step: 16, ..f(later!("Ta taille"), 0x2E, 0, 7, 127) };
pub const BUILD: Field = Field { step: 16, ..f(later!("Corpulence"), 0x2F, 0, 7, 127) };
pub const FACE: Field = f(later!("Forme du visage"), 0x30, 1, 4, 11);
pub const SKIN: Field = f(later!("Teint"), 0x30, 5, 3, 5);
pub const WRINKLES: Field = f(later!("Traits"), 0x31, 0, 4, 11);
pub const MAKEUP: Field = f(later!("Maquillage"), 0x31, 4, 4, 11);
pub const HAIR: Field = f(later!("Coiffure"), 0x32, 0, 8, 131);
pub const HAIR_COLOR: Field = f(later!("Couleur des cheveux"), 0x33, 0, 3, 7);
pub const HAIR_FLIP: Field = f(later!("Inverser la raie"), 0x33, 3, 1, 1);
pub const EYES: Field = f(later!("Yeux"), 0x34, 0, 6, 59);
pub const EYE_COLOR: Field = f(later!("Couleur des yeux"), 0x34, 6, 3, 5);
pub const EYE_SIZE: Field = f(later!("Taille"), 0x34, 9, 4, 7);
pub const EYE_STRETCH: Field = f(later!("Étirement"), 0x34, 13, 3, 6);
pub const EYE_TURN: Field = f(later!("Inclinaison"), 0x34, 16, 5, 7);
pub const EYE_GAP: Field = f(later!("Écart"), 0x34, 21, 4, 12);
pub const EYE_Y: Field = y(0x34, 25, 18);
pub const BROWS: Field = f(later!("Sourcils"), 0x38, 0, 5, 23);
pub const BROW_COLOR: Field = f(later!("Couleur des sourcils"), 0x38, 5, 3, 7);
pub const BROW_SIZE: Field = f(later!("Taille"), 0x38, 8, 4, 8);
pub const BROW_STRETCH: Field = f(later!("Étirement"), 0x38, 12, 3, 6);
pub const BROW_TURN: Field = f(later!("Inclinaison"), 0x38, 16, 4, 11);
pub const BROW_GAP: Field = f(later!("Écart"), 0x38, 21, 4, 12);
pub const BROW_Y: Field = y(0x38, 25, 18);
pub const NOSE: Field = f(later!("Nez"), 0x3C, 0, 5, 17);
pub const NOSE_SIZE: Field = f(later!("Taille"), 0x3C, 5, 4, 8);
pub const NOSE_Y: Field = y(0x3C, 9, 18);
pub const MOUTH: Field = f(later!("Bouche"), 0x3E, 0, 6, 35);
pub const MOUTH_COLOR: Field = f(later!("Couleur des lèvres"), 0x3E, 6, 3, 4);
pub const MOUTH_SIZE: Field = f(later!("Taille"), 0x3E, 9, 4, 8);
pub const MOUTH_STRETCH: Field = f(later!("Étirement"), 0x3E, 13, 3, 6);
pub const MOUTH_Y: Field = y(0x40, 0, 18);
pub const MOUSTACHE: Field = f(later!("Moustache"), 0x40, 5, 3, 5);
pub const BEARD: Field = f(later!("Barbe"), 0x42, 0, 3, 5);
pub const BEARD_COLOR: Field = f(later!("Couleur de la barbe"), 0x42, 3, 3, 7);
pub const MOUSTACHE_SIZE: Field = f(later!("Taille"), 0x42, 6, 4, 8);
pub const MOUSTACHE_Y: Field = y(0x42, 10, 16);
pub const GLASSES: Field = f(later!("Lunettes"), 0x44, 0, 4, 8);
pub const GLASSES_COLOR: Field = f(later!("Couleur des lunettes"), 0x44, 4, 3, 5);
pub const GLASSES_SIZE: Field = f(later!("Taille"), 0x44, 7, 4, 7);
pub const GLASSES_Y: Field = y(0x44, 11, 20);
pub const MOLE: Field = f(later!("Grain de beauté"), 0x46, 0, 1, 1);
pub const MOLE_SIZE: Field = f(later!("Sa taille"), 0x46, 1, 4, 8);
pub const MOLE_X: Field = f(later!("Son côté"), 0x46, 5, 5, 16);
pub const MOLE_Y: Field = Field { label: later!("Sa hauteur"), ..y(0x46, 10, 30) };

/// L'ordre de Mii Studio, et non celui de la console.
const LOOK: [Field; 46] = [
    BEARD_COLOR, BEARD, BUILD, EYE_STRETCH, EYE_COLOR, EYE_TURN, EYE_SIZE, EYES, EYE_GAP, EYE_Y, BROW_STRETCH, BROW_COLOR, BROW_TURN, BROW_SIZE, BROWS,
    BROW_GAP, BROW_Y, SKIN, MAKEUP, FACE, WRINKLES, FAVOURITE, SEX, GLASSES_COLOR, GLASSES_SIZE, GLASSES, GLASSES_Y, HAIR_COLOR, HAIR_FLIP, HAIR, HEIGHT,
    MOLE_SIZE, MOLE, MOLE_X, MOLE_Y, MOUTH_STRETCH, MOUTH_COLOR, MOUTH_SIZE, MOUTH, MOUTH_Y, MOUSTACHE_SIZE, MOUSTACHE, MOUSTACHE_Y, NOSE_SIZE, NOSE,
    NOSE_Y,
];

#[derive(Clone, PartialEq, Debug)]
pub struct Mii([u8; SIZE]);

impl Mii {
    /// Le Mii générique de ctrnative, point de départ de l'éditeur.
    pub fn generic() -> Mii {
        let mut m = [0; SIZE];
        (m[0], m[2], m[3]) = (3, 0x10, 0x30);
        m[0x04..0x1A].copy_from_slice(b"\xD2\x85\xB6\xB3\x00\xC8\x85\x0A\x98\x39\x1E\xE4\x40\xF4\x07\xB7\x37\x10\x00\x00\xA6\x00");
        m[0x2E..0x48].copy_from_slice(b"\x40\x40\x00\x00\x21\x01\x02\x68\x44\x18\x26\x34\x46\x14\x81\x12\x17\x68\x0D\x00\x00\x29\x00\x52\x48\x50");
        Mii(m)
    }

    /// Un Mii sorti d'une vraie console : seul (92 octets, ou 96 avec sa somme), ou le premier de sa base `CFL_DB.dat`.
    pub fn import(data: &[u8]) -> Result<Mii, String> {
        let found = if data.starts_with(b"CFOG") {
            let places = data.get(8..).unwrap_or_default().chunks_exact(SIZE).take(100);
            places.into_iter().find(|m| m[0] == 3 && m[0x1A..0x2E].iter().any(|b| *b != 0)).ok_or(tr!("Cette base de la console ne contient aucun Mii"))?
        } else if data.len() == SIZE || data.len() == 0x60 {
            &data[..SIZE]
        } else {
            return Err(tr!("Ce fichier n'est pas un Mii : il en faut un de 92 ou 96 octets, ou le CFL_DB.dat de ta 3DS").into());
        };
        if found[0] != 3 {
            return Err(tr!("Ce Mii ne vient pas d'une 3DS").into());
        }
        Ok(Mii(found.try_into().map_err(|_| tr!("Mii incomplet"))?))
    }

    fn word(&self, at: usize) -> u32 {
        u32::from_le_bytes(std::array::from_fn(|i| self.0.get(at + i).copied().unwrap_or(0)))
    }

    pub fn get(&self, f: Field) -> u32 {
        self.word(f.at) >> f.bit & ((1 << f.bits) - 1)
    }

    pub fn set(&mut self, f: Field, value: u32) {
        let mask = ((1u32 << f.bits) - 1) << f.bit;
        let low = if (f.at, f.bit) == (BROW_Y.at, BROW_Y.bit) { 3 } else { 0 };
        let word = self.word(f.at) & !mask | value.clamp(low, f.max) << f.bit;
        self.0[f.at..].iter_mut().zip(word.to_le_bytes()).for_each(|(b, v)| *b = v);
    }

    pub fn nudge(&mut self, f: Field, more: bool) {
        let now = self.get(f);
        self.set(f, if more != f.up { now + f.step } else { now.saturating_sub(f.step) });
    }

    pub fn name(&self) -> String {
        let units: Vec<u16> = self.0[0x1A..0x2E].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|u| *u != 0).collect();
        String::from_utf16_lossy(&units)
    }

    /// Le nom du Mii, et de qui l'a fait.
    pub fn set_name(&mut self, name: &str) {
        let mut text = [0; 2 * MAX_NAME];
        let mut at = 0;
        for c in name.trim().chars() {
            let mut units = [0; 2];
            let units = c.encode_utf16(&mut units);
            if at + 2 * units.len() > text.len() {
                break; // jamais une moitié d'emoji
            }
            for u in units {
                text[at..at + 2].copy_from_slice(&u.to_le_bytes());
                at += 2;
            }
        }
        self.0[0x1A..0x2E].copy_from_slice(&text);
        self.0[0x48..0x5C].copy_from_slice(&text);
    }

    /// Tire les formes et les couleurs au sort ; proportions, nom et couleur préférée restent.
    pub fn shuffle(&mut self, mut dice: impl FnMut(u32) -> u32) {
        for f in [SEX, FACE, SKIN, HAIR, HAIR_COLOR, EYES, EYE_COLOR, BROWS, NOSE, MOUTH, MOUTH_COLOR] {
            self.set(f, dice(f.max + 1));
        }
        self.set(BROW_COLOR, self.get(HAIR_COLOR));
        self.set(BEARD_COLOR, self.get(HAIR_COLOR));
        // Barbe et lunettes une fois sur quatre : sinon presque tous en auraient.
        for f in [BEARD, MOUSTACHE, GLASSES] {
            let value = if dice(4) == 0 { dice(f.max + 1) } else { 0 };
            self.set(f, value);
        }
    }

    /// L'apparence seule, telle que Mii Studio la lit : ni nom, ni numéro de console. C'est aussi ce que voient les amis.
    pub fn look(&self) -> String {
        let black = |c: u32| if c == 0 { 8 } else { c };
        let mut last = 0u8;
        let mut out = String::from("00");
        for f in LOOK {
            let v = self.get(f);
            let v = match (f.at, f.bit) {
                (0x42, 3) | (0x38, 5) | (0x33, 0) => black(v),
                (0x34, 6) => v + 8,
                (0x44, 4) => if v == 0 { 8 } else { v + 13 },
                (0x3E, 6) => v + 19,
                _ => v,
            };
            last = (v as u8 ^ last).wrapping_add(7);
            out += &format!("{last:02x}");
        }
        out
    }
}

/// Une apparence reçue d'un ami finit dans une adresse : rien d'autre qu'un `look()` n'est accepté.
pub fn is_look(text: &str) -> bool {
    text.len() == 94 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Le dessin vient de Mii Studio, de Nintendo.
pub fn picture_url(look: &str, pose: &str, width: u32) -> String {
    format!("https://studio.mii.nintendo.com/miis/image.png?data={look}&type={pose}&width={width}&instanceCount=1")
}

fn path() -> PathBuf {
    ENGINES[0].home().join("user").join("mii.bin")
}

pub fn load() -> Option<Mii> {
    Mii::import(&fs::read(path()).ok()?).ok()
}

pub fn save(mii: &Mii) -> io::Result<()> {
    let path = path();
    fs::create_dir_all(path.parent().unwrap_or(&path))?;
    write_atomic(&path, &mii.0)?;
    // Ce témoin dit à ctrnative que le joueur n'a pas voulu de Mii.
    match fs::remove_file(path.with_extension("skipped")) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_do_not_overlap() {
        let mut m = Mii::generic();
        m.set_name("Léa");
        for f in LOOK {
            let before = m.clone();
            m.set(f, u32::MAX);
            assert_eq!(m.get(f), f.max, "{}", f.label);
            for other in LOOK.iter().filter(|o| (o.at, o.bit) != (f.at, f.bit)) {
                assert_eq!(m.get(*other), before.get(*other), "{} change {}", f.label, other.label);
            }
            assert_eq!(m.name(), "Léa");
            m = before;
        }
    }

    #[test]
    fn look_is_what_mii_studio_reads() {
        // Dessiné par Mii Studio tel quel.
        let look = Mii::generic().look();
        assert_eq!(look, "000f165d6574777a7f848f9399a6a9b6bbb8bfc6cdd4dbe2f1fc0310181f450c0f161b161c1619151f22292a353b39");
        assert!(is_look(&look) && !is_look("../../x") && !is_look(&look[1..]) && !is_look(&"é".repeat(47)));
        let mut named = Mii::generic();
        named.set_name("Secret");
        assert_eq!(named.look(), look);
    }

    #[test]
    fn imports_and_refusals() {
        let mut m = Mii::generic();
        m.set_name("Tom🙂🙂🙂🙂");
        assert_eq!(m.name(), "Tom🙂🙂🙂");
        assert_eq!(Mii::import(&m.0).as_ref(), Ok(&m));
        assert_eq!(Mii::import(&[&m.0[..], &[0; 4]].concat()).as_ref(), Ok(&m));
        assert_eq!(Mii::import(&[b"CFOG\0\0\0\0", &[0; SIZE][..], &m.0].concat()).as_ref(), Ok(&m));
        for bad in [&b""[..], b"CFOG", &[4; SIZE], &[3; 50]] {
            assert!(Mii::import(bad).is_err());
        }
    }
}
