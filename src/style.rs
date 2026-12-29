//! L'apparence choisie par le joueur, et l'écran où il la règle : chaque choix s'applique aussitôt.
use crate::{
    App, Event, Pick, Tab, perso,
    library::write_atomic,
    ui::{self, Kind, Pal},
};
use eframe::egui::{Align2, Color32, ColorImage, Id, Key, Rect, TextureOptions, Ui, pos2, vec2};
use image::{DynamicImage, ImageDecoder, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Nom, couleur des boutons, couleur d'appoint. Le curseur va de l'une à l'autre.
pub const DUOS: [(&str, Color32, Color32); 14] = [
    (later!("Corail"), ui::CORAL, ui::TEAL),
    (later!("Océan"), Color32::from_rgb(96, 172, 246), Color32::from_rgb(84, 222, 220)),
    (later!("Forêt"), Color32::from_rgb(112, 200, 120), Color32::from_rgb(214, 214, 92)),
    (later!("Soleil"), Color32::from_rgb(248, 176, 72), Color32::from_rgb(250, 142, 120)),
    (later!("Violette"), Color32::from_rgb(176, 146, 250), Color32::from_rgb(244, 144, 208)),
    (later!("Cerise"), Color32::from_rgb(248, 116, 112), Color32::from_rgb(250, 186, 96)),
    (later!("Menthe"), Color32::from_rgb(92, 214, 182), Color32::from_rgb(130, 182, 250)),
    (later!("Ardoise"), Color32::from_rgb(176, 184, 204), Color32::from_rgb(150, 188, 228)),
    // À partir d'ici, gagnées dans le pass (voir `pass.rs`).
    (later!("Glacier"), Color32::from_rgb(150, 210, 240), Color32::from_rgb(180, 196, 250)),
    (later!("Rubis"), Color32::from_rgb(250, 104, 138), Color32::from_rgb(255, 176, 128)),
    (later!("Néon"), Color32::from_rgb(80, 222, 134), Color32::from_rgb(248, 130, 232)),
    (later!("Minuit"), Color32::from_rgb(142, 158, 252), Color32::from_rgb(98, 226, 230)),
    (later!("Galaxie"), Color32::from_rgb(208, 142, 252), Color32::from_rgb(116, 200, 255)),
    (later!("Or"), Color32::from_rgb(240, 192, 70), Color32::from_rgb(250, 160, 84)),
];

const SIZES: [u8; 5] = [85, 92, 100, 108, 116];
/// Thèmes à soi, au plus.
const MOST: usize = 12;

/// Les couleurs offertes à tous ; les suivantes se gagnent.
pub const FREE: usize = 8;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub enum Back {
    /// La jaquette du jeu choisi, floutée.
    #[default]
    Cover,
    Colors,
    Picture,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Style {
    /// Clair ou sombre selon Windows.
    pub follow: bool,
    pub colors: usize,
    pub back: Back,
    pub waves: bool,
    /// Le fond animé gagné dans le pass, à la place des vagues ; 0 : les vagues.
    pub effect: u8,
    /// Boîtiers GameCube par rangée, dans une fenêtre ordinaire.
    pub covers: usize,
    pub consoles: bool,
    pub big_picture: bool,
    pub recent: bool,
    pub favourites: bool,
    /// Tuiles, rubriques et jeux dans l'ordre choisi par le joueur ; voir `arrange.rs`.
    pub order: Vec<String>,
    /// Le boîtier s'ouvre au lancement d'un jeu.
    pub case: bool,
    pub sounds: bool,
    /// Le son d'allumage de la console au lancement d'un jeu.
    pub boot: bool,
    /// Les musiques choisies tournent dans les menus.
    pub music: bool,
    /// Un thème d'univers apporte la sienne.
    pub air: bool,
    /// Les widgets montrés sur l'accueil (voir `widgets::WIDGETS`) ; aucun tant que le joueur n'en choisit pas.
    pub widgets: Vec<String>,
    /// Les rubriques créées par le joueur, avec leurs jeux.
    pub sections: Vec<Section>,
    /// Taille d'un widget ou d'un jeu sur l'accueil (« widget:horloge », « jeu:… ») : 0 petit, 1 moyen, 2 grand.
    pub sizes: std::collections::BTreeMap<String, u8>,
    /// L'allure de chaque rubrique de l'accueil, par sa clé.
    pub looks: std::collections::BTreeMap<String, Look>,
    /// Les tuiles de l'accueil retirées par le joueur, par leur clé de rangement.
    pub hidden: Vec<String>,
    /// L'accueil en rubriques, au lieu de la grille d'icônes (voir `grille.rs`).
    pub classic: bool,
    /// En fenêtre : tous les jeux sur une rangée qui défile, comme Big Picture. Et Big Picture en grille d'icônes.
    pub rail: bool,
    pub big_grid: bool,
    /// Les autres dispositions : 1 chaînes, 2 pages d'icônes, 3 croix ; 0 : celle des deux réglages d'avant.
    pub plan: u8,
    /// Le fond dessiné, à la place des deux couleurs (voir `decors::SCENES`) ; 0 : aucun.
    pub scene: u8,
    /// Le fond est la jaquette d'un jeu au hasard, au lieu du jeu choisi.
    pub lucky: bool,
    /// Le curseur de la souris (voir `decors::POINTERS`), et l'image du joueur pour lui.
    pub pointer: u8,
    pub pointer_image: u32,
    /// Le point de cette image qui désigne, en parts de sa taille.
    pub pointer_tip: [f32; 2],
    /// Le pack de thème porté (voir `packs.rs`), 0 sans, et ce qu'il a remplacé.
    pub pack: u32,
    pub before: Option<crate::packs::Before>,
    /// Un thème change aussi la disposition de l'accueil.
    pub whole: bool,
    /// Les cases de la grille, colonne après colonne ; une chaîne vide est une case libre.
    pub grid: Vec<String>,
    /// Rangées d'icônes, de 1 (grandes) à 6 (petites).
    pub rows: u8,
    /// Dans la grille : l'icône de la ROM plutôt que la jaquette, le bandeau du haut, et les raccourcis
    /// (consoles, Big Picture, ajouter un dossier) parmi les jeux.
    pub grid_icons: bool,
    pub grid_banner: bool,
    pub grid_tiles: bool,
    /// Le jeu de sons de l'interface (voir `sounds::CHIMES`).
    pub chime: u8,
    /// Les thèmes enregistrés par le joueur.
    pub themes: Vec<Theme>,
    /// Deux couleurs à soi, à la place d'une paire de `DUOS` ; la teinte des fonds et des plaques.
    pub own: Option<[[u8; 3]; 2]>,
    pub tone: Option<[u8; 3]>,
    /// L'image de fond : 0 nette, 1 douce, 2 floue. Son voile : 0 léger, 1 normal, 2 fort.
    pub soft: u8,
    pub veil: u8,
    /// La taille de l'interface, sur 100.
    pub size: u8,
    /// Les cases : 0 arrondies, 1 carrées, 2 très rondes ; leur cadre : 0 clair, 1 sombre, 2 aucun ; leur nom dessous.
    pub shape: u8,
    pub frame: u8,
    pub named: bool,
    /// Habillage d'interface explicite (0 : automatique selon `scene`, utile pour les packs `.ibxpack`).
    pub skin: u8,
    /// Voir `Ux::cursor`.
    pub cursor: u8,
    /// Le fond animé ne bouge plus.
    pub still: bool,
    /// Les panneaux laissent voir le fond.
    pub clear: bool,
    /// 0 la nôtre, 1 celle du système, 2 une à soi.
    pub font: u8,
    /// La force des sons de l'interface et des airs, sur 100 (voir `sounds::LOUD`).
    pub loud: [u8; 2],
    /// Dans la grille : l'allure et la taille de chaque case par sa clé, et les cases à soi (voir `perso.rs`).
    pub arts: std::collections::BTreeMap<String, perso::Art>,
    pub spans: std::collections::BTreeMap<String, [u8; 2]>,
    pub pieces: Vec<perso::Piece>,
}

/// Un thème : couleurs, fond, vagues, clair ou sombre, sons ; ceux du joueur gardent aussi leur image et leurs musiques.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Theme {
    pub name: String,
    pub colors: usize,
    pub back: Back,
    pub waves: bool,
    pub effect: u8,
    pub dark: bool,
    pub chime: u8,
    /// Les musiques des menus, comme `Config::menu_songs` ; vide : celles du moment restent.
    pub songs: Vec<(String, usize)>,
    pub own: Option<[[u8; 3]; 2]>,
    pub tone: Option<[u8; 3]>,
    /// Absente d'un thème enregistré avant la 0.6.5 : il ne change que les couleurs.
    pub form: Option<Form>,
    /// Le pack qui apporte ses fichiers, et le point de son curseur.
    pub pack: u32,
    pub tip: [f32; 2],
}

impl Theme {
    pub fn pal(&self) -> Pal {
        let (scene, skin) = self.form.as_ref().map_or((0, 0), |f| (f.scene, f.skin));
        Style { colors: self.colors, back: self.back, scene, skin, own: self.own, tone: self.tone, ..Default::default() }.pal(self.dark)
    }

    /// Ce qui peut partir chez un ami, ou en venir : sans image ni musiques, et dans les bornes.
    pub fn shared(mut self) -> Theme {
        self.colors = self.colors.min(DUOS.len() - 1);
        self.chime = if self.chime == 4 || self.chime as usize >= crate::sounds::CHIMES.len() { 0 } else { self.chime }; // ses propres sons ne voyagent pas
        if self.back == Back::Picture {
            self.back = Back::Colors;
        }
        if let Some(form) = &mut self.form {
            form.scene = given(form.scene);
            form.pointer = if form.pointer == 4 || form.pointer as usize >= crate::decors::POINTERS.len() { 0 } else { form.pointer }; // ni sa propre image de curseur
        }
        (self.pack, self.tip) = (0, [0.0; 2]); // les fichiers d'un pack non plus
        self.songs.clear();
        self
    }
}

/// La disposition de l'accueil (voir `App::plan`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plan {
    Grid,
    Sections,
    Rail,
    /// Des chaînes larges, par pages ; des pages d'icônes carrées ; les catégories en croix (voir `croix.rs`).
    Channels,
    Pages,
    Cross,
}

/// Ce que chaque disposition donne à `plan`, `classic` et `rail`, dans l'ordre où elles se montrent.
pub const HOMES: [(u8, bool, bool); 6] = [(0, false, false), (1, false, false), (2, false, false), (3, false, false), (0, true, false), (0, false, true)];

/// Ce qu'un thème change en plus des couleurs : la disposition, les cases, le fond dessiné, les curseurs.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Form {
    pub plan: u8,
    pub classic: bool,
    pub rail: bool,
    pub banner: bool,
    pub icons: bool,
    pub shape: u8,
    pub frame: u8,
    pub named: bool,
    pub cursor: u8,
    pub clear: bool,
    pub still: bool,
    pub scene: u8,
    pub veil: u8,
    pub lucky: bool,
    pub pointer: u8,
    pub skin: u8,
}

impl Form {
    fn of(s: &Style) -> Form {
        Form { plan: s.plan, classic: s.classic, rail: s.rail, banner: s.grid_banner, icons: s.grid_icons, shape: s.shape, frame: s.frame, named: s.named, cursor: s.cursor, clear: s.clear, still: s.still, scene: s.scene, veil: s.veil, lucky: s.lucky, pointer: s.pointer, skin: s.skin }
    }

    /// `whole` : la disposition aussi, pas seulement l'allure.
    fn put(self, s: &mut Style, whole: bool) {
        if whole {
            (s.plan, s.classic, s.rail, s.grid_banner) = (self.plan, self.classic, self.rail, self.banner);
        }
        (s.grid_icons, s.shape, s.frame, s.named, s.cursor) = (self.icons, self.shape, self.frame, self.named, self.cursor);
        (s.clear, s.still, s.scene, s.veil, s.lucky, s.skin) = (self.clear, self.still, crate::decors::known(self.scene), self.veil, self.lucky, self.skin);
        s.pointer = if self.pointer == 4 && s.pointer_image == 0 { 0 } else { self.pointer };
    }
}

/// Un thème fourni : le vert, le rouge et le bleu de ses boutons et de son appoint, la teinte de ses fonds, et sa forme.
struct Supplied {
    name: &'static str,
    own: Option<[[u8; 3]; 2]>,
    colors: usize,
    tone: Option<[u8; 3]>,
    /// Le fond : une jaquette floutée, sinon le décor de `scene`.
    cover: bool,
    waves: bool,
    dark: bool,
    chime: u8,
    /// Disposition : 0 grille, 1 chaînes, 2 pages, 3 croix, 4 rubriques, 5 défilement.
    plan: u8,
    scene: u8,
    shape: u8,
    frame: u8,
    named: bool,
    cursor: u8,
    clear: bool,
}

const PLAIN: Supplied = Supplied { name: "", own: None, colors: 0, tone: None, cover: false, waves: false, dark: true, chime: 0, plan: 0, scene: 0, shape: 0, frame: 0, named: false, cursor: 0, clear: false };

const THEMES: [Supplied; 18] = [
    Supplied { name: later!("Nuit"), colors: 4, cover: true, waves: true, ..PLAIN },
    Supplied { name: later!("Salon"), own: Some([[92, 180, 226], [150, 206, 236]]), tone: Some([214, 224, 232]), dark: false, chime: 1, plan: 1, shape: 0, ..PLAIN },
    Supplied { name: later!("Tablette"), own: Some([[84, 188, 226], [255, 170, 90]]), tone: Some([196, 220, 236]), dark: false, chime: 1, plan: 2, scene: 8, shape: 2, named: true, ..PLAIN },
    Supplied { name: later!("Croisée"), own: Some([[150, 178, 226], [196, 206, 232]]), chime: 2, plan: 3, scene: 16, clear: true, cursor: 3, ..PLAIN },
    Supplied { name: later!("Vitrine"), colors: 7, cover: true, plan: 5, ..PLAIN },
    Supplied { name: later!("Plage"), colors: 1, waves: true, dark: false, chime: 1, scene: 1, shape: 2, ..PLAIN },
    Supplied { name: later!("Sous-bois"), colors: 2, tone: Some([70, 104, 70]), chime: 2, plan: 4, scene: 4, ..PLAIN },
    Supplied { name: later!("Arcade"), own: Some([[250, 96, 190], [80, 220, 240]]), tone: Some([70, 30, 110]), chime: 3, scene: 15, shape: 1, frame: 1, cursor: 2, ..PLAIN },
    Supplied { name: later!("Matin"), colors: 3, cover: true, waves: true, dark: false, ..PLAIN },
    Supplied { name: later!("Cosmos"), own: Some([[196, 140, 250], [110, 190, 250]]), tone: Some([54, 36, 96]), chime: 2, plan: 1, scene: 6, clear: true, ..PLAIN },
    Supplied { name: later!("Bonbon"), own: Some([[246, 138, 178], [150, 214, 236]]), tone: Some([248, 206, 224]), dark: false, chime: 1, plan: 2, scene: 13, shape: 3, named: true, ..PLAIN },
    Supplied { name: later!("Damier"), own: Some([[238, 92, 92], [246, 200, 84]]), chime: 3, scene: 10, shape: 1, frame: 1, ..PLAIN },
    Supplied { name: later!("Abysses"), own: Some([[84, 196, 232], [110, 232, 206]]), tone: Some([20, 62, 106]), plan: 3, scene: 3, clear: true, ..PLAIN },
    Supplied { name: later!("Couchant"), own: Some([[250, 156, 104], [248, 130, 170]]), tone: Some([110, 54, 96]), plan: 2, scene: 2, shape: 2, clear: true, ..PLAIN },
    Supplied { name: later!("Boréale"), own: Some([[96, 224, 170], [150, 160, 250]]), tone: Some([18, 60, 74]), chime: 2, scene: 7, frame: 2, clear: true, ..PLAIN },
    Supplied { name: later!("Papier"), own: Some([[196, 120, 80], [140, 152, 110]]), tone: Some([236, 222, 196]), dark: false, chime: 1, plan: 4, scene: 9, shape: 1, ..PLAIN },
    Supplied { name: later!("Belle étoile"), own: Some([[244, 206, 112], [150, 170, 244]]), tone: Some([34, 42, 92]), plan: 1, scene: 5, shape: 2, ..PLAIN },
    Supplied { name: later!("Sobre"), colors: 7, tone: Some([60, 60, 60]), scene: 0, frame: 2, cursor: 3, ..PLAIN },
];

impl Supplied {
    fn theme(&self) -> Theme {
        let form = Form { plan: if self.plan > 3 { 0 } else { self.plan }, classic: self.plan == 4, rail: self.plan == 5, banner: true, icons: true, shape: self.shape, frame: self.frame, named: self.named, cursor: self.cursor, clear: self.clear, scene: self.scene, veil: 1, ..Default::default() };
        let back = if self.cover { Back::Cover } else { Back::Colors };
        Theme { name: self.name.into(), colors: self.colors, back, waves: self.waves, dark: self.dark, chime: self.chime, own: self.own, tone: self.tone, form: Some(form), ..Default::default() }
    }
}

/// Les thèmes de la boutique, dans l'ordre des décors de `consoles.rs`.
const CONSOLES: [Supplied; crate::consoles::COUNT as usize] = [
    Supplied { name: "Wii", own: Some([[92, 190, 236], [150, 206, 236]]), tone: Some([224, 229, 233]), dark: false, chime: 1, plan: 1, clear: true, ..PLAIN },
    Supplied { name: "Wii U", own: Some([[84, 200, 222], [255, 170, 90]]), tone: Some([206, 222, 220]), dark: false, chime: 1, plan: 2, shape: 2, clear: true, ..PLAIN },
    Supplied { name: "Nintendo 3DS", own: Some([[246, 124, 124], [120, 194, 236]]), tone: Some([222, 224, 230]), dark: false, shape: 2, clear: true, chime: 6, ..PLAIN },
    Supplied { name: "Nintendo Switch", own: Some([[90, 214, 230], [246, 120, 116]]), tone: Some([60, 60, 60]), plan: 5, shape: 1, cursor: 2, clear: true, ..PLAIN },
    Supplied { name: "GameCube", own: Some([[180, 166, 255], [240, 190, 90]]), tone: Some([58, 46, 130]), shape: 1, frame: 1, clear: true, chime: 5, cursor: 4, ..PLAIN },
    Supplied { name: "Nintendo 64", own: Some([[246, 192, 70], [110, 184, 250]]), tone: Some([24, 50, 120]), plan: 4, shape: 2, clear: true, chime: 2, cursor: 5, ..PLAIN },
    Supplied { name: "Super Nintendo", own: Some([[180, 164, 240], [240, 160, 190]]), tone: Some([206, 200, 226]), dark: false, chime: 3, plan: 2, shape: 1, clear: true, ..PLAIN },
    Supplied { name: "Game Boy", own: Some([[156, 194, 76], [206, 222, 120]]), tone: Some([176, 200, 90]), dark: false, chime: 3, shape: 1, frame: 1, cursor: 2, clear: true, ..PLAIN },
    Supplied { name: "PlayStation 2", own: Some([[126, 182, 255], [184, 166, 255]]), tone: Some([16, 28, 84]), shape: 1, frame: 2, clear: true, chime: 7, cursor: 6, ..PLAIN },
    Supplied { name: "PlayStation 3", own: Some([[143, 192, 240], [210, 220, 236]]), tone: Some([30, 44, 72]), plan: 3, cursor: 3, clear: true, chime: 5, ..PLAIN },
    Supplied { name: "Xbox 360", own: Some([[164, 214, 70], [240, 184, 80]]), tone: Some([208, 216, 202]), dark: false, plan: 5, clear: true, chime: 7, cursor: 6, ..PLAIN },
    Supplied { name: "Dreamcast", own: Some([[250, 164, 90], [110, 180, 238]]), tone: Some([208, 223, 238]), dark: false, plan: 4, clear: true, chime: 6, cursor: 5, ..PLAIN },
];

/// Les thèmes de jeux vidéo cultes, dans l'ordre de `univers.rs`, chacun avec son habillage d'interface, son décor et sa musique.
const UNIVERS: [Supplied; crate::univers::COUNT as usize] = [
    Supplied { name: later!("Tableau 64"), own: Some([[252, 118, 98], [255, 212, 74]]), tone: Some([144, 198, 255]), dark: false, plan: 1, chime: 1, shape: 2, cursor: 0, clear: true, ..PLAIN },
    Supplied { name: later!("Pixel 8-bit"), own: Some([[246, 206, 86], [108, 214, 118]]), tone: Some([22, 28, 56]), plan: 2, chime: 3, shape: 1, frame: 1, cursor: 4, clear: true, ..PLAIN },
    Supplied { name: later!("Arcade 16-bit"), own: Some([[104, 174, 255], [255, 212, 68]]), tone: Some([148, 206, 252]), dark: false, plan: 2, chime: 3, shape: 2, cursor: 2, clear: true, ..PLAIN },
    Supplied { name: later!("Codec tactique"), own: Some([[86, 232, 174], [248, 196, 84]]), tone: Some([12, 38, 34]), plan: 3, chime: 7, shape: 1, frame: 2, cursor: 4, clear: true, ..PLAIN },
    Supplied { name: later!("Fenêtre RPG"), own: Some([[196, 152, 255], [252, 204, 116]]), tone: Some([36, 24, 78]), plan: 2, chime: 6, shape: 2, frame: 1, cursor: 6, clear: true, ..PLAIN },
    Supplied { name: later!("Temple sacré"), own: Some([[242, 204, 96], [130, 224, 196]]), tone: Some([24, 66, 54]), plan: 1, chime: 6, shape: 0, frame: 1, cursor: 6, clear: true, ..PLAIN },
    Supplied { name: later!("Fenêtre bleue"), own: Some([[96, 232, 184], [142, 196, 255]]), tone: Some([16, 38, 112]), plan: 3, chime: 5, shape: 1, frame: 2, cursor: 3, clear: true, ..PLAIN },
    Supplied { name: later!("Horloge 16-bit"), own: Some([[124, 214, 246], [248, 198, 102]]), tone: Some([18, 46, 76]), plan: 2, chime: 6, shape: 0, frame: 1, cursor: 5, clear: true, ..PLAIN },
    Supplied { name: later!("Visière"), own: Some([[255, 150, 84], [110, 236, 190]]), tone: Some([16, 38, 48]), plan: 3, chime: 7, shape: 1, frame: 2, cursor: 4, clear: true, ..PLAIN },
    Supplied { name: later!("Gothique"), own: Some([[244, 112, 108], [250, 198, 122]]), tone: Some([66, 18, 40]), plan: 1, chime: 2, shape: 1, frame: 1, cursor: 6, clear: true, ..PLAIN },
    Supplied { name: later!("Carnet rouge"), own: Some([[246, 120, 120], [120, 176, 246]]), tone: Some([222, 236, 240]), dark: false, plan: 2, chime: 1, shape: 2, clear: true, ..PLAIN },
    Supplied { name: later!("Pastel"), own: Some([[255, 150, 190], [255, 206, 100]]), tone: Some([255, 220, 232]), dark: false, plan: 2, chime: 1, shape: 2, clear: true, ..PLAIN },
    Supplied { name: later!("Bois sculpté"), own: Some([[250, 206, 80], [240, 140, 80]]), tone: Some([34, 74, 36]), plan: 1, chime: 2, shape: 1, frame: 1, clear: true, ..PLAIN },
    Supplied { name: later!("Brume"), own: Some([[214, 156, 116], [176, 184, 182]]), tone: Some([44, 42, 40]), plan: 3, chime: 5, shape: 1, frame: 2, cursor: 3, clear: true, ..PLAIN },
    Supplied { name: later!("Borne néon"), own: Some([[255, 222, 60], [255, 150, 210]]), tone: Some([14, 16, 60]), plan: 2, chime: 3, shape: 1, cursor: 2, clear: true, ..PLAIN },
    Supplied { name: later!("Pierre taillée"), own: Some([[122, 196, 84], [206, 154, 104]]), tone: Some([176, 206, 246]), dark: false, plan: 1, chime: 2, shape: 1, cursor: 2, clear: true, ..PLAIN },
];

/// Enfin les mondes inventés pour Decompii, dans l'ordre de `mondes.rs`.
const MONDES: [Supplied; crate::mondes::COUNT as usize] = [
    Supplied { name: later!("Phare de brume"), own: Some([[255, 206, 120], [124, 204, 214]]), tone: Some([20, 54, 72]), chime: 5, plan: 5, shape: 1, cursor: 4, clear: true, ..PLAIN },
    Supplied { name: later!("Train de nuit"), own: Some([[250, 164, 128], [184, 150, 250]]), tone: Some([54, 30, 82]), chime: 7, plan: 2, shape: 2, frame: 2, cursor: 6, clear: true, ..PLAIN },
    Supplied { name: later!("Serre suspendue"), own: Some([[122, 198, 122], [246, 150, 162]]), tone: Some([222, 238, 224]), dark: false, chime: 6, plan: 1, shape: 2, cursor: 5, clear: true, ..PLAIN },
    Supplied { name: later!("Atelier de cuivre"), own: Some([[236, 164, 96], [226, 204, 130]]), tone: Some([64, 40, 34]), chime: 2, plan: 4, shape: 1, frame: 1, cursor: 4, clear: true, ..PLAIN },
];

fn game_theme(i: usize, s: &Supplied) -> Theme {
    let mut t = s.theme();
    t.form.iter_mut().for_each(|f| {
        f.scene = crate::univers::FIRST + i as u8;
        f.pointer = 5;
    });
    t
}

/// Les thèmes de jeux vidéo cultes, accessibles directement dans Personnaliser → Thèmes.
pub fn game_themes() -> Vec<Theme> {
    UNIVERS.iter().enumerate().map(|(i, s)| game_theme(i, s)).collect()
}

/// Les thèmes de la boutique : les consoles, les univers, puis les mondes.
pub fn shop_themes() -> Vec<Theme> {
    let with_scene = |base: u8| move |(i, s): (usize, &Supplied)| {
        let mut t = s.theme();
        t.form.iter_mut().for_each(|f| f.scene = base + i as u8);
        t
    };
    CONSOLES.iter().enumerate().map(with_scene(crate::consoles::FIRST))
        .chain(UNIVERS.iter().enumerate().map(|(i, s)| game_theme(i, s)))
        .chain(MONDES.iter().enumerate().map(with_scene(crate::mondes::FIRST)))
        .collect()
}

/// Le nom d'un thème de la boutique, dans la langue du joueur.
pub fn called(name: &str) -> &str {
    if let Some(own) = UNIVERS.iter().position(|s| s.name == name).and_then(crate::univers::title) {
        return own;
    }
    UNIVERS.iter().chain(&MONDES).find(|s| s.name == name).map_or(name, |s| crate::langue::t(s.name))
}

/// Ce qu'un thème de la boutique apporte, en quelques mots.
pub fn contents(t: &Theme) -> Vec<String> {
    let form = t.form.clone().unwrap_or_default();
    let mut all = vec![tr!("Décor animé").to_string()];
    let skin = crate::habillage::Skin::of(form.scene);
    if skin != crate::habillage::Skin::Standard {
        all.push(format!("{} : {}", tr!("Habillage"), crate::langue::t(skin.label())));
    }
    if form.scene >= crate::univers::FIRST {
        all.push(tr!("Musique").to_string());
    }
    all.push(format!("{} : {}", tr!("Sons"), crate::langue::t(crate::sounds::CHIMES[t.chime as usize % crate::sounds::CHIMES.len()])));
    all.push(format!("{} : {}", tr!("Curseur"), cursors()[form.cursor as usize % cursors().len()]));
    all
}

fn cursors() -> [&'static str; 7] {
    [tr!("Deux couleurs"), tr!("Une couleur"), tr!("Épais"), tr!("Fin"), tr!("Coins"), tr!("Pointillés"), tr!("Double")]
}

/// Un décor acheté ne part pas chez un ami, ni dans un accueil partagé.
pub fn given(scene: u8) -> u8 {
    if scene >= crate::consoles::FIRST { 0 } else { scene }
}

/// Le thème fourni dont part un pack, selon l'accueil qu'il demande.
pub fn for_pack(kind: &str) -> Theme {
    let i = match kind {
        "wii" => 1,
        "wiiu" => 2,
        "ps3" => 3,
        _ => 0,
    };
    THEMES[i].theme()
}

/// Où l'image de fond d'un thème du joueur est gardée.
fn theme_file(dir: &Path, n: usize) -> PathBuf {
    dir.join("fonds").join(format!("theme-{n}.jpg"))
}

/// Une rubrique de l'accueil faite par le joueur.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Section {
    /// « rubrique:<n> », qui ne change pas quand on la renomme.
    pub id: String,
    pub name: String,
    pub games: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct Look {
    /// 0 : sans fond ; sinon une des couleurs de `tint`.
    pub tint: usize,
    /// Une image à soi derrière la rubrique (voir `art_file`).
    pub picture: bool,
    /// Le titre n'est montré qu'en mode édition.
    pub untitled: bool,
}

/// Les couleurs de fond d'une rubrique : celles des thèmes.
pub const TINTS: usize = FREE;

pub fn tint(i: usize) -> Option<Color32> {
    DUOS.get(i.checked_sub(1)?).map(|d| d.1)
}

/// Où est gardée l'image de fond d'une rubrique.
pub fn art_file(dir: &Path, part: &str) -> PathBuf {
    let name: String = part.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    dir.join("fonds").join(format!("{name}.jpg"))
}

/// Lit l'image choisie et en garde une copie à `dest`, comme le fond de l'accueil.
pub fn import_art(path: &Path, dest: &Path) -> Result<ColorImage, String> {
    let img = open(path).ok_or(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP"))?;
    let img = if img.width().max(img.height()) > 1600 { img.resize(1600, 1600, FilterType::Triangle) } else { img };
    let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = vec![];
    rgb.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 88)).map_err(|e| e.to_string())?;
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    write_atomic(dest, &out).map_err(|e| tr!("Fond non enregistré : {0}", e))?;
    Ok(pixels(&rgb))
}

pub fn read_art(dest: &Path) -> Option<ColorImage> {
    open(dest).map(|i| pixels(&i))
}

impl Default for Style {
    fn default() -> Style {
        Style { follow: false, colors: 0, back: Back::Cover, waves: true, effect: 0, covers: 6, consoles: true, big_picture: true, recent: true, favourites: true, order: vec![], case: true, sounds: true, boot: true, music: true, air: true, widgets: vec![], sections: vec![], sizes: Default::default(), looks: Default::default(), hidden: vec![], classic: false, rail: false, big_grid: false, plan: 0, scene: 0, lucky: false, pointer: 0, pointer_image: 0, pointer_tip: [0.0; 2], pack: 0, before: None, whole: true, grid: vec![], rows: 3, grid_icons: true, grid_banner: true, grid_tiles: false, chime: 0, themes: vec![], own: None, tone: None, soft: 0, veil: 1, size: 100, shape: 0, frame: 0, named: false, skin: 0, cursor: 0, still: false, clear: false, font: 0, loud: [100; 2], arts: Default::default(), spans: Default::default(), pieces: vec![] }
    }
}

impl Style {
    pub fn pal(&self, dark: bool) -> Pal {
        let (_, accent, second) = DUOS[self.colors.min(DUOS.len() - 1)];
        let rgb = |[r, g, b]: [u8; 3]| Color32::from_rgb(r, g, b);
        let mut pal = match self.own {
            Some(own) => Pal::new(dark, perso::legible(rgb(own[0])), perso::legible(rgb(own[1]))),
            None => Pal::new(dark, accent, second),
        };
        if self.clear {
            pal.glass = pal.glass.gamma_multiply(0.4);
        }
        let pal = self.tone.map_or(pal, |t| pal.tinted(rgb(t)));
        let skin = crate::habillage::Skin::from_id(self.skin).unwrap_or_else(|| {
            if self.back == Back::Colors { crate::habillage::Skin::of(self.scene) } else { crate::habillage::Skin::Standard }
        });
        skin.tune_pal(pal)
    }

    pub fn scale(&self) -> f32 {
        self.size.clamp(SIZES[0], SIZES[4]) as f32 / 100.0
    }

    /// Le voile posé sur le fond, à la force choisie.
    pub fn dim(&self, veil: f32) -> f32 {
        match self.veil {
            0 => veil * 0.45,
            2 => (veil * 1.5).clamp(0.55, 0.9),
            _ => veil,
        }
    }

    /// Sur un écran très large, plus de jaquettes plutôt que des jaquettes qui ne tiennent plus en hauteur.
    pub fn columns(&self, width: f32) -> usize {
        let base = self.covers.clamp(4, 10);
        base.max((width * base as f32 / 1128.0) as usize)
    }
}

fn file(dir: &Path) -> PathBuf {
    dir.join("fond.jpg")
}

pub fn open(path: &Path) -> Option<DynamicImage> {
    let mut decoder = ImageReader::open(path).ok()?.with_guessed_format().ok()?.into_decoder().ok()?;
    // Une photo de téléphone est souvent couchée, avec son sens noté à côté.
    let way = decoder.orientation().ok()?;
    // `from_decoder` ne regarde pas la taille annoncée, qui peut mentir.
    image::Limits::default().reserve(decoder.total_bytes()).ok()?;
    let mut img = DynamicImage::from_decoder(decoder).ok()?;
    img.apply_orientation(way);
    Some(img)
}

/// Copie l'image choisie dans le dossier de Decompii : l'original peut ensuite bouger ou disparaître.
fn import(path: &Path, dir: &Path) -> Result<DynamicImage, String> {
    let img = crisp(open(path).ok_or(tr!("Cette image ne se lit pas : il faut un PNG, un JPEG ou un WebP"))?);
    let img = if img.width().max(img.height()) > 2560 { img.resize(2560, 2560, FilterType::Triangle) } else { img };
    let rgb = DynamicImage::ImageRgb8(img.to_rgb8());
    let mut out = vec![];
    rgb.write_with_encoder(JpegEncoder::new_with_quality(&mut out, 90)).map_err(|e| e.to_string())?;
    write_atomic(&file(dir), &out).map_err(|e| tr!("Fond non enregistré : {0}", e))?;
    Ok(rgb)
}

/// Agrandit une image à la taille d'un écran de console sans la flouter ; une photo, plus grande, reste comme elle est.
fn crisp(img: DynamicImage) -> DynamicImage {
    let (w, h) = (img.width(), img.height());
    let times = 1920u32.div_ceil(w.max(h).max(1));
    if w.max(h) > 400 { img } else { img.resize_exact(w * times, h * times, FilterType::Nearest) }
}

/// Le fond d'un pack ; `motif` : une petite image à répéter sur tout l'écran.
pub fn import_back(raw: &Path, dir: &Path, motif: bool) -> Result<DynamicImage, String> {
    if motif && let Some(one) = open(raw).filter(|i| i.width().max(i.height()) <= 640) {
        let one = one.resize(128, 128, FilterType::Triangle).to_rgba8();
        let mut all = image::RgbaImage::from_pixel(1920, 1080, image::Rgba([255; 4]));
        for (x, y) in (0..1080).step_by(one.height() as usize).flat_map(|y| (0..1920).step_by(one.width() as usize).map(move |x| (x, y))) {
            image::imageops::overlay(&mut all, &one, x, y);
        }
        DynamicImage::ImageRgba8(all).to_rgb8().save_with_format(raw, image::ImageFormat::Png).map_err(|e| e.to_string())?;
    }
    import(raw, dir)
}

/// L'image de fond, adoucie comme choisi : elle ne détourne plus le regard des jaquettes.
fn softened(img: DynamicImage, soft: u8) -> DynamicImage {
    match soft {
        0 => img,
        1 => img.thumbnail(640, 640).fast_blur(2.5),
        _ => img.thumbnail(320, 320).fast_blur(9.0),
    }
}

fn pixels(img: &DynamicImage) -> ColorImage {
    ColorImage::from_rgb([img.width() as usize, img.height() as usize], &img.to_rgb8())
}

/// La partie de l'image qui remplit l'écran sans la déformer.
pub fn fill(image: eframe::egui::Vec2, screen: eframe::egui::Vec2) -> Rect {
    let part = screen / image;
    Rect::from_center_size(pos2(0.5, 0.5), part / part.max_elem())
}

impl App {
    /// À refaire après chaque changement d'apparence.
    pub fn restyle(&mut self) {
        let style = &self.cfg.style;
        (self.ux.pal, self.ux.cursor) = (style.pal(self.cfg.dark), style.cursor);
        self.ux.skin = crate::habillage::Skin::from_id(style.skin).unwrap_or_else(|| {
            if style.back == Back::Colors { crate::habillage::Skin::of(style.scene) } else { crate::habillage::Skin::Standard }
        });
        for (loud, v) in crate::sounds::LOUD.iter().zip(style.loud) {
            loud.store(v, std::sync::atomic::Ordering::Relaxed);
        }
    }

    pub fn follow_windows(&mut self) {
        let dark = self.ctx.system_theme().map(|t| t == eframe::egui::Theme::Dark);
        if let Some(dark) = dark.filter(|d| self.cfg.style.follow && *d != self.cfg.dark) {
            self.cfg.dark = dark;
            self.restyle();
        }
    }

    pub fn load_backdrop(&self) {
        let (path, soft) = (file(&self.source("fond.jpg")), self.cfg.style.soft);
        if self.cfg.style.back == Back::Picture {
            let work = move || Event::Backdrop(false, open(&path).map(|i| pixels(&softened(i, soft))).ok_or(tr!("Ton image de fond est introuvable").into()));
            self.background(async move { tokio::task::spawn_blocking(work).await.ok() });
        }
    }

    /// `chosen` : le joueur vient de la prendre. Sinon, le thème a pu changer pendant la lecture.
    pub fn backdrop_ready(&mut self, chosen: bool, image: Result<ColorImage, String>) {
        if !chosen && self.cfg.style.back != Back::Picture {
            return;
        }
        match image {
            Ok(image) => {
                self.backdrop = Some(self.ctx.load_texture("fond", image, TextureOptions::LINEAR));
                self.cfg.style.back = Back::Picture;
                self.save();
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn take_backdrop(&mut self, path: PathBuf) {
        let (dir, soft) = (self.source("fond.jpg"), self.cfg.style.soft);
        self.background(async move { tokio::task::spawn_blocking(move || Event::Backdrop(true, import(&path, &dir).map(|i| pixels(&softened(i, soft))))).await.ok() });
    }

    pub fn apply_theme(&mut self, t: Theme, picture: Option<PathBuf>) {
        let (home, was) = (self.look_dir(), self.cfg.style.pack);
        self.leave_pack();
        let before = self.before_pack();
        self.put_on(&t);
        let style = &mut self.cfg.style;
        style.back = match (t.back, picture) {
            (Back::Picture, Some(from)) if std::fs::copy(&from, file(&home)).is_ok() => Back::Picture,
            (Back::Picture, _) => Back::Colors,
            (back, _) => back,
        };
        if t.pack != 0 {
            self.enter_pack(&t, before);
        } else if !t.songs.is_empty() {
            self.cfg.menu_songs = t.songs;
        }
        if was != self.cfg.style.pack {
            self.reload_pack();
            self.drop_pack(was);
        }
        self.load_backdrop();
        self.sound(crate::sounds::Cue::Press);
    }

    /// Les couleurs, la forme et les sons d'un thème, sans son image, ses morceaux ni son pack.
    pub fn put_on(&mut self, t: &Theme) {
        let style = &mut self.cfg.style;
        (style.colors, style.waves, style.chime, style.follow) = (t.colors.min(DUOS.len() - 1), t.waves, if (t.chime as usize) < crate::sounds::CHIMES.len() { t.chime } else { 0 }, false);
        (style.effect, style.own, style.tone) = (t.effect, t.own, t.tone);
        style.scene = 0;
        if let Some(form) = t.form.clone() {
            let whole = style.whole;
            form.put(style, whole);
        }
        self.cfg.dark = t.dark;
    }

    /// Pour les essais : voir `DECOMPII_MONTRER`.
    pub fn wear_supplied(&mut self, i: usize) {
        let all: Vec<Theme> = THEMES.iter().map(Supplied::theme).chain(shop_themes()).collect();
        self.apply_theme(all[i % all.len()].clone(), None);
        self.restyle();
    }

    fn theme_now(&self) -> Theme {
        let s = &self.cfg.style;
        Theme { name: String::new(), colors: s.colors, back: s.back, waves: s.waves, effect: s.effect, dark: self.cfg.dark, chime: s.chime, songs: self.cfg.menu_songs.clone(), own: s.own, tone: s.tone, form: Some(Form::of(s)), pack: s.pack, tip: if s.pack == 0 { [0.0; 2] } else { s.pointer_tip } }
    }

    /// Ce thème est-il celui du moment ?
    pub fn worn_theme(&self, t: &Theme) -> bool {
        let (mut now, mut form) = (self.theme_now(), t.form.clone());
        if let (Some(f), Some(n), false) = (&mut form, &now.form, self.cfg.style.whole) {
            (f.plan, f.classic, f.rail, f.banner) = (n.plan, n.classic, n.rail, n.banner);
        }
        now.form = now.form.filter(|_| form.is_some());
        !self.cfg.style.follow && now == Theme { name: String::new(), songs: now.songs.clone(), form, ..t.clone() }
    }

    /// Un thème en vignette : son fond, son accueil en tout petit, son nom.
    pub fn theme_card(&mut self, ui: &Ui, r: Rect, id: Id, name: &str, t: &Theme, on: bool) -> bool {
        let resp = self.ux.hit(ui, r, id, name);
        let (p, pal, look) = (ui.painter().clone(), self.ux.pal, t.pal());
        if !ui.is_rect_visible(r) {
            return resp.clicked();
        }
        let plate = if on { pal.accent } else { pal.plate[0] };
        p.rect_filled(r, 18.0, plate);
        let view = Rect::from_min_max(r.min + vec2(7.0, 7.0), r.max - vec2(7.0, 34.0));
        let form = t.form.clone().unwrap_or_else(|| Form::of(&self.cfg.style));
        let scene = if t.back == Back::Colors { crate::decors::known(form.scene) } else { 0 };
        crate::decors::thumb(&p, view, 12.0, &look, scene, plate);
        self.mini(&p.with_clip_rect(view.intersect(p.clip_rect())), view, &look, &form);
        ui::text(&p, pos2(r.center().x, r.bottom() - 17.0), Align2::CENTER_CENTER, name, 14.5, true, if on { ui::INK } else { pal.text }, r.width() - 16.0);
        if resp.has_focus() {
            self.ux.ring(ui, r, 18.0);
        }
        resp.clicked()
    }

    /// Un accueil en tout petit : les cases à la forme et à la place que leur donne `form`.
    pub fn mini(&self, p: &eframe::egui::Painter, view: Rect, look: &Pal, form: &Form) {
        let tints = [look.accent, look.second, look.accent.lerp_to_gamma(look.second, 0.5), look.accent.lerp_to_gamma(Color32::WHITE, 0.35), look.second.lerp_to_gamma(Color32::BLACK, 0.25)];
        let tile = |c: eframe::egui::Pos2, size: eframe::egui::Vec2, n: usize| {
            let r = Rect::from_center_size(c, size);
            let small = size.min_elem();
            let round = match form.shape {
                1 => 1.0,
                2 => small * 0.36,
                3 => small * 0.5,
                _ => small * 0.18,
            };
            if form.frame < 2 && form.plan != 1 {
                p.rect_filled(r, round, if form.frame == 0 { Color32::from_white_alpha(235) } else { Color32::from_rgb(38, 36, 48) });
                p.rect_filled(r.shrink(small * 0.09), round * 0.8, tints[n % 5]);
            } else {
                p.rect_filled(r, round, tints[n % 5]);
            }
        };
        let (w, h) = (view.width(), view.height());
        let at = |x: f32, y: f32| view.min + vec2(x * w, y * h);
        match (form.plan, form.classic, form.rail) {
            (1, ..) => {
                for n in 0..12 {
                    tile(at(0.17 + 0.22 * (n % 4) as f32, 0.17 + 0.235 * (n / 4) as f32), vec2(w * 0.19, h * 0.2), n * 2);
                }
                p.rect_filled(Rect::from_min_max(at(0.04, 0.82), at(0.96, 0.96)), 5.0, look.plate[0]);
                p.rect_filled(Rect::from_center_size(at(0.5, 0.89), vec2(w * 0.16, h * 0.06)), 2.0, look.text);
            }
            (2, ..) => {
                for n in 0..15 {
                    tile(at(0.18 + 0.16 * (n % 5) as f32, 0.2 + 0.26 * (n / 5) as f32), vec2(h, h) * 0.21, n * 2);
                }
                for n in 0..3 {
                    p.circle_filled(at(0.45 + 0.05 * n as f32, 0.94), 2.0, if n == 0 { look.accent } else { look.muted });
                }
            }
            (3, ..) => {
                for (n, tint) in tints.iter().enumerate() {
                    p.circle_filled(at(0.1 + 0.15 * n as f32, 0.32), h * if n == 1 { 0.1 } else { 0.065 }, tint.gamma_multiply(if n == 1 { 1.0 } else { 0.6 }));
                }
                for (n, y, size) in [(0, 0.1, 0.12), (1, 0.6, 0.22), (2, 0.8, 0.12), (3, 0.95, 0.12)] {
                    tile(at(0.25, y), vec2(h, h) * size, n);
                    p.rect_filled(Rect::from_min_size(at(0.35, y) - vec2(0.0, 2.0), vec2(w * if n == 1 { 0.34 } else { 0.2 }, if n == 1 { 5.0 } else { 3.0 })), 1.5, look.text.gamma_multiply(if n == 1 { 0.9 } else { 0.4 }));
                }
                tile(at(0.86, 0.7), vec2(h * 0.3, h * 0.42), 1);
            }
            (_, _, true) => {
                for (n, x) in [0.2, 0.44, 0.62, 0.8, 0.98].into_iter().enumerate() {
                    let size = if n == 0 { 1.0 } else { 0.72 };
                    p.rect_filled(Rect::from_min_max(at(x - 0.08 * size, 0.72 - 0.58 * size), at(x + 0.08 * size, 0.72)), 3.0, tints[n]);
                }
                p.rect_filled(Rect::from_min_size(at(0.12, 0.8), vec2(w * 0.4, 5.0)), 2.0, look.text);
            }
            (_, true, _) => {
                p.rect_filled(Rect::from_min_max(at(0.06, 0.08), at(0.46, 0.42)), 5.0, look.plate[0]);
                for (n, tint) in tints.iter().take(3).enumerate() {
                    p.rect_filled(Rect::from_min_size(at(0.5 + 0.155 * n as f32, 0.08), vec2(w * 0.135, h * 0.34)), 5.0, *tint);
                }
                for n in 0..7 {
                    p.rect_filled(Rect::from_min_size(at(0.06 + 0.127 * n as f32, 0.56), vec2(w * 0.1, h * 0.36)), 2.0, tints[(n + 1) % 5]);
                }
            }
            _ => {
                p.rect_filled(Rect::from_min_max(at(0.06, 0.07), at(0.94, 0.27)), 5.0, look.plate[0]);
                let (side, step) = (h * 0.2, h * 0.225);
                let columns = (w * 0.9 / step) as usize;
                for n in 0..columns * 3 {
                    tile(at(0.06, 0.32) + vec2((n / 3) as f32, (n % 3) as f32) * step + vec2(side, side) / 2.0, vec2(side, side), n * 2);
                }
            }
        }
    }

    /// Le réglage du moment devient un thème du joueur ; au-delà de douze, le plus ancien laisse sa place.
    fn save_theme(&mut self) {
        let n = (1..).find(|n| !self.cfg.style.themes.iter().any(|t| t.name == tr!("Mon thème {0}", n))).unwrap_or(1);
        if self.cfg.style.themes.len() >= MOST {
            self.remove_theme(0);
        }
        let at = self.cfg.style.themes.len();
        let style = &self.cfg.style;
        let mut back = style.back;
        if back == Back::Picture && (std::fs::create_dir_all(self.dir.join("fonds")).is_err() || std::fs::copy(file(&self.source("fond.jpg")), theme_file(&self.dir, at)).is_err()) {
            back = Back::Colors;
        }
        let theme = Theme { name: tr!("Mon thème {0}", n), back, ..self.theme_now() };
        self.toast(tr!("Thème enregistré : {0}", theme.name));
        self.cfg.style.themes.push(theme);
    }

    /// Retire un thème à soi, et son image ; les suivants prennent son rang (certains n'ont pas d'image).
    fn remove_theme(&mut self, i: usize) {
        if i >= self.cfg.style.themes.len() {
            return;
        }
        let gone = self.cfg.style.themes.remove(i);
        self.drop_pack(gone.pack);
        let _ = std::fs::remove_file(theme_file(&self.dir, i));
        for k in i..MOST {
            let _ = std::fs::rename(theme_file(&self.dir, k + 1), theme_file(&self.dir, k));
        }
        self.theme_open = None;
    }

    /// Un thème reçu d'un ami rejoint « Les miens » ; au-delà de douze, le plus ancien laisse sa place.
    pub fn receive_themes(&mut self) {
        let got = self.social.take_themes();
        for theme in got {
            self.keep_theme(theme);
            self.save();
        }
    }

    pub fn keep_theme(&mut self, theme: Theme) {
        if self.cfg.style.themes.len() >= MOST {
            self.remove_theme(0);
        }
        self.cfg.style.themes.push(theme);
    }

    pub fn wear_mine(&mut self, i: usize) {
        let picture = theme_file(&self.dir, i);
        self.apply_theme(self.cfg.style.themes[i].clone(), Some(picture));
        self.theme_open = Some(i);
    }

    pub fn close_style(&mut self) -> bool {
        let open = std::mem::take(&mut self.styling);
        if open {
            self.ux.refocus = Some(Id::unique("apparence"));
        }
        open
    }

    pub fn style_screen(&mut self, ui: &mut Ui, space: Rect) {
        let before = (self.cfg.dark, self.cfg.style.clone());
        let pages = [tr!("Thèmes"), tr!("Couleurs"), tr!("Fond"), tr!("Accueil"), tr!("Interface"), tr!("Sons"), tr!("Mes accueils")];
        let wide = space.width() / pages.len() as f32;
        for (i, name) in pages.into_iter().enumerate() {
            let r = Rect::from_min_size(space.min + vec2(i as f32 * wide, 0.0), vec2(wide - 8.0, 42.0));
            if self.ux.button(ui, r, Id::unique(("page style", i)), name, kind(self.style_page == i)) {
                (self.style_page, self.confirm) = (i, None);
            }
        }
        self.ux.first = None; // la page y met son premier bouton
        let top = space.top() + 58.0;
        let y = match self.style_page {
            0 => self.themes_page(ui, space, top),
            1 => self.colors_page(ui, space, top),
            2 => self.back_page(ui, space, top),
            3 => self.layout_page(ui, space, top),
            4 => self.interface_page(ui, space, top),
            5 => self.sounds_page(ui, space, top),
            _ => self.homes_page(ui, space, top),
        };
        ui.allocate_space(vec2(1.0, y - space.top()));
        // Depuis les onglets de droite, egui descendrait jusqu'à la barre du bas : les lignes de la page commencent à gauche.
        let content = self.ux.first.replace(Id::unique(("page style", self.style_page)));
        if let Some(tab) = ui.memory(|m| m.focused()).filter(|f| (0..7usize).any(|i| *f == Id::unique(("page style", i)))) {
            ui.memory_mut(|m| m.set_focus_lock_filter(tab, eframe::egui::EventFilter { vertical_arrows: true, ..Default::default() }));
            if ui.input(|i| i.key_pressed(Key::ArrowDown)) {
                self.ux.refocus = content;
            } else if ui.input(|i| i.key_pressed(Key::ArrowUp)) {
                self.ux.refocus = Some(Id::unique("bouton quitter"));
            }
        }
        if before != (self.cfg.dark, self.cfg.style.clone()) {
            self.restyle();
            self.save();
        }
    }

    /// Une ligne de choix dont un seul est pris, ou plusieurs lignes au-delà de cinq ; rend celui qu'on vient de toucher.
    fn choose(&mut self, ui: &Ui, space: Rect, y: &mut f32, title: &str, names: &[&str], now: usize) -> Option<usize> {
        let mut chosen = None;
        for (line, chunk) in names.chunks(5).enumerate() {
            let r = self.case_row(ui, space, y, if line == 0 { title } else { "" }, 60.0);
            for (k, name) in chunk.iter().enumerate() {
                let i = line * 5 + k;
                if self.ux.button(ui, slot(r, k), Id::unique((title, i)), name, kind(now == i)) {
                    chosen = Some(i);
                }
            }
        }
        chosen
    }

    /// Des vignettes, quatre par ligne ; `draw` rend vrai si la sienne est touchée.
    pub fn gallery(&mut self, space: Rect, y: &mut f32, count: usize, columns: usize, tall: f32, mut draw: impl FnMut(&mut App, Rect, usize) -> bool) -> Option<usize> {
        let wide = (space.width() - 12.0 * (columns - 1) as f32) / columns as f32;
        let top = *y;
        *y += count.div_ceil(columns) as f32 * (tall + 12.0);
        let mut chosen = None;
        for i in 0..count {
            let r = Rect::from_min_size(pos2(space.left() + (i % columns) as f32 * (wide + 12.0), top + (i / columns) as f32 * (tall + 12.0)), vec2(wide, tall));
            if draw(self, r, i) {
                chosen = Some(i);
            }
        }
        chosen
    }

    fn themes_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Appliquer"), &[tr!("Tout l'accueil"), tr!("Seulement l'allure")], usize::from(!self.cfg.style.whole)) {
            self.cfg.style.whole = i == 0;
        }
        let pal = self.ux.pal;
        let head = ui::text(ui.painter(), pos2(space.left() + 4.0, y + 14.0), Align2::LEFT_CENTER, tr!("Jeux cultes"), 19.0, true, pal.text, 280.0);
        ui::text(ui.painter(), head.right_center() + vec2(14.0, 1.0), Align2::LEFT_CENTER, tr!("Habillage complet, décor animé et musique dédiée"), 13.5, false, pal.muted, space.right() - head.right() - 20.0);
        y += 38.0;
        let games = game_themes();
        let chosen = self.gallery(space, &mut y, games.len(), 4, 152.0, |app, r, i| {
            let t = &games[i];
            let on = app.worn_theme(t);
            let scene = t.form.as_ref().map_or(0, |f| f.scene);
            let note = if on {
                (tr!("Porté").to_string(), ui::GREEN)
            } else {
                (if crate::univers::shown(scene) { crate::langue::t(crate::habillage::Skin::of(scene).label()) } else { tr!("Offert") }.to_string(), t.pal().accent)
            };
            app.poster(ui, r, Id::unique(("jeux cultes", i)), t, on, &note)
        });
        if let Some(i) = chosen {
            self.wear_theme(games[i].clone());
        }
        y += 8.0;
        ui::text(ui.painter(), pos2(space.left() + 4.0, y + 14.0), Align2::LEFT_CENTER, tr!("Thèmes simples"), 19.0, true, pal.text, 420.0);
        y += 38.0;
        let supplied = THEMES.each_ref().map(Supplied::theme);
        let chosen = self.gallery(space, &mut y, supplied.len(), 4, 150.0, |app, r, i| {
            let t = &supplied[i];
            let on = app.worn_theme(t);
            app.theme_card(ui, r, Id::unique(("thèmes", i)), crate::langue::t(THEMES[i].name), t, on)
        });
        if let Some(i) = chosen {
            self.apply_theme(supplied[i].clone(), None);
        }
        self.bought_themes(ui, space, &mut y);
        y += 6.0;
        self.game_shelf(ui, space, &mut y);
        y += 6.0;
        let r = self.case_row(ui, space, &mut y, tr!("Les miens"), 60.0);
        if self.ux.button(ui, slot(r, 0), Id::unique("enregistrer thème"), tr!("Enregistrer"), Kind::Primary) {
            self.save_theme();
            self.theme_open = Some(self.cfg.style.themes.len() - 1);
        }
        if self.ux.button(ui, slot(r, 1), Id::unique("ouvrir pack"), tr!("Ouvrir un pack…"), Kind::Plain) {
            self.pick(Pick::Pack);
        }
        let mine = self.cfg.style.themes.clone();
        let chosen = self.gallery(space, &mut y, mine.len(), 4, 150.0, |app, r, i| {
            let on = app.theme_open == Some(i);
            app.theme_card(ui, r, Id::unique(("mes thèmes", i)), &mine[i].name, &mine[i], on)
        });
        if let Some(i) = chosen {
            self.wear_mine(i);
        }
        // Le thème à soi choisi : son nom, l'offrir à un ami en ligne, le retirer.
        if let Some(i) = self.theme_open.filter(|&i| i < self.cfg.style.themes.len()) {
            let r = self.case_row(ui, space, &mut y, tr!("Ce thème"), 60.0);
            let mut name = self.cfg.style.themes[i].name.clone();
            self.ux.field(ui, slot(r, 0).union(slot(r, 1)), Id::unique(("nom thème", i)), &mut name, tr!("Nom du thème"), 24);
            self.cfg.style.themes[i].name = name;
            // shortcut: deux amis en ligne au plus tiennent sur la ligne ; passer à une liste si cela gêne.
            for (k, (id, friend)) in self.social.friends().into_iter().filter(|(_, f)| f.online()).take(2).enumerate() {
                if self.ux.button(ui, slot(r, 2 + k), Id::unique(("offrir thème", k)), &tr!("À {0}", friend.name), Kind::Plain) {
                    self.social.send_theme(id, self.cfg.style.themes[i].clone(), self.rt.handle());
                }
            }
            if self.ux.button(ui, slot(r, 4), Id::unique(("retirer thème", i)), tr!("Supprimer"), Kind::Plain) {
                self.remove_theme(i);
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Origine"), 60.0);
        // Un second appui confirme : les dossiers et les cases à soi partent aussi. Les thèmes enregistrés restent.
        let sure = self.confirm.as_deref() == Some("style");
        if self.ux.button(ui, slot(r, 0), Id::unique("style d'origine"), if sure { tr!("Vraiment ?") } else { tr!("Tout remettre") }, Kind::Plain) {
            self.confirm = if sure { None } else { Some("style".into()) };
            if sure {
                let was = self.cfg.style.pack;
                self.leave_pack();
                let themes = std::mem::take(&mut self.cfg.style.themes);
                (self.cfg.dark, self.cfg.style) = (true, Style { themes, ..Style::default() });
                self.reload_pack();
                self.drop_pack(was);
            }
        }
        y
    }

    fn colors_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let follow = self.cfg.style.follow;
        let system = if cfg!(not(windows)) { tr!("Système") } else { tr!("Comme Windows") };
        let now = if follow { 2 } else { usize::from(!self.cfg.dark) };
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Lumière"), &[tr!("Sombre"), tr!("Clair"), system], now) {
            self.cfg.style.follow = i == 2;
            if i < 2 {
                self.cfg.dark = i == 0;
            }
        }

        let pal = self.ux.pal;
        let r = self.case_row(ui, space, &mut y, tr!("Paires"), 60.0);
        // Celles du pass n'apparaissent qu'une fois gagnées, ou offertes avec un thème.
        let shown: Vec<usize> = (0..DUOS.len()).filter(|&i| i == self.cfg.style.colors || self.cfg.pass.owns_color(i)).collect();
        for (k, &i) in shown.iter().enumerate() {
            let (name, accent, second) = DUOS[i];
            let name = crate::langue::t(name);
            let c = pos2(r.left() + 170.0 + k as f32 * 46.0, r.center().y);
            let cell = Rect::from_center_size(c, vec2(42.0, 42.0));
            let resp = self.ux.hit(ui, cell, Id::unique(("couleurs", i)), name);
            let p = ui.painter();
            p.circle_filled(c, 16.0, accent);
            p.with_clip_rect(cell.with_min_x(c.x)).circle_filled(c, 16.0, second);
            if i == self.cfg.style.colors && self.cfg.style.own.is_none() {
                p.circle_filled(c, 5.5, pal.text);
            }
            if resp.has_focus() {
                self.ux.ring(ui, cell.shrink(4.0), 18.0);
            }
            if resp.clicked() {
                (self.cfg.style.colors, self.cfg.style.own) = (i, None);
            }
        }

        let bytes = |c: Color32| [c.r(), c.g(), c.b()];
        for (k, title) in [tr!("Boutons"), tr!("Appoint")].into_iter().enumerate() {
            let r = self.case_row(ui, space, &mut y, title, 118.0);
            let now = self.cfg.style.own.map(|own| Color32::from_rgb(own[k][0], own[k][1], own[k][2]));
            if let Some(c) = self.picker(ui, r, title, now, true) {
                let mut own = self.cfg.style.own.unwrap_or([bytes(pal.accent), bytes(pal.second)]);
                self.cfg.style.own = c.map(|c| {
                    own[k] = bytes(c);
                    own
                });
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Teinte"), 118.0);
        let now = self.cfg.style.tone.map(|[r, g, b]| Color32::from_rgb(r, g, b));
        if let Some(c) = self.picker(ui, r, "teinte", now, true) {
            self.cfg.style.tone = c.map(bytes);
        }
        let note = tr!("La teinte colore les fonds et les panneaux. Une couleur trop sombre ou trop claire est ajustée pour que tout reste lisible.");
        ui::paragraph(ui.painter(), pos2(space.left() + 4.0, y), note, 14.0, false, pal.muted, space.width() - 8.0, 3).bottom() + 10.0
    }

    fn back_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        // Jaquette du jeu choisi ou au hasard, deux couleurs, décor dessiné, image à soi.
        let s = &self.cfg.style;
        let now = match s.back {
            Back::Cover => usize::from(s.lucky),
            Back::Colors => 2 + usize::from(s.scene > 0),
            Back::Picture => 4,
        };
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Fond"), &[tr!("Jaquette"), tr!("Au hasard"), tr!("Couleurs"), tr!("Dessiné"), tr!("Mon image")], now) {
            let s = &mut self.cfg.style;
            match i {
                0 | 1 => (s.back, s.lucky) = (Back::Cover, i == 1),
                2 => (s.back, s.scene) = (Back::Colors, 0),
                3 => (s.back, s.scene) = (Back::Colors, s.scene.max(1)),
                // L'image ne remplace le fond qu'une fois choisie et lue.
                _ => self.pick(Pick::Backdrop),
            }
        }
        if self.cfg.style.back == Back::Colors && self.cfg.style.scene > 0 {
            let pal = self.ux.pal;
            let chosen = self.gallery(space, &mut y, crate::decors::SCENES.len(), 6, 110.0, |app, r, i| {
                let name = crate::langue::t(crate::decors::SCENES[i]);
                let (on, resp) = (app.cfg.style.scene as usize == i + 1, app.ux.hit(ui, r, Id::unique(("décor", i)), name));
                if ui.is_rect_visible(r) {
                    let (p, plate) = (ui.painter(), if on { pal.accent } else { pal.plate[0] });
                    p.rect_filled(r, 16.0, plate);
                    crate::decors::thumb(p, Rect::from_min_max(r.min + vec2(6.0, 6.0), r.max - vec2(6.0, 28.0)), 12.0, &pal, i as u8 + 1, plate);
                    ui::text(p, pos2(r.center().x, r.bottom() - 14.0), Align2::CENTER_CENTER, name, 13.0, true, if on { ui::INK } else { pal.text }, r.width() - 12.0);
                    if resp.has_focus() {
                        app.ux.ring(ui, r, 16.0);
                    }
                }
                resp.clicked()
            });
            if let Some(i) = chosen {
                self.cfg.style.scene = i as u8 + 1;
            }
            y += 4.0;
        }
        if self.cfg.style.back == Back::Picture
            && let Some(i) = self.choose(ui, space, &mut y, tr!("Netteté"), &[tr!("Nette"), tr!("Douce"), tr!("Floue")], self.cfg.style.soft as usize)
        {
            self.cfg.style.soft = i as u8;
            self.load_backdrop();
        }
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Voile"), &[tr!("Léger"), tr!("Normal"), tr!("Fort")], self.cfg.style.veil as usize) {
            self.cfg.style.veil = i as u8;
        }
        let r = self.case_row(ui, space, &mut y, tr!("Animation"), 60.0);
        let name = crate::pass::effect_name(self.cfg.style.effect);
        if self.ux.button(ui, slot(r, 0), Id::unique("vagues"), name, kind(self.cfg.style.waves)) {
            self.cfg.style.waves ^= true;
        }
        if self.ux.button(ui, slot(r, 2), Id::unique("panneaux clairs"), tr!("Panneaux transparents"), kind(self.cfg.style.clear)) {
            self.cfg.style.clear ^= true;
        }
        if self.ux.button(ui, slot(r, 1), Id::unique("fond immobile"), tr!("Immobile"), kind(self.cfg.style.still)) {
            self.cfg.style.still ^= true;
        }
        y
    }

    /// Les six dispositions de l'accueil, en petit : celle qui est touchée.
    pub fn homes(&mut self, ui: &Ui, space: Rect, y: &mut f32, tall: f32, now: usize) -> Option<usize> {
        let names = [tr!("Grille d'icônes"), tr!("Chaînes"), tr!("Pages d'icônes"), tr!("En croix"), tr!("Rubriques"), tr!("Défilement")];
        let pal = self.ux.pal;
        self.gallery(space, y, names.len(), 3, tall, |app, r, i| {
            let form = Form { plan: HOMES[i].0, classic: HOMES[i].1, rail: HOMES[i].2, ..Form::of(&app.cfg.style) };
            let resp = app.ux.hit(ui, r, Id::unique(("disposition", i)), names[i]);
            let (p, plate) = (ui.painter(), if i == now { pal.accent } else { pal.plate[0] });
            p.rect_filled(r, 18.0, plate);
            let view = Rect::from_min_max(r.min + vec2(7.0, 7.0), r.max - vec2(7.0, 34.0));
            let scene = if app.cfg.style.back == Back::Colors { app.cfg.style.scene } else { 0 };
            crate::decors::thumb(p, view, 12.0, &pal, scene, plate);
            app.mini(&p.with_clip_rect(view.intersect(p.clip_rect())), view, &pal, &form);
            ui::text(p, pos2(r.center().x, r.bottom() - 17.0), Align2::CENTER_CENTER, names[i], 14.5, true, if i == now { ui::INK } else { pal.text }, r.width() - 16.0);
            if resp.has_focus() {
                app.ux.ring(ui, r, 18.0);
            }
            resp.clicked()
        })
    }

    fn layout_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let s = &self.cfg.style;
        let now = HOMES.iter().position(|h| if s.plan > 0 { h.0 == s.plan } else { *h == (0, s.classic, s.rail) }).unwrap_or(0);
        let chosen = self.homes(ui, space, &mut y, 160.0, now);
        if let Some(i) = chosen {
            (self.cfg.style.plan, self.cfg.style.classic, self.cfg.style.rail) = HOMES[i];
        }
        y += 4.0;
        if let Some(i) = self.choose(ui, space, &mut y, "Big Picture", &[tr!("Comme l'accueil"), tr!("Défilement")], usize::from(!self.cfg.style.big_grid)) {
            self.cfg.style.big_grid = i == 0;
        }
        if now < 4 || self.cfg.style.big_grid {
            let r = self.case_row(ui, space, &mut y, tr!("Grille"), 60.0);
            let style = &mut self.cfg.style;
            let parts = [(tr!("Icônes des jeux"), &mut style.grid_icons), (tr!("Bandeau"), &mut style.grid_banner), (tr!("Raccourcis"), &mut style.grid_tiles), (tr!("Noms"), &mut style.named)];
            for (i, (name, on)) in parts.into_iter().enumerate() {
                *on ^= self.ux.button(ui, slot(r, i), Id::unique(("grille", i)), name, kind(*on));
            }
            if let Some(i) = self.choose(ui, space, &mut y, tr!("Forme"), &[tr!("Arrondie"), tr!("Carrée"), tr!("Très ronde"), tr!("Cercle")], self.cfg.style.shape as usize) {
                self.cfg.style.shape = i as u8;
            }
            if let Some(i) = self.choose(ui, space, &mut y, tr!("Cadre"), &[tr!("Clair"), tr!("Sombre"), tr!("Aucun")], self.cfg.style.frame as usize) {
                self.cfg.style.frame = i as u8;
            }
        }
        let covers = crate::affichage::COVERS;
        let now = covers.iter().position(|c| *c == self.cfg.style.covers).unwrap_or(1);
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Jaquettes"), &[tr!("Petites"), tr!("Moyennes"), tr!("Grandes")], now) {
            self.cfg.style.covers = covers[i];
        }

        let r = self.case_row(ui, space, &mut y, tr!("Accueil"), 60.0);
        let style = &mut self.cfg.style;
        let parts = [(tr!("Consoles"), &mut style.consoles), ("Big Picture", &mut style.big_picture), (tr!("Récents"), &mut style.recent), (tr!("Favoris"), &mut style.favourites)];
        for (i, (name, on)) in parts.into_iter().enumerate() {
            *on ^= self.ux.button(ui, slot(r, i), Id::unique(("accueil", i)), name, kind(*on));
        }
        if self.ux.button(ui, slot(r, 4), Id::unique("ranger"), tr!("Ranger"), Kind::Primary) {
            self.switch(if self.railed() { Tab::Games } else { Tab::Home });
            self.toggle_arranging();
        }

        // Deux rangées de boutons : sept widgets ne tiennent pas sur une.
        for (line, chunk) in crate::widgets::WIDGETS.chunks(5).enumerate() {
            let r = self.case_row(ui, space, &mut y, if line == 0 { tr!("Widgets") } else { "" }, 60.0);
            for (i, (id, name)) in chunk.iter().enumerate() {
                let on = self.cfg.style.widgets.iter().any(|w| w == id);
                if self.ux.button(ui, slot(r, i), Id::unique(("widget", *id)), crate::langue::t(name), kind(on)) {
                    if on { self.cfg.style.widgets.retain(|w| w != id) } else { self.cfg.style.widgets.push(id.to_string()) }
                }
            }
        }
        y
    }

    fn interface_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let names = SIZES.map(|s| format!("{s} %"));
        let now = SIZES.iter().position(|s| *s == self.cfg.style.size).unwrap_or(2);
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Taille"), &names.each_ref().map(String::as_str), now) {
            self.cfg.style.size = SIZES[i];
        }
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Curseur"), &cursors(), self.cfg.style.cursor as usize) {
            self.cfg.style.cursor = i as u8;
        }
        if cfg!(not(target_os = "android"))
            && let Some(i) = self.choose(ui, space, &mut y, tr!("Souris"), &crate::decors::POINTERS.map(crate::langue::t), self.cfg.style.pointer as usize)
        {
            if i == 4 {
                self.art_for = Some("allure:souris".into());
                self.pick(Pick::PartArt);
            } else {
                self.cfg.style.pointer = i as u8;
            }
        }
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Police"), &["Decompii", tr!("Système"), tr!("La mienne…")], self.cfg.style.font as usize) {
            if i == 2 { self.pick(Pick::Font) } else { self.set_font(i as u8) }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Lancement"), 60.0);
        if self.ux.button(ui, slot(r, 0), Id::unique("boîtier animé"), tr!("Boîtier animé"), kind(self.cfg.style.case)) {
            self.cfg.style.case ^= true;
        }
        y
    }

    fn sounds_page(&mut self, ui: &mut Ui, space: Rect, mut y: f32) -> f32 {
        let r = self.case_row(ui, space, &mut y, tr!("Sons"), 60.0);
        if self.ux.button(ui, slot(r, 0), Id::unique("sons"), tr!("Interface"), kind(self.cfg.style.sounds)) {
            self.cfg.style.sounds ^= true;
        }
        if self.ux.button(ui, slot(r, 1), Id::unique("sons des consoles"), tr!("Sons des consoles"), kind(self.cfg.style.boot && self.cfg.style.sounds)) {
            self.cfg.style.boot ^= true;
        }
        let names = crate::sounds::CHIMES.map(crate::langue::t);
        if let Some(i) = self.choose(ui, space, &mut y, tr!("Style"), &names, self.cfg.style.chime as usize) {
            self.cfg.style.chime = i as u8;
            crate::sounds::read_mine(self.source("interface").join("interface"));
            self.sound(crate::sounds::Cue::Press);
        }
        for (k, title) in [tr!("Force"), tr!("Jingles")].into_iter().enumerate() {
            let levels = [25, 50, 75, 100];
            let now = levels.iter().position(|v| *v == self.cfg.style.loud[k]).unwrap_or(3);
            if let Some(i) = self.choose(ui, space, &mut y, title, &["25 %", "50 %", "75 %", "100 %"], now) {
                self.cfg.style.loud[k] = levels[i];
                crate::sounds::LOUD[k].store(levels[i], std::sync::atomic::Ordering::Relaxed);
                self.sound(crate::sounds::Cue::Press);
            }
        }
        let r = self.case_row(ui, space, &mut y, tr!("Musique"), 60.0);
        let own = self.cfg.menu_songs.iter().any(|p| p.0 == crate::jukebox::OWN);
        if self.ux.button(ui, slot(r, 0), Id::unique("musique du thème"), tr!("Celle du thème"), kind(self.cfg.style.air)) {
            self.cfg.style.air ^= true;
            self.save();
        }
        if self.ux.button(ui, slot(r, 1), Id::unique("musique à soi"), tr!("Mon fichier…"), kind(own)) {
            self.pick(Pick::Song);
        }
        if own && self.ux.button(ui, slot(r, 2), Id::unique("musique retirée"), tr!("Retirer"), Kind::Plain) {
            self.cfg.menu_songs.retain(|p| p.0 != crate::jukebox::OWN);
            self.restart_menu_music();
            self.save();
        }
        if cfg!(not(target_os = "android")) {
            let r = self.case_row(ui, space, &mut y, tr!("Mes sons"), 60.0);
            let console = tr!("Pose ici ton propre son de démarrage pour une console, en .wav ou .mp3 : 3ds, gc, n64, sms, md ou gb. Par exemple gc.wav pour la GameCube. Sans fichier, Decompii joue le sien.");
            let own = tr!("Pose ici tes sons en .wav ou .mp3 : curseur, appui, retour, onglet et message. Par exemple appui.wav. Choisis ensuite « Les miens ».");
            for (i, (name, dir, help)) in [(tr!("Interface"), self.look_dir().join("interface"), own), (tr!("Consoles"), self.boot_sounds(), console)].into_iter().enumerate() {
                if self.ux.button(ui, slot(r, i), Id::unique(("mes sons", i)), name, Kind::Plain) {
                    let done = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join("LISEZ-MOI.txt"), help)).and_then(|()| crate::sheet::open_folder(&dir));
                    if let Err(e) = done {
                        self.toast(e.to_string());
                    }
                }
            }
        }
        y
    }
}

fn kind(on: bool) -> Kind {
    if on { Kind::Primary } else { Kind::Plain }
}

/// Le bouton `i` d'une ligne de Personnaliser (voir `App::case_row`).
fn slot(r: Rect, i: usize) -> Rect {
    let step = ((r.width() - 160.0) / 5.0).min(170.0);
    Rect::from_min_size(pos2(r.left() + 150.0 + i as f32 * step, r.top() + 11.0), vec2(step - 10.0, 38.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (perso::luminance(a) + 0.05, perso::luminance(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn every_palette_stays_readable() {
        for (name, accent, second) in DUOS {
            assert!(contrast(accent, ui::INK) > 4.5, "{name} : bouton {}", contrast(accent, ui::INK));
            for pal in [Pal::new(true, accent, second), Pal::new(false, accent, second)] {
                for ink in [pal.ink(accent), pal.ink(second)] {
                    let worst = pal.plate.map(|b| contrast(ink, b)).into_iter().fold(99.0, f32::min);
                    assert!(worst > 3.8, "{name} : texte {worst}");
                }
            }
        }
    }

    #[test]
    fn supplied_themes_are_free_readable_and_all_different() {
        let themes = THEMES.each_ref().map(Supplied::theme);
        for (i, t) in themes.iter().enumerate() {
            // Une paire du pass ne s'offre pas avec un thème.
            assert!(t.colors < FREE && t.clone().shared() == *t, "{}", t.name);
            assert!(!themes[..i].iter().any(|x| Theme { name: t.name.clone(), ..x.clone() } == *t), "{}", t.name);
            let pal = t.pal();
            assert!(contrast(pal.accent, ui::INK) > 4.4 && contrast(pal.text, pal.plate[0]) > 4.5, "{}", t.name);
        }
        for t in shop_themes() {
            let pal = t.pal();
            assert!(contrast(pal.accent, ui::INK) > 4.4 && contrast(pal.text, pal.plate[0]) > 4.5, "{}", t.name);
            assert_eq!(t.shared().form.unwrap().scene, 0);
        }
        for plan in 0..=5 {
            assert!(THEMES.iter().any(|t| t.plan == plan));
        }
    }

    #[test]
    fn an_old_theme_still_loads_and_changes_only_colors() {
        let t: Theme = serde_json::from_str(r#"{"name": "Vieux", "colors": 2, "back": "Colors", "dark": true}"#).unwrap();
        assert!(t.form.is_none());
        let mut style = Style { shape: 2, ..Default::default() };
        Form { plan: 3, scene: 99, pointer: 4, ..Form::of(&style) }.put(&mut style, false);
        assert_eq!((style.plan, style.scene, style.pointer, style.shape), (0, 0, 0, 2));
    }

    #[test]
    fn damaged_choices_still_draw() {
        let style: Style = serde_json::from_str(r#"{"colors": 99, "covers": 0}"#).unwrap();
        style.pal(true);
        assert_eq!((style.columns(1128.0), style.waves), (4, true));
        assert_eq!([1000.0, 1128.0, 1590.0].map(|w| Style::default().columns(w)), [6, 6, 8]);
    }

    #[test]
    fn own_picture_is_copied_and_fills_the_screen() {
        let dir = std::env::temp_dir().join(format!("decompii-fond-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("photo.png");
        DynamicImage::new_rgb8(3000, 1000).save(&path).unwrap();
        let img = import(&path, &dir).unwrap();
        assert_eq!((img.width(), img.height(), softened(img, 2).width()), (2560, 853, 320));
        std::fs::remove_file(&path).unwrap();
        assert!(open(&file(&dir)).is_some());
        std::fs::write(&path, "pas une image").unwrap();
        assert!(import(&path, &dir).is_err());
        assert!(open(&file(&dir)).is_some()); // un échec garde l'ancien fond
        std::fs::remove_dir_all(dir).unwrap();

        let uv = fill(vec2(2000.0, 1000.0), vec2(1000.0, 1000.0));
        assert_eq!((uv.width(), uv.height()), (0.5, 1.0));
    }
}
