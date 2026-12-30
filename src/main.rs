#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Là, ni notifications de Windows, ni Python, ni fenêtres de choix : ce qui ne sert qu'à eux dort.
#![cfg_attr(target_os = "android", allow(dead_code, unused_imports, unused_mut))]

// Le premier : ses macros servent à tous les autres.
#[macro_use]
mod langue;
mod airs;
#[cfg(target_os = "android")]
mod android;
mod archive;
mod affichage;
mod arrange;
mod atelier;
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // sur le PC, seulement photographiée pour les jaquettes
mod banner;
mod battery;
mod boutique;
mod cartridge;
mod chat;
mod connexions;
mod consoles;
mod covers;
mod croix;
mod decors;
mod dessin;
#[cfg(not(target_os = "android"))]
mod captures;
mod photo;
#[cfg(not(target_os = "android"))]
mod dossiers;
mod cseq;
mod engines;
mod essai;
mod friends;
mod gacha;
#[cfg(not(target_os = "android"))]
mod gcpad;
mod inventaire;
mod jaudio;
mod jukebox;
mod library;
mod machine;
mod mii;
mod modpage;
mod mods;
mod music;
mod n64seq;
mod musyx;
#[cfg(not(target_os = "android"))]
mod notice;
mod opening;
mod pad;
mod pass;
mod perso;
mod profile;
mod padview;
mod packs;
mod pins;
mod jeux;
mod mondes;
mod univers;
mod places;
mod saisie;
mod saves;
mod screens;
mod sheet;
mod sounds;
mod succes;
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // sur le PC, seulement photographiée pour les jaquettes
mod stage;
mod steam;
mod storage;
mod style;
mod synth;
mod tray;
mod tuiles;
mod ui;
mod surprises;
mod updating;
mod visite;
mod widgets;
mod grille;
mod guide;
mod habillage;
mod home;
mod iidb;
mod notes;
#[cfg(windows)]
mod hidpads;
#[cfg(not(target_os = "android"))]
mod install;
#[cfg(not(target_os = "android"))]
mod prep;
#[cfg(not(target_os = "android"))]
mod quick;
#[cfg(not(target_os = "android"))]
mod window;
mod works;

use covers::Art;
use eframe::egui::{self, Align2, Color32, Context, FontData, FontDefinitions, FontFamily, Id, Key, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2};
use friends::{EndpointId, Net, Played, Social, State, Status};
use engines::{ENGINES, Engine, Progress, Release, STEAM};
use langue::t;
use jukebox::{Albums, Jukebox, Place};
use library::{Config, Game};
use modpage::ModsPage;
use storage::{Disk, Usage};
use style::{Back, Plan};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    mem::ManuallyDrop,
    path::{Path, PathBuf},
    process::{Child, Stdio},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};
use ui::{CORAL, IRIS, Icon, TEAL, Ux};

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Home,
    Games,
    Mods,
    Music,
    Pass,
    Friends,
    Settings,
}

const BANANA: Color32 = Color32::from_rgb(250, 210, 66);

/// Onglet, icône, nom, et nom court écrit sous l'icône.
const TABS: [(Tab, Icon, &str, &str, Color32); 7] = [
    (Tab::Home, Icon::Home, later!("Accueil"), later!("Accueil"), IRIS),
    (Tab::Games, Icon::Pad, later!("Mes jeux"), later!("Jeux"), Color32::from_rgb(92, 178, 236)),
    (Tab::Mods, Icon::Banana, later!("Mods GameBanana"), later!("Mods"), BANANA),
    (Tab::Music, Icon::Note, later!("Juke-box"), later!("Musique"), Color32::from_rgb(214, 128, 232)),
    (Tab::Pass, Icon::Star, later!("Pass de combat"), later!("Pass"), Color32::from_rgb(168, 214, 92)),
    (Tab::Friends, Icon::Smile, later!("Amis"), later!("Amis"), TEAL),
    (Tab::Settings, Icon::Sliders, later!("Réglages"), later!("Réglages"), CORAL),
];

/// Le moteur d'Android ne prend pas de mods.
fn tabs() -> Vec<(Tab, Icon, &'static str, &'static str, Color32)> {
    TABS.into_iter().filter(|t| !cfg!(target_os = "android") || t.0 != Tab::Mods).map(|(tab, icon, long, short, color)| (tab, icon, t(long), t(short), color)).collect()
}

/// La case d'un menu dans la barre du bas.
fn dock_id(tab: Tab) -> Id {
    Id::unique(("dock", tab as usize))
}

/// Ce que le joueur choisit dans une fenêtre de Windows.
#[derive(Clone, Copy)]
enum Pick {
    /// La console dont le moteur s'installe, sinon vide.
    Games(&'static str),
    /// Numéro de la ligne et son nom, dans « Dossiers du disque ».
    Place(usize, &'static str),
    Backdrop,
    Mii,
    /// Où ranger la copie des sauvegardes.
    SavesOut,
    /// Une copie de sauvegardes à remettre.
    SavesIn,
    /// L'image d'une rubrique, d'une case ou d'un jeu (voir `App::art_for`).
    PartArt,
    Font,
    /// Une musique à soi pour les menus.
    Song,
    /// Un logiciel de l'ordinateur à poser sur l'accueil.
    #[cfg(not(target_os = "android"))]
    Program,
    /// Où ranger un accueil à partager ; un accueil reçu.
    #[cfg(not(target_os = "android"))]
    HomeOut,
    HomeIn,
    /// Un pack de thème (voir `packs.rs`).
    Pack,
}

/// Les images que Decompii sait lire.
#[cfg(not(target_os = "android"))]
const PACKS: [&str; 2] = ["zip", "ibxpack"];
#[cfg(not(target_os = "android"))]
const SONGS: [&str; 2] = ["mp3", "wav"];
const PICTURES: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];
#[cfg(windows)]
const PROGRAMS: [&str; 3] = ["exe", "lnk", "url"];
#[cfg(not(any(windows, target_os = "android")))]
const PROGRAMS: [&str; 3] = ["desktop", "AppImage", "sh"];

#[cfg(not(target_os = "android"))]
fn pick_title(what: Pick) -> String {
    match what {
        Pick::Games("") => tr!("Dossier de tes jeux").into(),
        Pick::Games(console) => format!("{} ({console})", tr!("Dossier de tes jeux")),
        Pick::Place(_, name) => name.into(),
        Pick::Backdrop => tr!("Ton image de fond").into(),
        Pick::PartArt => tr!("Choisis une image").into(),
        Pick::Song => tr!("Une musique .mp3 ou .wav").into(),
        Pick::Font => tr!("Une police .ttf ou .otf").into(),
        Pick::Program => tr!("Le programme à ouvrir").into(),
        Pick::HomeOut => tr!("Où enregistrer cet accueil").into(),
        Pick::HomeIn => tr!("Un accueil enregistré par Decompii").into(),
        Pick::Pack => tr!("Un pack de thème .zip ou .ibxpack").into(),
        Pick::Mii => tr!("Un Mii de ta 3DS, ou son CFL_DB.dat").into(),
        Pick::SavesOut => tr!("Où ranger la copie de tes sauvegardes").into(),
        Pick::SavesIn => tr!("Une copie de sauvegardes faite par Decompii").into(),
    }
}

enum Event {
    /// Ce que contient un dossier parcouru à la manette (voir `dossiers.rs`).
    #[cfg(not(target_os = "android"))]
    Listed(Option<PathBuf>, dossiers::Listing),
    Picked(Pick, PathBuf),
    /// Image ou description que le réseau n'a pas donnée : à redemander.
    Forget(String),
    Missing(&'static str, Vec<&'static str>),
    Open,
    /// Select + Start tenus sur une manette : Decompii revient, avec son menu rapide.
    #[cfg(not(target_os = "android"))]
    Chord,
    /// Une capture demandée ; prise, ou manquée ; l'album lu ; une de ses images, en petit ou en grand.
    #[cfg(not(target_os = "android"))]
    Capture(bool),
    #[cfg(not(target_os = "android"))]
    Shot(Result<PathBuf, String>),
    #[cfg(not(target_os = "android"))]
    Album(Vec<captures::Shot>),
    #[cfg(not(target_os = "android"))]
    Glance(PathBuf, bool, Option<egui::ColorImage>),
    /// La capture choisie, prête à être dessinée.
    #[cfg(not(target_os = "android"))]
    Under(PathBuf, Option<EndpointId>, Option<Vec<u8>>),
    /// La langue du téléphone a changé.
    #[cfg(target_os = "android")]
    Language,
    /// Clic sur la notification Windows d'un ami ; `None` : le dernier annoncé.
    Answer(Option<EndpointId>),
    /// Réponse écrite ou choisie dans une notification.
    Reply(EndpointId, String),
    /// Une demande d'ami acceptée, ou refusée, depuis une notification.
    Judge(EndpointId, bool),
    /// Windows n'a pas montré cette notification.
    #[cfg_attr(not(windows), allow(dead_code))]
    Unshown(String, EndpointId),
    Quit,
    /// Une annonce, et l'ami qui attend une réponse s'il y en a un.
    Toast(String, Option<friends::Caller>),
    Scanned(Vec<Game>),
    Cover(String, Art),
    /// L'icône d'un jeu lue hors de l'interface (un disque dans une archive), et les textes de sa bannière.
    Icon(String, Option<egui::ColorImage>, Option<[String; 3]>),
    /// L'image large et le logo d'un jeu Steam, pour le bandeau.
    Wide(String, Option<egui::ColorImage>, Option<egui::ColorImage>),
    /// Une bannière à photographier pour en faire la jaquette, et où la garder.
    #[cfg(not(target_os = "android"))]
    Shoot(String, banner::Banner, PathBuf),
    /// La bannière animée du jeu choisi est lue (voir `covers::Live`).
    #[cfg(not(target_os = "android"))]
    Live(String, Option<banner::Banner>),
    Release(&'static str, Result<Release, String>),
    /// Les succès RetroAchievements du joueur (voir `profile.rs`).
    Trophies { linking: bool, asked: String, found: Result<profile::News, profile::Refusal> },
    /// La liste entière d'un jeu, et ceux gagnés ; `None` : rien de neuf.
    /// La banque d'images d'iiSU (voir `iidb.rs`).
    Iidb(iidb::Said),
    Feats { user: String, id: u32, list: Option<Vec<succes::Feat>>, won: Option<Vec<u32>> },
    Downloaded(&'static str, f32),
    /// Où en est la mise à jour de Decompii lui-même.
    Updated(updating::State),
    /// L'heure de regarder si les moteurs installés ont une nouvelle version.
    Look,
    Installed(&'static str, Result<engines::Installed, String>),
    /// Ce qu'une copie ou un retour de sauvegardes a donné, à dire au joueur.
    Saves(Result<String, String>),
    Progress(Progress),
    /// Les jeux à compiler d'avance ; où en est celui en cours, par numéro ; sa fin (voir `prep.rs`).
    #[cfg(not(target_os = "android"))]
    ToBuild(std::collections::VecDeque<String>),
    /// Des disques convertis sont-ils partis ? Et le jeu délaissé à archiver.
    ToPack(bool, Option<Game>),
    #[cfg(not(target_os = "android"))]
    Building(u64, Progress),
    #[cfg(not(target_os = "android"))]
    Built(u64, Result<(), String>),
    /// Noms des fonctions du jeu, pris avant sa première compilation.
    Named { key: String, done: Result<(), String> },
    Exited { played: Duration, error: Option<String> },
    /// Les musiques des jeux qui en donnent aux menus.
    MenuSongs(jukebox::Albums),
    ModsFound { key: String, page: u32, found: Result<(Vec<mods::Mod>, bool), String> },
    ModsMine { key: String, mine: mods::Shelf },
    ModDone { key: String, id: String, done: Result<String, String>, mine: mods::Shelf },
    About { id: String, about: mods::About },
    Albums(Albums, bool),
    Backdrop(bool, Result<egui::ColorImage, String>),
    /// Le thème tiré d'un jeu, et son fond.
    GameTheme(Box<style::Theme>, PathBuf),
    PartArt(String, Result<egui::ColorImage, String>),
    /// Une image à soi est lue : son accueil, son numéro, ses vues.
    Art(u32, u32, perso::Frames),
    /// L'image choisie pour une case est copiée sous ce numéro.
    CaseImage(String, Result<u32, String>),
    /// L'image à redessiner en pixels est lue.
    Traced(Option<dessin::Canvas>),
    /// La jaquette choisie pour ce jeu est copiée ; un accueil reçu est lu, sous ce numéro.
    Box(String, Result<PathBuf, String>),
    /// L'accueil d'un ami est là, ou pas (voir `visite.rs`) ; et sa porte à soi, ouverte depuis une annonce.
    Visited(EndpointId, Result<Box<visite::Arrival>, Option<String>>),
    OpenDoor(EndpointId),
    HomeRead(u32, Result<Box<perso::Kept>, String>),
    Pack(Result<Box<style::Theme>, String>),
    /// L'accueil est exporté, ou pas.
    Home(Result<String, String>),
    /// L'extrait d'un morceau choisi pour l'allumage d'une console.
    BootSong(&'static str, Place, Option<banner::Sound>),
    /// Les bruitages de la machine à capsules (voir `gacha.rs`).
    Party(Vec<std::sync::Arc<banner::Sound>>),
    Decoded(Place, Option<music::Sound>),
    Measured(HashMap<String, Usage>, Vec<Disk>),
    Freed { key: String, done: Result<String, String> },
    /// Compression des jeux : combien sont faits, sur combien.
    Squeezing(usize, usize),
    Packing(Progress),
    /// Un jeu archivé ou restauré, et ce qu'on en dit.
    Packed { key: String, packed: bool, done: Result<String, String> },
    /// Celui qu'on a lancé est restauré : il s'ouvre.
    Unpacked { key: String, done: Result<(), String> },
    /// Finie : la place gagnée, et ce qui a empêché un jeu d'en gagner.
    Squeezed(u64, Option<String>),
    /// Un des dossiers du disque change de place : numéro, part faite.
    Moving(usize, f32),
    Moved(Result<String, String>),
}

/// Une annonce à l'écran. `at` : depuis quand ; `None` : pas encore vue, la fenêtre est cachée.
struct Notice {
    text: String,
    at: Option<Instant>,
    from: Option<friends::Caller>,
    /// L'image d'un succès tout juste gagné ; vide : une étoile.
    badge: Option<String>,
}

/// Ce que le joueur choisit sous une annonce.
enum Quick {
    Write,
    Draw,
    Say(String),
    Judge(bool),
    Door,
}

/// Le jeu lancé : d'abord préparé par son moteur, puis joué.
/// Un jeu qu'on archive, ou qu'on restaure sans le lancer.
struct Packing {
    key: String,
    progress: Progress,
    /// Parti tout seul, il se tait.
    auto: bool,
    /// Lâché, il arrête le travail.
    _wanted: Arc<()>,
}

struct Running {
    key: String,
    title: String,
    engine: &'static str,
    pid: u32,
    progress: Progress,
    /// Quand le joueur a demandé l'arrêt.
    stopped: Option<Instant>,
    since: Instant,
    /// Lâché avec le lancement : celui qui suit un jeu Steam sait alors qu'il n'est plus attendu.
    _wanted: Arc<()>,
}

struct Cover {
    tex: TextureHandle,
    blur: TextureHandle,
    accent: Color32,
    frank: Color32,
}

/// Fond d'écran : couleur seule, ou jaquette floutée.
#[derive(Clone, PartialEq)]
struct Wall {
    blur: Option<egui::TextureId>,
    accent: Color32,
}

struct App {
    dir: PathBuf,
    cfg: Config,
    /// Jamais détruit : il attendrait la fin du jeu suivi, fenêtre figée. Tout s'arrête avec le programme.
    rt: ManuallyDrop<tokio::runtime::Runtime>,
    /// Modèle des fenêtres de choix, rattachées à la nôtre.
    #[cfg(not(target_os = "android"))]
    dialogs: rfd::AsyncFileDialog,
    http: reqwest::Client,
    slots: Arc<tokio::sync::Semaphore>,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    ctx: Context,
    pad: pad::Pad,
    ux: Ux,
    social: Social,
    tab: Tab,
    console: Option<&'static Engine>,
    sheet: Option<String>,
    /// La fiche ouverte montre un jeu déjà compilé.
    built: bool,
    mods: Option<ModsPage>,
    /// Plein écran demandé à la fenêtre, et jeu en grand dans le carrousel.
    full: bool,
    rail: String,
    search: String,
    /// La recherche vient d'être validée.
    searched: bool,
    /// Description de chaque mod vu, par numéro GameBanana.
    about: HashMap<String, mods::About>,
    jukebox: Jukebox,
    /// Place prise par chaque jeu ; `None` tant que la mesure n'est pas faite.
    usage: Option<HashMap<String, Usage>>,
    disks: Vec<Disk>,
    /// Jeu dont on attend la confirmation avant de libérer sa place, et celui en cours.
    confirm: Option<String>,
    freeing: Option<String>,
    squeezing: Option<(usize, usize)>,
    packing: Option<Packing>,
    missing: HashMap<&'static str, Vec<&'static str>>,
    games: Arc<Vec<Game>>,
    covers: HashMap<String, Option<Cover>>,
    #[cfg(not(target_os = "android"))]
    camera: Option<covers::Camera>,
    /// La bannière animée du bandeau de l'accueil, et le jeu dont on la lit.
    #[cfg(not(target_os = "android"))]
    live: Option<covers::Live>,
    #[cfg(not(target_os = "android"))]
    live_wanted: Option<String>,
    /// Le thème à soi choisi dans Personnaliser, qu'on peut renommer, offrir ou retirer.
    theme_open: Option<usize>,
    /// Les textes de la bannière des disques GameCube : nom, éditeur, description.
    gc_texts: HashMap<String, [String; 3]>,
    /// L'image large et le logo des jeux Steam ; `None` le temps de les lire.
    wides: HashMap<String, Option<(Option<egui::TextureHandle>, Option<egui::TextureHandle>)>>,
    #[cfg(not(target_os = "android"))]
    shots: Vec<(String, banner::Banner, PathBuf)>,
    /// Logo de chaque console, par moteur.
    /// Les dossiers surveillés, et s'il y a quelqu'un pour voir le résultat (voir `watch_games`).
    dirs: Arc<std::sync::Mutex<Vec<PathBuf>>>,
    awake: Arc<std::sync::atomic::AtomicBool>,
    clock: Option<works::Clock>,
    logos: HashMap<&'static str, TextureHandle>,
    releases: HashMap<&'static str, Option<Result<Release, String>>>,
    installs: HashMap<&'static str, f32>,
    update: updating::State,
    /// La prochaine version de Decompii s'installe-t-elle ? Lu par la tâche de `follow_updates`, que `look` réveille.
    install_it: Arc<std::sync::atomic::AtomicBool>,
    look: Arc<tokio::sync::Notify>,
    /// Versions déjà tentées sans demander : un échec n'est pas répété sans fin.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    tried: std::collections::HashSet<(&'static str, String)>,
    /// Se rouvrir une fois fermé, sur la nouvelle version.
    restart: bool,
    running: Option<Running>,
    #[cfg(not(target_os = "android"))]
    prep: prep::Prep,
    /// Android : l'installation de la nouvelle version a été lancée.
    #[cfg(target_os = "android")]
    apk_asked: bool,
    /// Le mode rangement, et la dernière tuile dessinée : cliquée, sous le curseur.
    arranging: Option<arrange::Arranging>,
    /// Le panneau « Affichage » est ouvert.
    displaying: bool,
    links: Option<connexions::Links>,
    touched: Option<(Id, bool, bool)>,
    /// La jaquette dont on a ouvert la fiche : le curseur y revient.
    opened_from: Option<Id>,
    /// Le jeu dont le boîtier est en train de s'ouvrir.
    opening: Option<(Game, Instant)>,
    /// Le même, tant qu'il attend la fin de l'animation pour s'ouvrir.
    boarding: Option<Game>,
    speaker: Sender<sounds::Cue>,
    /// Le son que cette image réclame, et quand le dernier est parti.
    cue: Option<sounds::Cue>,
    /// La visite de Deco, au premier démarrage.
    tour: Option<guide::Tour>,
    /// L'écran qui propose d'installer Decompii sur le PC.
    #[cfg(not(target_os = "android"))]
    setup: Option<install::Setup>,
    sounded: Instant,
    /// Où étaient l'onglet et le curseur à l'image d'avant.
    heard: (Tab, Option<Id>),
    /// La tuile sous le curseur et depuis quand ; les jeux déjà préparés pour un lancement rapide.
    warming: (Option<Id>, Instant),
    warmed: std::collections::HashSet<String>,
    toasts: Vec<Notice>,
    /// La réponse en train d'être écrite dans une annonce.
    quick: Option<(EndpointId, String)>,
    /// Les amis en train de jouer, relus à chaque image.
    players: Vec<(EndpointId, friends::Friend)>,
    /// Les derniers, gardés pour être relus, et l'écran qui les montre.
    news: Vec<(String, chrono::DateTime<chrono::Local>)>,
    /// Les nouveautés de la version, à l'écran.
    notes_open: bool,
    reading: bool,
    wall: [Wall; 2],
    fade: f32,
    next_wall: Option<Wall>,
    /// L'image de fond du joueur, et l'écran « Personnaliser » ouvert dans les réglages.
    backdrop: Option<TextureHandle>,
    styling: bool,
    /// La page du pass : lui, la boutique, ou les badges.
    shop: usize,
    party: gacha::Party,
    /// Un thème qu'on vient de mettre : depuis quand, son nom et ses deux couleurs.
    unveil: Option<(Instant, String, [Color32; 2])>,
    /// Un thème de la boutique porté pour voir, et celui qui vient d'être payé (voir `essai.rs`).
    trial: Option<essai::Trial>,
    door: Option<visite::Threshold>,
    spending: Option<essai::Spending>,
    /// Le badge qui vient d'être posé sur l'accueil, et quand (voir `gacha.rs`).
    landed: Option<(String, Instant)>,
    /// Quand la page d'une case, ou « Ajouter », s'est ouverte : ce qu'elle montre surgit.
    unfolded: Instant,
    /// La capsule en train de sortir de la machine.
    pull: Option<gacha::Pull>,
    /// Le badge regardé en grand.
    shown_badge: Option<gacha::Look>,
    /// La page de Personnaliser.
    style_page: usize,
    /// Les états de l'accueil pendant l'édition, pour « Défaire ».
    undo: Vec<style::Style>,
    /// Les images à soi de l'accueil, par numéro ; `None` : en cours de lecture.
    arts: HashMap<u32, Option<perso::Moving>>,
    /// La rubrique ouverte dans Réglages (voir `screens::DRAWERS`).
    drawer: usize,
    measured: Option<Instant>,
    /// Quand chaque jaquette a servi pour la dernière fois.
    cover_uses: HashMap<String, Instant>,
    /// À l'image d'avant, le curseur était dans leur colonne ; la souris était sur l'une d'elles.
    in_drawers: bool,
    hovered_drawer: bool,
    /// La page d'une rubrique de l'accueil ouverte, par sa clé (voir `home.rs`).
    home_editing: Option<String>,
    /// Les images de fond des rubriques, et celle pour qui une image est en train d'être choisie.
    part_art: HashMap<String, egui::TextureHandle>,
    art_for: Option<String>,
    /// La grille de l'accueil : où elle est, où elle va, l'icône tenue, le dossier ouvert (voir `grille.rs`).
    grid_x: f32,
    /// Voir `croix.rs`.
    cross: croix::Place,
    /// L'allure de la case en train d'être dessinée dans la grille.
    skin: Option<perso::Art>,
    /// La minute de la dernière jaquette tirée au hasard pour le fond.
    lucky: i64,
    grid_goal: f32,
    grid_held: Option<String>,
    folder_open: Option<String>,
    /// La case du curseur, et la vue à replacer d'un coup après un zoom pour qu'il la garde.
    grid_focus: Option<usize>,
    grid_snap: bool,
    /// L'icône qui doit reprendre le curseur une fois posée.
    grid_follow: Option<String>,
    /// L'icône que la souris ou le doigt fait glisser en mode édition.
    grid_drag: Option<String>,
    /// Les icônes 3DS lues dans les ROM, une fois chacune (`None` : illisible, la jaquette sert).
    icons: HashMap<String, Option<egui::TextureHandle>>,
    /// L'écran « Dossiers du disque », et le déplacement en cours.
    placing: bool,
    /// L'écran « Manette ».
    mapping: bool,
    moving: Option<(usize, f32)>,
    /// Le jeu dont un mod s'installe, même si sa page n'est plus ouverte.
    modding: Option<String>,
    friend_code: String,
    /// Ami dont la conversation est ouverte, et le message en cours d'écriture.
    chat: Option<EndpointId>,
    draft: String,
    /// Le profil ouvert, le sien compris, et le compte RetroAchievements en cours de saisie : nom, clé.
    profile: Option<EndpointId>,
    retro_draft: [String; 2],
    asked_trophies: Option<Instant>,
    feats: succes::Feats,
    /// La connexion à RetroAchievements attend sa réponse.
    linking: bool,
    iidb: iidb::Desk,
    mii: Option<mii::Mii>,
    atelier: Option<atelier::Atelier>,
    drawing: Option<dessin::Drawing>,
    /// L'album des captures, ouvert.
    #[cfg(not(target_os = "android"))]
    captures: Option<captures::Album>,
    /// Une capture est en train d'être prise.
    #[cfg(not(target_os = "android"))]
    shooting: bool,
    /// Les dessins de la conversation ouverte, par numéro de message.
    letters: HashMap<(bool, i64), dessin::Leaf>,
    /// Sans icône près de l'horloge, fermer la fenêtre quitte pour de bon.
    tray: Option<tray::Tray>,
    /// L'ami annoncé par la dernière notification Windows.
    caller: Option<EndpointId>,
    hidden: bool,
    /// Depuis combien de secondes les tuiles de l'accueil arrivent (voir `grille::arrive`).
    arrival: f32,
    /// Messages non lus annoncés par l'icône.
    told: u32,
    /// La question « quitter ? » est posée, et la réponse est oui.
    leaving: bool,
    /// Le PC s'éteint ou redémarre une fois Decompii fermé ; avant, si un jeu est ouvert, il demande.
    #[cfg(not(target_os = "android"))]
    power: Option<window::Power>,
    #[cfg(not(target_os = "android"))]
    power_asked: Option<window::Power>,
    #[cfg(not(target_os = "android"))]
    browser: Option<dossiers::Browser>,
    /// Les touches de cette image, pour la fenêtre du dessus seulement (clavier à l'écran, dossiers).
    keys: Vec<Key>,
    ask_later: bool,
    /// Quand chercher un autre jeu délaissé.
    next_pack: Instant,
    /// Un second écran montre la bannière du jeu et les informations de la barre du haut.
    dual: bool,
    /// À deux écrans, le menu ouvert l'a été depuis la barre du bas : le curseur y reviendra.
    docked: bool,
    /// L'élément d'où « bas », ou « haut » (vrai), vient de partir : s'il a encore le curseur, rien n'était de ce côté.
    stuck: Option<(Id, bool)>,
    /// La place de cet écran dans l'interface : fenêtres et menus s'y ouvrent.
    upper: Option<Rect>,
    /// L'accueil ou les jeux, gardés sur l'écran principal pendant qu'un menu est ouvert sur l'autre.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    base: Tab,
    /// Le joueur choisit ses jeux sur l'écran du haut.
    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    flipped: bool,
    /// Ce qu'il affiche déjà.
    #[cfg(target_os = "android")]
    shown: [String; 4],
    /// Les batteries de l'appareil et des manettes, relues de temps en temps ; celles déjà signalées presque vides.
    charges: Vec<battery::Charge>,
    /// Le menu rapide est ouvert : reprendre ou quitter le jeu, mettre le PC en veille.
    #[cfg(not(target_os = "android"))]
    quick_menu: bool,
    charged: Option<Instant>,
    warned: std::collections::HashSet<String>,
    surprises: surprises::Surprises,
    /// Dernière fois que quelque chose a bougé à l'écran.
    stirred: Instant,
    /// Hors de vue, la mémoire a déjà été rendue à Windows.
    #[cfg(not(target_os = "android"))]
    trimmed: bool,
    #[cfg(not(target_os = "android"))]
    beat: window::Beat,
    /// Heure de la dernière image et total des pauses : l'horloge des animations s'arrête avec elles.
    seen: f64,
    paused: f64,
    /// L'écran du haut a déjà montré un jeu.
    #[cfg(target_os = "android")]
    star: Option<String>,
    quit: bool,
}

impl App {
    fn new(ctx: &Context, #[cfg(not(target_os = "android"))] dialogs: rfd::AsyncFileDialog, dir: PathBuf) -> Result<App, String> {
        #[allow(unused_mut)]
        let mut cfg = Config::load(&dir)?;
        #[cfg(target_os = "android")]
        {
            // Le moteur est dans le même APK : toujours là, toujours à sa version.
            let version = android::call("version", &[]).unwrap_or_default();
            cfg.engines.insert(ENGINES[0].id.into(), engines::Installed { version, digest: String::new(), root: ENGINES[0].home() });
        }
        places::mend();
        let _ = std::fs::create_dir_all(cfg.games_dir(&dir)); // en cas d'échec, « Ouvrir » le dira
        let (tx, rx) = channel();
        let notify = {
            let (tx, ctx) = (tx.clone(), ctx.clone());
            move |text, from| {
                let _ = tx.send(Event::Toast(text, from));
                ctx.request_repaint();
            }
        };
        let social = Social::new(&dir, &cfg.name, notify)?;
        let client = || {
            let http = reqwest::Client::builder();
            #[cfg(target_os = "android")]
            let http = http.tls_certs_only(android::authorities());
            http.user_agent("decompii").connect_timeout(Duration::from_secs(15)).read_timeout(Duration::from_secs(30))
        };
        let http = client().build().map_err(|e| e.to_string())?;
        // Celui qui porte une clé dans son en-tête ne suit aucun renvoi : elle partirait ailleurs.
        let direct = client().redirect(reqwest::redirect::Policy::none()).build().map_err(|e| e.to_string())?;
        // À côté de ses données, ou de decompii.exe pour qui l'emporte sur une clé.
        univers::look_in([Some(dir.clone()), std::env::current_exe().ok().and_then(|e| Some(e.parent()?.to_path_buf()))].into_iter().flatten());
        fonts(ctx, cfg.style.font, &packs::place(&dir, cfg.home, &cfg.style, "police.ttf"));
        let plain = Wall { blur: None, accent: IRIS };
        let mut app = App {
            rt: ManuallyDrop::new(runtime().map_err(|e| e.to_string())?),
            #[cfg(not(target_os = "android"))]
            dialogs,
            slots: Arc::new(tokio::sync::Semaphore::new(6)),
            ctx: ctx.clone(),
            pad: { let mut pad = pad::Pad::new(); pad.remap(&cfg.pad); pad },
            ux: Ux::new(cfg.style.pal(cfg.dark)),
            tab: Tab::Home,
            console: None,
            sheet: None,
            built: false,
            mods: None,
            full: false,
            rail: String::new(),
            search: String::new(),
            searched: false,
            about: HashMap::new(),
            jukebox: Jukebox::default(),
            usage: None,
            disks: vec![],
            confirm: None,
            freeing: None,
            squeezing: None,
            packing: None,
            missing: HashMap::new(),
            games: Arc::default(),
            covers: HashMap::new(),
            #[cfg(not(target_os = "android"))]
            camera: None,
            #[cfg(not(target_os = "android"))]
            live: None,
            #[cfg(not(target_os = "android"))]
            live_wanted: None,
            theme_open: None,
            gc_texts: HashMap::new(),
            wides: HashMap::new(),
            #[cfg(not(target_os = "android"))]
            shots: vec![],
            dirs: Arc::default(),
            awake: Arc::default(),
            clock: None,
            logos: ENGINES.iter().chain([&STEAM]).filter_map(|e| Some((e.id, logo(ctx, e)?))).collect(),
            releases: HashMap::new(),
            installs: HashMap::new(),
            running: None,
            arranging: None,
            displaying: false,
            links: None,
            touched: None,
            opened_from: None,
            opening: None,
            boarding: None,
            tour: None,
            #[cfg(not(target_os = "android"))]
            setup: None,
            #[cfg(not(target_os = "android"))]
            prep: Default::default(),
            speaker: sounds::speaker(),
            cue: None,
            sounded: Instant::now(),
            heard: (Tab::Home, None),
            warming: (None, Instant::now()),
            warmed: Default::default(),
            toasts: vec![],
            news: vec![],
            notes_open: false,
            reading: false,
            wall: [plain.clone(), plain],
            fade: 1.0,
            next_wall: None,
            backdrop: None,
            styling: false,
            shop: 0,
            party: Default::default(),
            unveil: None,
            trial: None,
            door: None,
            spending: None,
            landed: None,
            unfolded: Instant::now(),
            pull: None,
            shown_badge: None,
            style_page: 0,
            undo: vec![],
            arts: HashMap::new(),
            drawer: 0,
            measured: None,
            cover_uses: HashMap::new(),
            in_drawers: false,
            hovered_drawer: false,
            home_editing: None,
            part_art: HashMap::new(),
            art_for: None,
            grid_x: 0.0,
            cross: Default::default(),
            skin: None,
            lucky: 0,
            grid_goal: 0.0,
            grid_held: None,
            folder_open: None,
            grid_focus: None,
            grid_snap: false,
            grid_follow: None,
            grid_drag: None,
            icons: HashMap::new(),
            placing: false,
            mapping: false,
            moving: None,
            modding: None,
            friend_code: String::new(),
            chat: None,
            draft: String::new(),
            profile: None,
            retro_draft: Default::default(),
            asked_trophies: None,
            feats: Default::default(),
            linking: false,
            iidb: iidb::Desk::new(direct),
            mii: mii::load(),
            atelier: None,
            drawing: None,
            #[cfg(not(target_os = "android"))]
            captures: None,
            #[cfg(not(target_os = "android"))]
            shooting: false,
            letters: HashMap::new(),
            tray: None,
            caller: None,
            quick: None,
            players: vec![],
            hidden: false,
            arrival: 0.0,
            told: 0,
            leaving: false,
            #[cfg(not(target_os = "android"))]
            power: None,
            #[cfg(not(target_os = "android"))]
            power_asked: None,
            #[cfg(not(target_os = "android"))]
            browser: None,
            keys: vec![],
            ask_later: false,
            next_pack: Instant::now() + archive::PAUSE,
            dual: false,
            docked: false,
            stuck: None,
            upper: None,
            base: Tab::Games,
            flipped: false,
            #[cfg(target_os = "android")]
            shown: Default::default(),
            charges: vec![],
            #[cfg(not(target_os = "android"))]
            quick_menu: false,
            charged: None,
            warned: Default::default(),
            update: updating::State::Looking,
            install_it: Arc::new(cfg.auto_update.into()),
            look: Default::default(),
            tried: Default::default(),
            #[cfg(target_os = "android")]
            apk_asked: false,
            restart: false,
            surprises: Default::default(),
            stirred: Instant::now(),
            #[cfg(not(target_os = "android"))]
            trimmed: false,
            #[cfg(not(target_os = "android"))]
            beat: window::Beat::new(),
            seen: 0.0,
            paused: 0.0,
            #[cfg(target_os = "android")]
            star: None,
            quit: false,
            dir,
            cfg,
            http,
            tx,
            rx,
            social,
        };
        app.games = Arc::new(library::kept_list(&app.dir));
        app.rescan();
        app.watch_games();
        app.restyle();
        sounds::read_mine(app.source("interface").join("interface"));
        app.load_backdrop();
        app.load_part_art();
        app.go_online();
        ENGINES.iter().for_each(|e| app.want_release(e));
        app.follow_updates();
        app.tray = tray::Tray::new(&app.dir, app.remote());
        app.greet_version();
        if let Some(version) = std::env::args().skip_while(|a| a != updating::BACK).nth(1) {
            app.toast(tr!("Decompii {0} plantait au démarrage : la version d'avant est revenue", version));
        }
        if !app.cfg.welcomed {
            app.tour = Some(guide::Tour::new(guide::Told::Visit));
        }
        // Pour `outils/captures.ps1` : une fenêtre ouverte dès le départ, à photographier.
        match std::env::var("DECOMPII_MONTRER").as_deref() {
            Ok("quitter") => app.leaving = true,
            Ok("notes") => app.notes_open = true,
            Ok("accueil") => app.open_part(arrange::PARTS[2]),
            Ok("affichage") => app.displaying = true,
            Ok("connexions") => app.open_links(),
            Ok("edition") => app.arranging = Some(Default::default()),
            Ok("atelier") => app.open_atelier(false),
            Ok(at) if at.starts_with("dessin:") => app.open_drawing(&at[7..]),
            #[cfg(not(target_os = "android"))]
            Ok("album") => app.open_captures(None),
            Ok("deco") => app.surprise(surprises::Surprise::Code),
            Ok(at) if at.starts_with("boite:") => app.opening = app.games.iter().find(|g| g.engine.short == &at[6..]).map(|g| (g.clone(), Instant::now() + Duration::from_secs(5))),
            Ok("pass") => app.tab = Tab::Pass,
            Ok("boutique") => (app.tab, app.shop) = (Tab::Pass, 1),
            Ok("badges") => (app.tab, app.shop) = (Tab::Pass, 2),
            Ok("succes") => app.open_feats(None),
            Ok("inventaire") => (app.tab, app.shop) = (Tab::Pass, 3),
            Ok(at) if at.starts_with("perso") => (app.tab, app.styling, app.style_page) = (Tab::Settings, true, at[5..].parse().unwrap_or(0)),
            Ok(at) if at.starts_with("pack:") => app.import_pack(at[5..].into()),
            Ok(at) if at.starts_with("theme:") => app.wear_supplied(at[6..].parse().unwrap_or(0)),
            Ok(at) if at.starts_with("partie:") || at.starts_with("allure:") => app.open_part(at),
            #[cfg(not(target_os = "android"))]
            Ok("menu") => app.quick_menu = true,
            // Pendant la partie d'un essai, au bout de tant de secondes.
            #[cfg(not(target_os = "android"))]
            Ok(at) if at.starts_with("menu:") => {
                let (wake, wait) = (app.remote(), at[5..].parse().unwrap_or(5));
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(wait));
                    wake(Event::Chord);
                });
            }
            _ => {}
        }
        #[cfg(not(target_os = "android"))]
        if install::running_installed() {
            // Après une mise à jour, Windows doit montrer la bonne version.
            let _ = install::register();
        } else if !app.cfg.install_asked {
            app.setup = Some(install::Setup::default());
        }
        app.hang_door();
        app.tell_friends();
        #[cfg(target_os = "android")]
        {
            android::ready(ctx, app.remote());
            // Avec un second écran, celui-ci sert d'abord à choisir un jeu.
            app.dual = android::call("partager", &[]).is_some_and(|v| !v.is_empty());
            app.flipped = android::call("inverse", &[]).is_some_and(|v| !v.is_empty());
            if app.dual {
                app.tab = Tab::Games;
            }
            if let Some(party) = android::party() {
                app.track(party);
            }
        }
        Ok(app)
    }

    /// Envoie un évènement depuis un autre fil, même fenêtre cachée.
    fn remote(&self) -> impl Fn(Event) + Send + Sync + 'static {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        move |event| {
            let _ = tx.send(event);
            ctx.request_repaint();
        }
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.call(text.into(), None);
    }

    /// Une annonce à laquelle on peut répondre. Seule la dernière de chaque ami garde ses boutons.
    fn call(&mut self, text: String, from: Option<friends::Caller>) {
        if let Some((id, _)) = from {
            self.settle(id);
        }
        self.stirred = Instant::now();
        self.news.push((text.clone(), chrono::Local::now()));
        let extra = self.news.len().saturating_sub(50);
        self.news.drain(..extra);
        self.toasts.push(Notice { text, at: None, from, badge: None });
    }

    /// Les annonces de cet ami n'attendent plus de réponse.
    fn settle(&mut self, id: EndpointId) {
        self.toasts.iter_mut().filter(|n| n.from.is_some_and(|(i, _)| i == id)).for_each(|n| n.from = None);
    }

    fn reply(&mut self, id: EndpointId, words: &str) {
        // Retiré entre l'annonce et la réponse : rien ne part vers lui.
        if self.is_friend(id) {
            self.say(id, words);
            self.social.read(Some(id));
        }
        self.quick.take_if(|(to, _)| *to == id);
        self.settle(id);
    }

    fn judge(&mut self, id: EndpointId, yes: bool) {
        if self.social.friends().iter().any(|(i, f)| *i == id && f.state == friends::State::Incoming) {
            if yes { self.social.accept(id) } else { self.social.refuse(id) }
        }
        self.settle(id);
    }

    /// Le Mii d'un ami dans un fichier que Windows sait montrer ; il lui faut une extension.
    fn face_file(&self, id: EndpointId) -> Option<PathBuf> {
        let look = self.social.friends().into_iter().find(|(i, _)| *i == id)?.1.mii?;
        let kept = covers::kept(&self.dir.join("images"), &mii::picture_url(&look, "face", 270));
        let file = kept.with_extension("png");
        (file.is_file() || (std::fs::metadata(&kept).is_ok_and(|m| m.len() > 0) && std::fs::copy(&kept, &file).is_ok())).then_some(file)
    }

    fn is_friend(&self, id: EndpointId) -> bool {
        self.social.friends().iter().any(|(i, f)| *i == id && f.state == friends::State::Friend)
    }

    #[cfg(target_os = "android")]
    fn pick(&self, what: Pick) {
        android::pick(what);
    }

    /// Ouvre la fenêtre de choix de Windows sans arrêter l'affichage ni la musique ; à la manette, la nôtre.
    #[cfg(not(target_os = "android"))]
    fn pick(&mut self, what: Pick) {
        if self.pad.used {
            return self.browse(what);
        }
        let dialog = self.dialogs.clone().set_title(pick_title(what));
        let found: std::pin::Pin<Box<dyn Future<Output = Option<rfd::FileHandle>> + Send>> = match what {
            Pick::Games(_) | Pick::Place(..) => Box::pin(dialog.pick_folder()),
            Pick::Backdrop | Pick::PartArt => Box::pin(dialog.add_filter(tr!("Images"), &PICTURES).pick_file()),
            Pick::Mii => Box::pin(dialog.pick_file()),
            Pick::SavesOut => Box::pin(dialog.set_file_name(dossiers::COPY).add_filter("zip", &["zip"]).save_file()),
            Pick::SavesIn | Pick::HomeIn => Box::pin(dialog.add_filter("zip", &["zip"]).pick_file()),
            Pick::Pack => Box::pin(dialog.add_filter(tr!("Pack"), &PACKS).pick_file()),
            Pick::HomeOut => Box::pin(dialog.set_file_name(dossiers::HOME).add_filter("zip", &["zip"]).save_file()),
            Pick::Song => Box::pin(dialog.add_filter(tr!("Musique"), &SONGS).pick_file()),
            Pick::Font => Box::pin(dialog.add_filter(tr!("Police"), &["ttf", "otf"]).pick_file()),
            Pick::Program => Box::pin(dialog.add_filter(tr!("Programme"), &PROGRAMS).pick_file()),
        };
        self.background(async move { found.await.map(|f| Event::Picked(what, f.into())) });
    }

    fn sound(&mut self, cue: sounds::Cue) {
        sounds::CHIME.store(self.cfg.style.chime, std::sync::atomic::Ordering::Relaxed);
        if self.cfg.style.sounds {
            // Le curseur peut filer : chaque case s'entend.
            if cue != sounds::Cue::Move {
                self.sounded = Instant::now();
            }
            let _ = self.speaker.send(cue);
        }
    }

    /// Un seul son par image : celui demandé, sinon l'onglet, le clic, ou le curseur qui avance.
    fn echo(&mut self) {
        let now = (self.tab, self.ux.last);
        let (tab, at) = std::mem::replace(&mut self.heard, now);
        // Le curseur saute aussi de lui-même, après un clic ou quand son bouton disparaît : ce n'est pas le joueur qui avance.
        let moved = at.is_some() && at != now.1 && self.sounded.elapsed() > Duration::from_millis(250) && self.stirred.elapsed() < Duration::from_millis(200);
        let cue = self.cue.take().or(match () {
            _ if tab != now.0 => Some(sounds::Cue::Tab),
            _ if self.ux.pressed => Some(sounds::Cue::Press),
            _ if moved => Some(sounds::Cue::Move),
            _ => None,
        });
        if let Some(cue) = cue {
            self.sound(cue);
        }
    }

    fn save(&mut self) {
        // Un thème à l'essai, ou l'accueil d'un ami, n'est jamais enregistré.
        let inside = self.inside();
        if inside {
            self.swap_host();
        }
        self.swap_trial();
        let saved = self.cfg.save(&self.dir);
        self.hang_door();
        self.swap_trial();
        if inside {
            self.swap_host();
        }
        if let Err(e) = saved {
            self.toast(tr!("Réglages non enregistrés : {0}", e));
        }
    }

    /// Lance une tâche de fond dont le résultat revient comme évènement.
    fn background(&self, task: impl Future<Output = Option<Event>> + Send + 'static) {
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.rt.spawn(async move {
            if let Some(event) = task.await {
                let _ = tx.send(event);
                ctx.request_repaint();
            }
        });
    }

    /// Un jeu copié dans un de ses dossiers, ou retiré, change la liste en quelques secondes, sans rien demander.
    fn watch_games(&self) {
        let (dirs, awake, send) = (self.dirs.clone(), self.awake.clone(), self.remote());
        std::thread::spawn(move || {
            let look = || library::glance(&dirs.lock().unwrap_or_else(|e| e.into_inner()).clone());
            let mut told = look();
            let mut last = told.clone();
            loop {
                std::thread::sleep(Duration::from_secs(3));
                // Personne ne regarde, ou l'appareil dort : le disque aussi.
                if !awake.swap(false, std::sync::atomic::Ordering::Relaxed) {
                    continue;
                }
                let now = look();
                // Deux coups d'œil identiques, et plus aucun fichier en cours d'écriture.
                let calm = now == last && now.iter().filter(|(p, m)| told.get(*p) != Some(*m)).all(|(p, _)| library::settled(p));
                if now != told && calm {
                    let dirs = dirs.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    send(Event::Scanned(library::scan(&dirs)));
                    told = now.clone();
                }
                last = now;
            }
        });
    }

    fn rescan(&self) {
        let dirs: Vec<PathBuf> = [self.cfg.games_dir(&self.dir)].into_iter().chain(self.cfg.game_dirs.clone()).collect();
        *self.dirs.lock().unwrap_or_else(|e| e.into_inner()) = dirs.clone();
        self.background(async move { tokio::task::spawn_blocking(move || Event::Scanned(library::scan(&dirs))).await.ok() });
    }

    fn measure(&self) {
        let (games, data, dirs) = (self.games.clone(), self.cfg.games_dir(&self.dir), self.cfg.game_dirs.clone());
        self.background(async move {
            let work = move || {
                let homes: Vec<PathBuf> = ENGINES.iter().map(Engine::home).chain(places::targets()).collect();
                let disks = storage::disks([&data].into_iter().chain(&dirs).chain(&homes).map(PathBuf::as_path));
                Event::Measured(storage::measure(&games), disks)
            };
            tokio::task::spawn_blocking(work).await.ok()
        });
    }

    fn free(&mut self, game: &Game) {
        if self.running.as_ref().is_some_and(|r| r.key == game.key) {
            return self.toast(tr!("Ferme d'abord le jeu"));
        }
        if self.moving_files() {
            return;
        }
        if self.freeing.is_some() {
            return self.toast(tr!("Une suppression est déjà en cours"));
        }
        #[cfg(not(target_os = "android"))]
        self.never_build(&game.key);
        self.freeing = Some(game.key.clone());
        let game = game.clone();
        self.background(async move {
            let key = game.key.clone();
            let work = move || match storage::free(&game) {
                Ok(()) => Ok(tr!("{0} sera recompilé au prochain lancement", game.title)),
                Err(e) => Err(tr!("{0} : suppression impossible, le jeu est peut-être ouvert ({1})", game.title, e)),
            };
            Some(Event::Freed { key, done: tokio::task::spawn_blocking(work).await.ok()? })
        });
    }

    /// Fait prendre moins de place à tous les jeux, un par un.
    fn squeeze(&mut self) {
        if self.moving_files() || self.squeezing.is_some() {
            return;
        }
        if self.packing.is_some() {
            return self.toast(tr!("Attends la fin de l'opération en cours"));
        }
        if self.running.is_some() {
            return self.toast(tr!("Ferme d'abord le jeu"));
        }
        let games: Vec<Game> = self.games.iter().filter(|g| !g.engine.is_steam()).cloned().collect();
        self.squeezing = Some((0, games.len()));
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.background(async move {
            let work = move || {
                let (mut won, mut failed) = (0, None);
                for (i, game) in games.iter().enumerate() {
                    match storage::squeeze(game) {
                        Ok(bytes) => won += bytes,
                        Err(e) => failed = Some(format!("{} : {e}", game.title)),
                    }
                    let _ = tx.send(Event::Squeezing(i + 1, games.len()));
                    ctx.request_repaint();
                }
                Event::Squeezed(won, failed)
            };
            tokio::task::spawn_blocking(work).await.ok()
        });
    }

    /// Archive ce jeu, ou le restaure s'il l'est déjà.
    fn pack(&mut self, game: &Game, auto: bool) {
        if self.moving_files() {
            return;
        }
        if self.running.is_some() {
            return self.toast(tr!("Ferme d'abord le jeu"));
        }
        if self.packing.is_some() || self.squeezing.is_some() || self.busy() {
            return self.toast(tr!("Attends la fin de l'opération en cours"));
        }
        #[cfg(not(target_os = "android"))]
        self.stop_building();
        let (wanted, game, games, send) = (Arc::new(()), game.clone(), self.games.clone(), self.remote());
        let held = Arc::downgrade(&wanted);
        let label = if game.packed { tr!("Restauration") } else { tr!("Archivage") };
        self.packing = Some(Packing { key: game.key.clone(), progress: Progress { label: label.into(), ..Progress::default() }, auto, _wanted: wanted });
        self.background(async move {
            let work = move || {
                let before = storage::weigh(&game.rom);
                let what = if game.packed { archive::RESTORE } else { archive::ARCHIVE };
                let done = archive::run(what, &game.rom, &held, |p| send(Event::Packing(p)))?;
                if !game.packed && done.is_ok() {
                    archive::drop_discs(&game, &games);
                }
                let said = || if game.packed { tr!("{0} est restauré", game.title) } else { tr!("{0} est archivé : {1} de gagnés", game.title, storage::size(before.saturating_sub(storage::weigh(&archive::place(&archive::plain(&game)))))) };
                Some(Event::Packed { done: done.map(|()| said()).map_err(|e| format!("{} : {e}", game.title)), packed: !game.packed, key: game.key })
            };
            tokio::task::spawn_blocking(work).await.ok()?
        });
    }

    /// Restaure le jeu qu'on lance ; il s'ouvre ensuite.
    fn unpack_and_play(&mut self, game: &Game) {
        let (wanted, game, send) = (Arc::new(()), game.clone(), self.remote());
        let held = Arc::downgrade(&wanted);
        let progress = Progress { label: tr!("Restauration").into(), ..Progress::default() };
        self.running = Some(Running { key: game.key.clone(), title: game.title.clone(), engine: game.engine.id, pid: 0, progress, stopped: None, since: Instant::now(), _wanted: wanted });
        self.background(async move {
            let work = move || Some(Event::Unpacked { done: archive::run(archive::RESTORE, &game.rom, &held, |p| send(Event::Progress(p)))?, key: game.key });
            tokio::task::spawn_blocking(work).await.ok()?
        });
    }

    /// Sans attendre que ses dossiers soient relus.
    fn note_packed(&mut self, key: &str, packed: bool) {
        let before = self.games.clone();
        Arc::make_mut(&mut self.games).iter_mut().filter(|g| g.key == key).for_each(|g| {
            // D'un .zip, c'est le jeu qui a été gardé.
            (g.packed, g.rom) = (packed, archive::plain(g));
            g.inner.clear();
        });
        library::keep_list(&self.dir, &self.games);
        self.clock = None;
        self.refresh_music(&before);
        self.measure();
        #[cfg(not(target_os = "android"))]
        self.plan_builds();
    }

    fn go_online(&mut self) {
        let _guard = self.rt.enter();
        if self.cfg.online {
            self.social.connect(self.cfg.relays);
        } else {
            self.social.disconnect();
        }
    }

    fn tell_friends(&self) {
        let mut status = Status { mii: self.mii.as_ref().map(mii::Mii::look), frame: self.cfg.pass.frame, title: self.cfg.pass.title, hat: self.cfg.pass.hat, badge: self.cfg.pass.badge, color: self.cfg.pass.color, effect: self.cfg.pass.effect, door: 1 + self.cfg.door as u8, ..Status::default() };
        if self.cfg.share {
            status.playing = self.running.as_ref().filter(|r| r.progress.playing).map(|r| r.title.clone());
            let mut played: Vec<_> = self.games.iter().filter_map(|g| Some((g, self.cfg.stats.get(&g.key).filter(|s| s.last > 0)?))).collect();
            played.sort_by_key(|(_, s)| std::cmp::Reverse(s.last));
            status.games = played.into_iter().map(|(g, s)| Played { title: g.title.clone(), secs: s.secs, done: s.done, total: s.total }).collect();
        }
        let trophies: &[profile::Trophy] = if self.cfg.share { &self.cfg.retro.trophies } else { &[] };
        self.social.set_me(&self.cfg.name, status, trophies);
    }

    /// Peu d'animations et peu de mémoire : choisi dans les Réglages, ou d'office sur un petit PC.
    fn light(&self) -> bool {
        self.cfg.light.unwrap_or_else(|| cfg!(not(target_os = "android")) && library::modest())
    }

    /// Les jaquettes qu'on ne voit plus libèrent la mémoire ; le disque les garde.
    fn forget_covers(&mut self) {
        let most = if self.light() { 40 << 20 } else { 128 << 20 };
        // Quatre octets par point, et un tiers de plus pour les versions réduites.
        let weight = |c: &Cover| c.tex.resolution().iter().product::<usize>() * 16 / 3;
        let mut old: Vec<(Instant, String, usize)> = self.covers.iter().filter_map(|(k, c)| Some((*self.cover_uses.get(k)?, k.clone(), weight(c.as_ref()?)))).collect();
        let mut extra = old.iter().map(|o| o.2).sum::<usize>();
        if extra <= most {
            return;
        }
        extra -= most / 4 * 3;
        old.sort();
        let walls: Vec<_> = self.wall.iter().chain(&self.next_wall).filter_map(|w| w.blur).collect();
        for (at, key, bytes) in old {
            if extra == 0 {
                break;
            }
            extra = extra.saturating_sub(bytes);
            let on_wall = self.covers[&key].as_ref().is_some_and(|c| walls.contains(&c.blur.id()));
            if at.elapsed() > Duration::from_secs(3) && !on_wall {
                self.covers.remove(&key);
                self.covers.remove(&format!("logo:{key}"));
                self.cover_uses.remove(&key);
            }
        }
    }

    fn want_cover(&mut self, game: &Game) {
        match self.cover_uses.get_mut(&game.key) {
            Some(at) => *at = Instant::now(),
            None => drop(self.cover_uses.insert(game.key.clone(), Instant::now())),
        }
        if !self.covers.contains_key(&game.key) {
            let urls = self.cfg.boxes.get(&game.key).map_or_else(|| covers::urls(game), |own| vec![own.clone()]);
            self.want_picture(game.key.clone(), urls, Some(game.clone()));
        }
    }

    fn want_disc(&mut self, game: &Game) {
        let (key, urls) = (format!("disque:{}", game.key), covers::disc_urls(game));
        if !urls.is_empty() && !self.covers.contains_key(&key) {
            self.want_picture(key, urls, None);
        }
    }

    fn want_logo(&mut self, game: &Game) {
        let key = format!("logo:{}", game.key);
        if !self.covers.contains_key(&key) {
            self.want_picture(key, covers::logo_urls(game), None);
        }
    }

    /// Ce qui est imprimé sur les côtés d'une boîte en carton : la couleur du jeu et son logo.
    fn sides(&self, game: &Game, color: Color32) -> ui::Sides {
        let logo = self.covers.get(&format!("logo:{}", game.key)).and_then(Option::as_ref);
        ui::Sides { color, logo: logo.map(|c| (c.tex.id(), c.tex.resolution_vec2())) }
    }

    fn want_about(&mut self, mod_id: &str) {
        if !self.about.contains_key(mod_id) && self.cfg.fetch_covers {
            self.about.insert(mod_id.into(), Default::default());
            let (http, id, slots, cache) = (self.http.clone(), mod_id.to_string(), self.slots.clone(), self.dir.join("images"));
            self.background(async move {
                Some(match mods::about(&http, &id, &cache, &slots).await {
                    Some(about) => Event::About { id, about },
                    None => forget(id).await,
                })
            });
        }
    }

    /// `game` : celui dont la bannière, l'icône ou une image rangée à côté fera la jaquette s'il n'y en a pas en ligne.
    fn want_picture(&mut self, key: String, urls: Vec<String>, game: Option<Game>) {
        self.fetch_picture(key, urls, game, true);
    }

    /// `queued` faux : la demande passe devant les autres (voir `covers::load`).
    pub fn fetch_picture(&mut self, key: String, urls: Vec<String>, game: Option<Game>, queued: bool) {
        self.covers.insert(key.clone(), None);
        let (http, cache, online) = (self.http.clone(), self.dir.join("images"), self.cfg.fetch_covers);
        let queue = queued.then(|| self.slots.clone());
        self.background(async move {
            let found = covers::load(http, urls, cache.clone(), online, queue).await;
            if let (Ok(None), Some(game)) = (&found, game) {
                #[cfg(not(target_os = "android"))]
                if game.engine.id == "ctrnative"
                    && let Some(shot) = photographed(key.clone(), game.rom.clone(), cache).await
                {
                    return Some(shot);
                }
                return Some(Event::Cover(key, tokio::task::spawn_blocking(move || covers::stand_in(&game)).await.ok()??));
            }
            match found {
                Ok(art) => Some(Event::Cover(key, art?)),
                Err(covers::Offline) => Some(forget(key).await),
            }
        });
    }

    /// Une bannière par image au plus : la photographier prend quelques centièmes de seconde.
    #[cfg(not(target_os = "android"))]
    fn develop(&mut self) {
        let (Some(camera), Some((key, banner, file))) = (&mut self.camera, self.shots.pop()) else { return };
        let shot = camera.shoot(banner);
        self.background(async move {
            let work = move || {
                let face = covers::dress(&shot, None);
                let mut png = vec![];
                face.write_to(&mut std::io::Cursor::new(&mut png), ::image::ImageFormat::Png).ok()?;
                let _ = std::fs::create_dir_all(file.parent()?).and_then(|()| library::write_atomic(&file, &png));
                covers::prepare(&face.into())
            };
            Some(Event::Cover(key, tokio::task::spawn_blocking(work).await.ok()??))
        });
    }

    fn want_release(&mut self, engine: &'static Engine) {
        if cfg!(target_os = "android") {
            return; // livré dans le même APK, outils compris
        }
        self.background(async move { tokio::task::spawn_blocking(move || Event::Missing(engine.id, engine.missing_tools())).await.ok() });
        if matches!(self.releases.get(engine.id), None | Some(Some(Err(_)))) {
            self.releases.insert(engine.id, None);
            let http = self.http.clone();
            self.background(async move { Some(Event::Release(engine.id, engines::latest_engine(&http, engine.repo).await)) });
        }
    }

    /// Decompii reste ouvert des jours près de l'horloge : il regarde toutes les six heures, pas seulement au démarrage.
    fn follow_updates(&self) {
        if cfg!(debug_assertions) {
            return; // un programme en cours d'écriture ne se remplace pas
        }
        #[cfg(target_os = "android")]
        updating::clean_apk(&self.dir);
        let (http, dir, send, install_it, look) = (self.http.clone(), self.dir.clone(), self.remote(), self.install_it.clone(), self.look.clone());
        self.rt.spawn(async move {
            // Trente secondes sans planter : la nouvelle version est bonne (voir `updating::roll_back`).
            tokio::time::sleep(Duration::from_secs(30)).await;
            updating::clean();
            let (mut done, mut failed) = (false, false);
            loop {
                // Une fois installée, elle attend le redémarrage : seuls les moteurs sont encore suivis.
                if !done {
                    let state = updating::update(&http, &dir, install_it.load(std::sync::atomic::Ordering::Relaxed)).await;
                    done = matches!(state, updating::State::Ready(_));
                    failed = matches!(state, updating::State::Failed(_));
                    send(Event::Updated(state));
                }
                // GitHub injoignable ou limite atteinte : une heure suffit.
                let _ = tokio::time::timeout(Duration::from_secs(if failed { 3600 } else { 6 * 3600 }), look.notified()).await;
                send(Event::Look);
            }
        });
    }

    /// Installe la nouvelle version de Decompii, demandée par le joueur ou parce qu'il vient de tout rendre automatique.
    pub fn update_now(&mut self) {
        self.install_it.store(true, std::sync::atomic::Ordering::Relaxed);
        self.update = updating::State::Looking;
        self.look.notify_one();
    }

    pub fn toggle_auto_update(&mut self) {
        self.cfg.auto_update ^= true;
        self.install_it.store(self.cfg.auto_update, std::sync::atomic::Ordering::Relaxed);
        if self.cfg.auto_update && matches!(self.update, updating::State::Available(_)) {
            self.update_now();
        }
        self.save();
    }

    /// Les moteurs aussi se mettent à jour seuls, un à la fois, et jamais pendant une partie.
    #[cfg(not(target_os = "android"))]
    fn update_engines(&mut self) {
        if !self.cfg.auto_update || self.running.is_some() || self.opening.is_some() || !self.installs.is_empty() || self.busy() || self.quit {
            return;
        }
        let next = ENGINES.iter().find_map(|e| Some((e, self.update_of(e)?.clone())).filter(|(_, rel)| !self.tried.contains(&(e.id, rel.tag.clone()))));
        if let Some((engine, release)) = next {
            self.tried.insert((engine.id, release.tag.clone()));
            self.install(engine, release);
        }
    }

    #[cfg(not(target_os = "android"))]
    fn restart(&mut self) {
        if self.running.is_some() {
            return self.toast(tr!("Ferme d'abord le jeu en cours"));
        }
        self.restart = true;
        self.leave();
    }

    /// La nouvelle version de Decompii est là : on y passe.
    pub fn finish_update(&mut self) {
        #[cfg(target_os = "android")]
        if let Err(e) = updating::install_apk(&self.dir) {
            self.toast(e);
        }
        #[cfg(not(target_os = "android"))]
        self.restart();
    }

    /// Le bouton qui le propose, en haut de tous les écrans ; jamais pendant une partie.
    fn update_button(&self, screen: Rect) -> Option<Rect> {
        let ready = matches!(self.update, updating::State::Ready(_)) && self.running.is_none();
        // À droite des amis, dont la plaque s'allonge jusque-là.
        ready.then(|| Rect::from_min_size(pos2(screen.left() + 266.0, screen.top() + 20.0), vec2(142.0, 44.0)))
    }

    /// La version publiée, si elle remplace celle que Decompii a installée.
    fn update_of(&self, engine: &Engine) -> Option<&Release> {
        let release = self.releases.get(engine.id)?.as_ref()?.as_ref().ok()?;
        self.cfg.engines.get(engine.id).is_some_and(|i| release.replaces(i)).then_some(release)
    }

    fn install(&mut self, engine: &'static Engine, release: Release) {
        if self.running.as_ref().is_some_and(|r| r.engine == engine.id) {
            return self.toast(tr!("Ferme d'abord le jeu en cours"));
        }
        if self.installs.insert(engine.id, 0.0).is_some() {
            return;
        }
        // Première installation : où sont les jeux de cette console, si aucun n'est encore trouvé.
        #[cfg(not(target_os = "android"))]
        if !self.cfg.engines.contains_key(engine.id) && !self.games.iter().any(|g| g.engine.id == engine.id) {
            self.pick(Pick::Games(engine.console));
        }
        #[cfg(not(target_os = "android"))]
        self.stop_building();
        let (http, root, tx, ctx, dir) = (self.http.clone(), self.dir.join("moteurs"), self.tx.clone(), self.ctx.clone(), self.dir.clone());
        self.background(async move {
            // Une nouvelle version du moteur pourrait mal relire les sauvegardes : une copie d'abord.
            let why = format!("avant-{}-{}", engine.id, release.tag);
            if let Ok(Err(e)) = tokio::task::spawn_blocking(move || saves::backup_all(&dir, &why)).await {
                return Some(Event::Installed(engine.id, Err(tr!("sauvegardes non copiées, mise à jour annulée : {0}", e))));
            }
            let progress = move |p| {
                let _ = tx.send(Event::Downloaded(engine.id, p));
                ctx.request_repaint();
            };
            Some(Event::Installed(engine.id, engines::install(&http, engine, &release, &root, progress).await))
        });
    }

    /// Sans chemin : demande où ranger la copie (Android le demande après l'avoir faite).
    pub fn export_saves(&mut self, to: Option<PathBuf>) {
        #[cfg(not(target_os = "android"))]
        let Some(to) = to else { return self.pick(Pick::SavesOut) };
        let dir = self.dir.clone();
        self.background(async move {
            let work = move || -> Result<String, String> {
                let copied = saves::backup(&dir, "export").map_err(|e| e.to_string())?.ok_or_else(|| tr!("aucune sauvegarde à copier").to_string())?;
                let (archive, gap) = (&copied.archive, copied.gap().map(|g| format!(" ({g})")).unwrap_or_default());
                #[cfg(target_os = "android")]
                {
                    let _ = to;
                    android::call("exporter", &[&archive.to_string_lossy()]);
                    Ok(tr!("Choisis où ranger la copie").to_string() + &gap)
                }
                #[cfg(not(target_os = "android"))]
                std::fs::copy(archive, &to).map(|_| tr!("Sauvegardes copiées dans {0}", to.display()) + &gap).map_err(|e| e.to_string())
            };
            Some(Event::Saves(tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(e.to_string()))))
        });
    }

    fn import_saves(&mut self, from: PathBuf) {
        if self.running.is_some() {
            return self.toast(tr!("Ferme d'abord le jeu en cours"));
        }
        let dir = self.dir.clone();
        self.background(async move {
            let work = move || saves::restore(&dir, &from).map(|n| tr!("{0} fichiers de sauvegarde remis à leur place", n));
            Some(Event::Saves(tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| Err(e.to_string()))))
        });
    }

    fn launch(&mut self, game: &Game) {
        if let Some(r) = &self.running {
            return self.toast(tr!("{0} est déjà en cours", r.title));
        }
        if self.boarding.is_some() {
            return; // il va s'ouvrir
        }
        if self.installs.contains_key(game.engine.id) {
            return self.toast(tr!("{0} est en cours d'installation", game.engine.console));
        }
        if self.moving_files() {
            return;
        }
        // Sur Android, sa cartouche est peut-être en train d'être raccourcie ; sous Windows, elle reste lisible.
        let cutting = cfg!(target_os = "android") && self.squeezing.is_some();
        if cutting || self.freeing.as_ref() == Some(&game.key) || self.modding.as_ref() == Some(&game.key) {
            return self.toast(tr!("Attends la fin de l'opération en cours sur ce jeu"));
        }
        if let Some(dir) = places::lost(game.engine) {
            return self.toast(tr!("Rebranche le disque de {0}", dir.display()));
        }
        if self.packing.as_ref().is_some_and(|p| p.key == game.key) {
            return self.toast(tr!("Attends la fin de l'opération en cours sur ce jeu"));
        }
        self.packing = None; // un archivage gênerait la partie ; il se refait
        self.pause_music();
        #[cfg(not(target_os = "android"))]
        {
            if self.await_build(game) {
                return;
            }
            self.stop_building();
        }
        if game.engine.is_steam() {
            return self.start_steam(game);
        }
        if game.packed {
            return self.unpack_and_play(game);
        }
        self.open_case(game);
        if self.waits(game) {
            self.boarding = Some(game.clone());
            return; // voir draw_opening
        }
        let names = engines::names_of(&self.cfg, game, &self.dir).filter(|(_, dir)| !dir.is_dir() && !game.engine.is_built(game));
        let Some((repo, dir)) = names else { return self.start_game(game) };
        // Sans numéro de processus : rien à tuer, l'arrêt oublie seulement ce lancement.
        let progress = Progress { label: tr!("Noms des fonctions").into(), ..Progress::default() };
        self.running = Some(Running { key: game.key.clone(), title: game.title.clone(), engine: game.engine.id, pid: 0, progress, stopped: None, since: Instant::now(), _wanted: Arc::default() });
        let key = game.key.clone();
        self.background(async move { Some(Event::Named { key, done: tokio::task::spawn_blocking(move || engines::fetch_names(repo, &dir)).await.ok()? }) });
    }

    /// Le journal de la dernière partie d'un jeu, écrasé à chaque lancement.
    fn log_of(&self, key: &str) -> PathBuf {
        let name: String = key.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).take(60).collect();
        self.dir.join("journaux").join(name + ".log")
    }

    fn start_steam(&mut self, game: &Game) {
        #[cfg(not(target_os = "android"))]
        gcpad::release();
        if let Err(e) = steam::start(game) {
            return self.toast(e);
        }
        let (progress, wanted) = (Progress { label: tr!("Steam ouvre le jeu").into(), ..Progress::default() }, Arc::new(()));
        let held = Arc::downgrade(&wanted);
        self.running = Some(Running { key: game.key.clone(), title: game.title.clone(), engine: game.engine.id, pid: 0, progress, stopped: None, since: Instant::now(), _wanted: wanted });
        self.cfg.stats.entry(game.key.clone()).or_default().last = chrono::Utc::now().timestamp();
        self.save();
        self.tell_friends();
        let (game, send) = (game.clone(), self.remote());
        self.background(async move { tokio::task::spawn_blocking(move || steam::follow(&game, &held, |p| send(Event::Progress(p)))).await.ok()? });
    }

    #[cfg(target_os = "android")]
    pub fn start_game(&mut self, game: &Game) {
        match android::play(game) {
            Ok(party) => self.track(party),
            Err(e) => return self.toast(e),
        }
        self.cfg.stats.entry(game.key.clone()).or_default().last = chrono::Utc::now().timestamp();
        self.save();
        self.tell_friends();
    }

    #[cfg(target_os = "android")]
    fn track(&mut self, party: android::Party) {
        let progress = Progress { label: tr!("Démarrage").into(), ..Progress::default() };
        // Numéro 1 : il y a une partie à arrêter ; son vrai processus change quand le moteur passe du menu au jeu.
        self.running = Some(Running { key: party.key.clone(), title: party.title.clone(), engine: ENGINES[0].id, pid: 1, progress, stopped: None, since: Instant::now(), _wanted: Arc::default() });
        let (kept, send) = (self.log_of(&party.key), self.remote());
        self.background(async move { tokio::task::spawn_blocking(move || android::follow(&party, &kept, |p| send(Event::Progress(p)))).await.ok() });
    }

    /// Le menu du moteur : ajouter des jeux, régler l'image, cocher des codes.
    #[cfg(target_os = "android")]
    pub fn open_engine(&mut self) {
        if let Some(r) = &self.running {
            return self.toast(tr!("Ferme d'abord {0}", r.title));
        }
        self.pause_music();
        if android::call("ouvrir", &[]).is_none() {
            self.toast(tr!("Le moteur ne s'ouvre pas"));
        }
    }

    #[cfg(not(target_os = "android"))]
    fn start_game(&mut self, game: &Game) {
        #[cfg(not(target_os = "android"))]
        gcpad::release();
        let log = self.log_of(&game.key);
        let logs = self.dir.join("journaux");
        // La sortie va dans un fichier et non un tube : fermer Decompii ne coupe pas la partie.
        let started = engines::launch_command(&self.cfg, game, &self.dir).and_then(|mut cmd| {
            let out = std::fs::create_dir_all(&logs).and_then(|()| File::create(&log)).map_err(|e| tr!("Journal impossible à créer : {0}", e))?;
            let err = out.try_clone().map_err(|e| e.to_string())?;
            let missing = |e: std::io::Error| if game.engine.is_program() { e.to_string() } else { tr!("Python 3 est introuvable : il fait tourner les outils du moteur").into() };
            cmd.stdin(Stdio::null()).stdout(out).stderr(err).spawn().map_err(missing)
        });
        let child = match started {
            Ok(child) => child,
            Err(e) => return self.toast(e),
        };
        // segamark3native, mk-1601native, gb-recomp, nes-recomp et snes-recomp n'écrivent rien : la partie commence avec eux.
        let progress = Progress { label: tr!("Démarrage").into(), playing: game.engine.by_name(), ..Progress::default() };
        self.running = Some(Running { key: game.key.clone(), title: game.title.clone(), engine: game.engine.id, pid: child.id(), progress: progress.clone(), stopped: None, since: Instant::now(), _wanted: Arc::default() });
        self.cfg.stats.entry(game.key.clone()).or_default().last = chrono::Utc::now().timestamp();
        self.save();
        self.tell_friends();
        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
        self.background(async move {
            let tell = move |p| {
                let _ = tx.send(Event::Progress(p));
                ctx.request_repaint();
            };
            tokio::task::spawn_blocking(move || follow(child, &log, progress, tell)).await.ok()
        });
    }

    /// Arrête le jeu, ou sa préparation et tous les compilateurs qu'elle a lancés. Sans `force`, sa fenêtre est seulement
    /// priée de se fermer : il finit d'écrire sa sauvegarde.
    fn stop(&mut self, force: bool) {
        let Some(r) = &mut self.running else { return };
        if r.pid == 0 {
            let key = self.running.take().map(|r| r.key);
            #[cfg(not(target_os = "android"))]
            if let Some(key) = key.filter(|k| self.build_of(k).is_some()) {
                self.never_build(&key);
            }
            #[cfg(target_os = "android")]
            let _ = key;
            return;
        }
        r.stopped = Some(Instant::now());
        #[cfg(target_os = "android")]
        android::call(if force { "forcer" } else { "arreter" }, &[]);
        #[cfg(not(target_os = "android"))]
        self.kill(force);
    }

    #[cfg(not(target_os = "android"))]
    fn kill(&mut self, force: bool) {
        let Some(pid) = self.running.as_ref().map(|r| r.pid.to_string()) else { return };
        let mut cmd = if cfg!(windows) { engines::quiet("taskkill") } else { engines::quiet("kill") };
        let done = if cfg!(windows) { cmd.args(["/T", "/PID", &pid]).args(force.then_some("/F")) } else { cmd.arg(&pid) }.stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        if let Err(e) = done {
            self.toast(tr!("Arrêt impossible : {0}", e));
        }
    }

    fn toggle_favourite(&mut self, key: &str) {
        if !self.cfg.favourites.remove(key) {
            self.cfg.favourites.insert(key.into());
        }
        self.save();
    }

    /// Le jeu a atteint la partie : il est compilé avec la version actuelle du moteur. Le noter plus tôt ferait croire
    /// à jour un jeu dont la recompilation a été arrêtée.
    fn note_build(&mut self, r: &Running) {
        if r.progress.playing && r.stopped.is_none()
            && let Some(engine) = self.cfg.engines.get(r.engine)
        {
            self.cfg.built.insert(r.key.clone(), engine.version.clone());
            // Rejoué après avoir été supprimé : il suit à nouveau les versions du moteur.
            if self.cfg.prepared.get(&r.key).is_some_and(String::is_empty) {
                self.cfg.prepared.remove(&r.key);
            }
        }
    }

    fn receive(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                #[cfg(not(target_os = "android"))]
                Event::Listed(dir, list) => self.listed(dir, list),
                Event::Picked(what, path) => match what {
                    Pick::Games(_) => self.add_folder(path),
                    Pick::Place(i, _) => self.change_place(i, Some(path)),
                    Pick::Backdrop => self.take_backdrop(path),
                    Pick::PartArt => self.take_part_art(path),
                    Pick::Mii => self.import_mii(&path),
                    Pick::SavesOut => self.export_saves(Some(path)),
                    Pick::SavesIn => self.import_saves(path),
                    Pick::Font => self.take_font(&path),
                    Pick::Song => self.take_song(&path),
                    #[cfg(not(target_os = "android"))]
                    Pick::Program => self.program_chosen(path),
                    #[cfg(not(target_os = "android"))]
                    Pick::HomeOut => self.export_home(Some(path)),
                    Pick::HomeIn => self.import_home(path),
                    Pick::Pack => self.import_pack(path),
                },
                Event::Saves(said) => self.toast(said.unwrap_or_else(|e| tr!("Sauvegardes : {0}", e))),
                Event::Forget(key) => {
                    self.about.remove(&key);
                    if matches!(self.covers.get(&key), Some(None)) {
                        self.covers.remove(&key);
                    }
                }
                Event::Missing(id, tools) => {
                    self.missing.insert(id, tools);
                    #[cfg(not(target_os = "android"))]
                    self.plan_builds();
                }
                #[cfg(not(target_os = "android"))]
                Event::ToBuild(queue) => self.builds_planned(queue),
                Event::ToPack(freed, game) => {
                    if freed {
                        self.measure();
                    }
                    game.iter().for_each(|g| self.archive_idle(g));
                }
                #[cfg(not(target_os = "android"))]
                Event::Building(id, p) => self.building(id, p),
                #[cfg(not(target_os = "android"))]
                Event::Built(id, done) => self.build_ended(id, done),
                Event::Toast(text, from) => {
                    let away = self.hidden || !self.ctx.input(|i| i.focused);
                    // Rien par-dessus une partie en cours ; mais revenu ici, le joueur entend l'annonce.
                    if !(away && self.running.as_ref().is_some_and(|r| r.progress.playing)) {
                        let face = from.filter(|_| away).and_then(|(id, _)| self.face_file(id));
                        if let Some(from) = from
                            && away
                            && let Some(tray) = &self.tray
                        {
                            tray.notify(&text, from, face.as_deref());
                            self.caller = Some(from.0);
                        }
                        self.sound(if from.is_some_and(|(_, why)| why == friends::Why::Trophy) { sounds::Cue::Trophy } else { sounds::Cue::Message });
                    }
                    self.call(text, from);
                }
                Event::Open => self.reveal(),
                #[cfg(not(target_os = "android"))]
                Event::Capture(key) => self.shoot(key),
                #[cfg(not(target_os = "android"))]
                Event::Shot(done) => self.shot(done),
                #[cfg(not(target_os = "android"))]
                Event::Album(shots) => self.album_read(shots),
                #[cfg(not(target_os = "android"))]
                Event::Glance(path, whole, image) => self.glanced(path, whole, image),
                #[cfg(not(target_os = "android"))]
                Event::Under(path, to, bytes) => self.put_under(path, to, bytes),
                #[cfg(not(target_os = "android"))]
                // Pendant le test des boutons, Select + Start le terminent seulement.
                Event::Chord if self.pad.testing => {}
                #[cfg(not(target_os = "android"))]
                Event::Chord => {
                    self.reveal();
                    self.quick_menu = true;
                    self.ux.refocus = None;
                }
                #[cfg(target_os = "android")]
                Event::Language => {
                    self.refresh_fonts();
                    self.rescan();
                }
                Event::Reply(id, words) => self.reply(id, &words),
                Event::Judge(id, yes) => self.judge(id, yes),
                Event::Unshown(text, id) => {
                    if let Some(tray) = &self.tray {
                        tray.balloon(&text);
                        self.caller = Some(id);
                    }
                }
                Event::Answer(who) => {
                    self.reveal();
                    // Le Mii en cours de retouche reste ouvert.
                    if self.atelier.is_none() {
                        self.switch(Tab::Friends);
                        if let Some(id) = who.or(self.caller.take()).filter(|id| self.is_friend(*id)) {
                            self.open_chat(id);
                        }
                    }
                }
                Event::Quit => self.leave(),
                Event::Scanned(games) => {
                    if library::follow_keys(&mut self.cfg, &games) {
                        self.save();
                    }
                    library::keep_list(&self.dir, &games);
                    if self.games.is_empty() && !games.is_empty() {
                        self.arrival = 0.0; // les premiers jeux trouvés
                    }
                    let before = std::mem::replace(&mut self.games, Arc::new(games));
                    if !before.is_empty() {
                        let new: Vec<&Game> = self.games.iter().filter(|g| !g.engine.is_steam() && !before.iter().any(|b| b.key == g.key)).collect();
                        let said = match new[..] {
                            [] => None,
                            [one] => Some(tr!("{0} est dans ta bibliothèque", one.title)),
                            _ => Some(tr!("{0} nouveaux jeux dans ta bibliothèque", new.len())),
                        };
                        said.into_iter().for_each(|s| self.toast(s));
                    }
                    self.refresh_music(&before);
                    self.swap_trial();
                    self.hang_door();
                    self.swap_trial();
                    self.tell_friends();
                    self.refresh_trophies(None);
                    self.measure();
                    #[cfg(not(target_os = "android"))]
                    self.plan_builds();
                }
                Event::Icon(key, image, texts) => {
                    if let Some(texts) = texts {
                        self.gc_texts.insert(key.clone(), texts);
                    }
                    let tex = image.map(|i| self.ctx.load_texture(format!("icône {key}"), i, TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear))));
                    self.icons.insert(key, tex);
                }
                Event::Wide(key, hero, logo) => {
                    let load = |name: &str, i| self.ctx.load_texture(format!("{name}{key}"), i, TextureOptions::LINEAR);
                    let hero = hero.map(|i| load("large:", i));
                    let logo = logo.map(|i| load("logo:", i));
                    // Chacune pèse plusieurs mégaoctets : seules les dernières restent.
                    if self.wides.len() > 8 {
                        self.wides.retain(|k, w| *k == key || w.is_none());
                    }
                    self.wides.insert(key, Some((hero, logo)));
                }
                Event::Cover(key, art) => {
                    // Les anciens visages des amis, relus du disque au besoin.
                    if key.starts_with("mii:") && self.atelier.is_none() && self.covers.keys().filter(|k| k.starts_with("mii:")).count() > 64 {
                        self.covers.retain(|k, _| !k.starts_with("mii:"));
                    }
                    let load = |name: &str, img| self.ctx.load_texture(format!("{name}{key}"), img, TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)));
                    let cover = Cover { tex: load("", art.cover), blur: load("flou:", art.blur), accent: art.accent, frank: art.frank };
                    self.covers.insert(key, Some(cover));
                    self.forget_covers();
                }
                #[cfg(not(target_os = "android"))]
                Event::Shoot(key, banner, file) => self.shots.push((key, banner, file)),
                #[cfg(not(target_os = "android"))]
                Event::Live(key, banner) => {
                    if self.live_wanted.as_deref() == Some(key.as_str())
                        && let Some(live) = &mut self.live
                    {
                        let mut banner = banner;
                        let tune = banner.as_mut().and_then(|b| b.sound.take());
                        live.show(Some(key), banner);
                        // Le jingle, comme sur la Thor : sauf si une musique choisie joue déjà.
                        let quiet = self.now_playing().is_some() && !self.jukebox.menu;
                        if let (Some(tune), true) = (tune, self.cfg.style.sounds && !quiet && self.ctx.input(|i| i.focused)) {
                            let _ = self.speaker.send(sounds::Cue::Tune(std::sync::Arc::new(tune)));
                        }
                    }
                }
                Event::Release(id, result) => {
                    let known = |r: &Option<Result<Release, String>>| r.as_ref().and_then(|r| r.as_ref().ok()).map(|r| r.tag.clone());
                    let before = self.releases.get(id).and_then(known);
                    if result.is_err() && before.is_some() {
                        continue; // réseau coupé : ce qu'on savait reste vrai
                    }
                    self.releases.insert(id, Some(result));
                    let engine = ENGINES.iter().find(|e| e.id == id);
                    if let Some(rel) = engine.and_then(|e| self.update_of(e)).filter(|rel| !self.cfg.auto_update && before.as_ref() != Some(&rel.tag)) {
                        self.toast(tr!("Mise à jour disponible : {0} {1}", engine.map_or(id, |e| e.console), rel.tag));
                    }
                }
                Event::Trophies { linking, asked, found } => self.got_trophies(linking, asked, found),
                Event::Iidb(said) => self.iidb_said(said),
                Event::Feats { user, id, list, won } => self.feats_read(&user, id, list, won),
                Event::Look => {
                    self.tried.clear();
                    for engine in ENGINES.iter().filter(|e| !cfg!(target_os = "android") && self.cfg.engines.contains_key(e.id)) {
                        let http = self.http.clone();
                        self.background(async move { Some(Event::Release(engine.id, engines::latest_engine(&http, engine.repo).await)) });
                    }
                }
                Event::Updated(state) => {
                    self.install_it.store(self.cfg.auto_update, std::sync::atomic::Ordering::Relaxed);
                    if let (updating::State::Available(version), false) = (&state, matches!(self.update, updating::State::Available(_))) {
                        self.toast(tr!("Mise à jour disponible : {0} {1}", "Decompii", version));
                    }
                    if let updating::State::Ready(version) = &state {
                        if cfg!(target_os = "android") {
                            self.toast(tr!("Decompii {0} est téléchargé : il s'installe dès qu'aucun jeu n'est ouvert", version));
                        } else {
                            self.toast(tr!("Decompii {0} est installé : il s'ouvrira au prochain démarrage", version));
                        }
                    }
                    self.update = state;
                }
                Event::Downloaded(id, p) => drop(self.installs.insert(id, p)),
                Event::Installed(id, result) => {
                    self.installs.remove(id);
                    match result {
                        Ok(installed) => {
                            self.toast(tr!("{0} {1} est prêt", id, installed.version));
                            self.cfg.engines.insert(id.into(), installed);
                            self.save();
                            #[cfg(not(target_os = "android"))]
                            self.plan_builds();
                        }
                        Err(e) => self.toast(e),
                    }
                }
                Event::Progress(p) => {
                    let Some(r) = &mut self.running else { continue };
                    let news = p.playing != r.progress.playing || p.achievements != r.progress.achievements;
                    let mut fresh = 0;
                    if let Some((done, total)) = p.achievements {
                        fresh = succes::note(self.cfg.stats.entry(r.key.clone()).or_default(), done, total);
                    }
                    #[cfg(windows)]
                    if p.playing && !r.progress.playing && r.engine == "ctrnative" {
                        let pid = r.pid;
                        std::thread::spawn(move || window::fill_screen(pid));
                    }
                    let ready = (p.playing && !r.progress.playing).then(|| (r.key.clone(), r.engine));
                    r.progress = p;
                    if let Some((key, engine)) = ready {
                        self.note_pace(&key, engine, false);
                    }
                    if fresh > 0 {
                        self.pass_success(fresh);
                    }
                    if news {
                        self.save();
                        self.tell_friends();
                    }
                }
                Event::Named { key, done } => {
                    let Some(r) = self.running.take_if(|r| r.pid == 0 && r.key == key) else { continue };
                    let games = self.games.clone();
                    match (done, games.iter().find(|g| g.key == r.key)) {
                        (Ok(()), Some(game)) => self.start_game(game),
                        (Err(e), _) => self.toast(tr!("{0} : noms des fonctions non téléchargés ({1})", r.title, e)),
                        _ => {}
                    }
                }
                Event::Exited { played, error } => {
                    let Some(r) = self.running.take() else { continue };
                    self.note_build(&r);
                    self.pass_played(&r.key, played.as_secs());
                    self.refresh_trophies(Some(r.engine));
                    self.cfg.stats.entry(r.key).or_default().secs += played.as_secs();
                    if let Some(e) = error.filter(|_| r.stopped.is_none()) {
                        self.toast(if r.engine == STEAM.id { format!("{} : {e}", r.title) } else { tr!("{0} s'est arrêté : {1}\nSon journal s'ouvre depuis sa fiche.", r.title, e) });
                    }
                    if let Some(game) = self.games.iter().find(|g| Some(&g.key) == self.sheet.as_ref()) {
                        self.built = game.engine.is_built(game); // une préparation arrêtée n'a rien fini
                    }
                    self.save();
                    self.tell_friends();
                }
                Event::MenuSongs(albums) => self.menu_songs_found(albums),
                Event::ModsFound { key, page, found } => self.mods_found(&key, page, found),
                Event::About { id, about } => {
                    if let Some([small, _]) = about.images.first() {
                        self.want_picture(format!("mod:{id}"), vec![small.clone()], None);
                    }
                    self.about.insert(id, about);
                }
                Event::GameTheme(theme, picture) => self.wear_picture(*theme, Some(picture)),
                Event::Backdrop(chosen, image) => self.backdrop_ready(chosen, image),
                Event::PartArt(part, image) => self.part_art_ready(part, image),
                Event::Art(home, n, frames) => self.art_ready(home, n, frames),
                Event::Box(key, file) => self.box_ready(&key, file),
                Event::Visited(id, got) => self.visited(id, got),
                Event::OpenDoor(id) => self.open_door(id),
                Event::HomeRead(id, kept) => self.home_read(id, kept),
                Event::Pack(got) => self.pack_read(got),
                Event::CaseImage(key, image) => self.case_image_ready(&key, image),
                Event::Traced(canvas) => self.traced(canvas),
                Event::Home(said) => self.toast(said.unwrap_or_else(|e| tr!("Accueil non enregistré : {0}", e))),
                Event::Albums(albums, done) => self.music_found(albums, done),
                Event::BootSong(short, place, sound) => self.boot_song_cut(short, place, sound),
                Event::Party(clips) => self.party.clips = clips,
                Event::Decoded(place, sound) => self.decoded(place, sound),
                Event::ModsMine { key, mine } => self.my_mods(&key, mine),
                Event::ModDone { key, id, done, mine } => {
                    self.modding = None;
                    self.mod_done(&key, &id, done, mine);
                    self.measure();
                }
                Event::Moving(i, share) => self.moving = Some((i, share)),
                Event::Moved(done) => {
                    self.moving = None;
                    self.toast(done.unwrap_or_else(|e| e));
                    self.measure();
                }
                Event::Measured(usage, disks) => (self.usage, self.disks) = (Some(usage), disks),
                Event::Packing(p) => {
                    if let Some(now) = &mut self.packing {
                        now.progress = p;
                    }
                }
                Event::Packed { key, packed, done } => {
                    let auto = self.packing.take_if(|p| p.key == key).is_some_and(|p| p.auto);
                    // « Annuler » disparaît avec le travail : le curseur reste sur le jeu.
                    if self.ctx.memory(|m| m.has_focus(Id::unique(("place", "arrêter", &key)))) {
                        self.ux.refocus = Some(Id::unique(("place", "fiche", &key)));
                    }
                    if done.is_ok() {
                        self.note_packed(&key, packed);
                    } else if auto {
                        self.keep_whole(&key);
                    }
                    if !auto {
                        self.toast(done.unwrap_or_else(|e| e));
                    }
                }
                Event::Unpacked { key, done } => {
                    if done.is_ok() {
                        self.note_packed(&key, false);
                    }
                    let Some(r) = self.running.take_if(|r| r.pid == 0 && r.key == key) else { continue };
                    let games = self.games.clone();
                    match (done, games.iter().find(|g| g.key == key)) {
                        (Ok(()), Some(game)) => self.launch(game),
                        (Err(e), _) => self.toast(format!("{} : {e}", r.title)),
                        _ => {}
                    }
                }
                Event::Squeezing(done, all) => self.squeezing = Some((done, all)),
                Event::Squeezed(won, failed) => {
                    self.squeezing = None;
                    let failed = failed.map(|e| self.toast(e)).is_some();
                    if won > 0 || !failed {
                        self.toast(if won > 0 { tr!("{0} gagnés, tes jeux sont intacts", storage::size(won)) } else { tr!("Rien à gagner de plus : tes jeux prennent déjà le moins de place possible").into() });
                    }
                    self.measure();
                }
                Event::Freed { key, done } => {
                    self.freeing = None;
                    self.cfg.built.remove(&key);
                    self.save();
                    self.toast(done.unwrap_or_else(|e| e));
                    self.measure();
                }
            }
        }
    }

    fn switch(&mut self, tab: Tab) {
        // Une annonce mène ailleurs pendant une visite : on rentre d'abord chez soi.
        if tab != Tab::Home && self.visiting() {
            self.drop_trial();
        }
        if self.arranging.take().is_some() {
            self.save();
        }
        let (on_dock, from) = (tabs().iter().any(|t| self.ux.last == Some(dock_id(t.0))), self.tab);
        (self.tab, self.console, self.sheet, self.mods) = (tab, None, None, None);
        (self.confirm, self.chat, self.styling, self.placing, self.reading, self.mapping) = (None, None, false, false, false, false);
        (self.home_editing, self.displaying) = (None, false);
        self.profile = None;
        self.feats.page = None;
        self.pad.testing = false;
        self.pad.waiting = None;
        if tab != Tab::Games {
            self.search.clear();
        }
        if tab == Tab::Settings {
            self.enter_drawer(self.drawer);
        }
        if tab == Tab::Music {
            self.find_music();
        }
        // Le jeu dont la bannière est restée en haut retrouve le curseur.
        self.ux.refocus = self.star_tile().filter(|_| self.dual && tab == Tab::Games);
        // Parti de la barre du bas, le curseur y reste. À deux écrans, il monte dans le menu ouvert, puis revient à sa case.
        let above = |tab| self.dual && !matches!(tab, Tab::Home | Tab::Games);
        if above(tab) {
            self.docked |= on_dock && self.pad.used;
        } else if above(from) {
            self.ux.refocus = std::mem::take(&mut self.docked).then(|| dock_id(from)).or(self.ux.refocus);
        } else if on_dock {
            self.ux.refocus = Some(dock_id(tab));
        }
        // La tuile d'un jeu a le même nom dans Musique et dans Jeux : sans cet oubli, la vue ne la rejoindrait pas.
        (self.ux.last, self.ux.joined) = (None, None);
        // Sans focus, le premier élément du nouvel écran le reçoit.
        self.ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
    }

    /// Les Réglages, ouverts à cette rubrique ; `on` : où poser le curseur.
    pub fn open_drawer(&mut self, drawer: usize, on: Option<Id>) {
        self.drawer = drawer;
        self.switch(Tab::Settings);
        self.ux.refocus = on.or(self.ux.refocus);
    }

    /// Une rubrique des Réglages s'ouvre : ce qu'elle montre est relu.
    fn enter_drawer(&mut self, drawer: usize) {
        self.drawer = drawer;
        match drawer {
            screens::ENGINES_DRAWER => ENGINES.iter().for_each(|e| self.want_release(e)),
            // Passer dessus avec les flèches ne remesure pas tous les disques à chaque fois.
            screens::STORAGE_DRAWER if self.measured.is_none_or(|at| at.elapsed() > Duration::from_secs(30)) => {
                self.measured = Some(Instant::now());
                self.measure();
            }
            _ => {}
        }
    }

    #[cfg(target_os = "android")]
    fn close_quick(&mut self) -> bool {
        false
    }

    #[cfg(target_os = "android")]
    fn album_keys(&mut self, _back: bool, _turn: i32) {}

    /// Un jeu reste sélectionné un instant : ses fichiers sont lus d'avance, et le disque n'aura plus à les chercher au lancement.
    fn warm_focused(&mut self) {
        let focus = self.ux.last;
        if focus != self.warming.0 {
            self.warming = (focus, Instant::now());
            return;
        }
        if focus.is_none() || self.running.is_some() || self.warming.1.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.warming.0 = None; // une fois par arrêt sur la tuile
        let Some(game) = self.games.iter().find(|g| focus == Some(Id::unique(("jeu", &g.key)))).cloned() else { return };
        if game.engine.is_steam() || !self.warmed.insert(game.key.clone()) {
            return;
        }
        self.rt.spawn_blocking(move || engines::warm(&game));
    }

    fn star_tile(&self) -> Option<Id> {
        #[cfg(target_os = "android")]
        return self.star.as_ref().filter(|key| self.games.iter().any(|g| g.key == **key)).map(|key| Id::unique(("jeu", key)));
        #[cfg(not(target_os = "android"))]
        None
    }

    fn back(&mut self) {
        if let Some(key) = self.sheet.take() {
            self.ux.refocus = self.opened_from.take().or(Some(Id::unique(("jeu", &key))));
        } else if self.close_pull() || self.close_mod() {
        } else if let Some(page) = self.mods.take() {
            if self.tab == Tab::Games {
                self.open_sheet(&page.game);
            } else {
                self.ux.refocus = Some(if self.tab == Tab::Settings { Id::unique(("place", "mods", &page.game.key)) } else { Id::unique(("jeu", &page.game.key)) });
            }
        } else if self.close_home_edit() || self.close_folder() || std::mem::take(&mut self.pad.testing) || self.close_album() || self.close_feats() || self.close_chat() || self.close_profile() || self.close_style() || self.close_places() || self.close_news() || self.close_notes() {
        } else if self.tab == Tab::Games && !self.search.is_empty() {
            self.search.clear();
        } else if let Some(console) = self.console.take() {
            self.ux.refocus = Some(Id::unique(("console", console.id)));
        } else if self.tab != Tab::Home {
            self.switch(Tab::Home);
        } else {
            self.ux.refocus = self.ux.last;
        }
    }

    /// Un travail sur les fichiers du joueur, à finir avant de quitter.
    fn busy(&self) -> bool {
        self.moving.is_some() || self.modding.is_some() || self.freeing.is_some()
    }

    /// Decompii peut rester près de l'horloge, fenêtre fermée.
    fn stays(&self) -> bool {
        self.tray.as_ref().is_some_and(tray::Tray::stays)
    }

    fn album_open(&self) -> bool {
        #[cfg(not(target_os = "android"))]
        return self.captures.is_some();
        #[cfg(target_os = "android")]
        false
    }

    /// L'album est affiché, et non une feuille dessinée depuis lui.
    fn album_on_top(&self) -> bool {
        #[cfg(not(target_os = "android"))]
        return self.captures.as_ref().is_some_and(|a| a.pick || self.drawing.is_none());
        #[cfg(target_os = "android")]
        false
    }

    /// L'écran d'installation est-il ouvert ?
    fn setup_open(&self) -> bool {
        #[cfg(not(target_os = "android"))]
        return self.setup.is_some();
        #[cfg(target_os = "android")]
        false
    }

    fn leave(&mut self) {
        self.quit = true;
        if let Some(r) = self.running.take_if(|r| r.progress.playing) {
            self.note_build(&r);
            self.save();
            self.running = Some(r);
        }
        #[cfg(target_os = "android")]
        android::call("quitter", &[]);
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn reveal(&mut self) {
        self.rescan(); // un jeu a pu être installé, dans Steam ou dans un dossier
        // Rouvrir pendant qu'il finit un travail, c'est changer d'avis.
        (self.hidden, self.quit, self.restart) = (false, false, false);
        #[cfg(not(target_os = "android"))]
        {
            self.power = None;
        }
        for command in [egui::ViewportCommand::Visible(true), egui::ViewportCommand::Minimized(false), egui::ViewportCommand::Focus] {
            self.ctx.send_viewport_cmd(command);
        }
    }

    /// Fermer la fenêtre la cache ; amis, musique et temps de jeu continuent.
    fn hide(&mut self) {
        (self.hidden, self.leaving) = (true, false);
        self.social.read(None);
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn ask_to_leave(&mut self, ctx: &Context) {
        // Le menu de la console ne se ferme pas : il cède la place à celui d'Android.
        #[cfg(target_os = "android")]
        if self.leaving && android::is_menu() && android::call("autres", &[]).is_some_and(|a| !a.is_empty()) {
            self.leaving = false;
        }
        if !self.leaving {
            return;
        }
        (self.ux.first, self.ux.last) = (None, None);
        // Une appli Android n'a pas le droit d'éteindre la console.
        let low = if cfg!(target_os = "android") { 0.0 } else { 58.0 };
        let beside = ui::popup(ctx, "quitter ?", vec2(600.0, 236.0 + low), 150, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().clone());
            self.ux.shadow(&p, rect, 30.0, 24);
            ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
            let title = ui::text(&p, rect.min + vec2(32.0, 28.0), Align2::LEFT_TOP, tr!("Quitter Decompii ?"), 26.0, true, pal.text, 536.0);
            let words = match &self.running {
                _ if self.busy() => tr!("Decompii finira d'abord ce qu'il fait sur tes fichiers, puis se fermera.").into(),
                Some(r) if r.progress.playing => tr!("{0} reste ouvert, mais son temps de jeu ne sera plus compté.", r.title),
                // Sans numéro, c'est Decompii qui le prépare : quitter l'arrête.
                Some(r) if r.pid != 0 => tr!("La préparation de {0} continuera sans être suivie.", r.title),
                _ if cfg!(target_os = "android") => tr!("Tes amis te verront hors ligne.").into(),
                _ => tr!("Tes amis te verront hors ligne. En arrière-plan, Decompii reste en bas à droite, près de l'horloge.").into(),
            };
            self.ux.spoken = tr!("Quitter Decompii ? {0}", words);
            ui::paragraph(&p, title.left_bottom() + vec2(0.0, 10.0), &words, 15.0, false, pal.muted, 536.0, 2);
            let slot = |i: f32| Rect::from_min_size(pos2(rect.left() + 32.0 + i * 184.0, rect.bottom() - 74.0 - low), vec2(168.0, 46.0));
            if self.ux.button(ui, slot(0.0), Id::unique("rester"), tr!("Annuler"), ui::Kind::Plain) {
                self.leaving = false;
            }
            if self.stays() && self.ux.button(ui, slot(1.0), Id::unique("arrière-plan"), tr!("En arrière-plan"), ui::Kind::Plain) {
                self.hide();
            }
            if self.ux.button(ui, slot(2.0), Id::unique("quitter"), tr!("Quitter"), ui::Kind::Primary) {
                self.leave();
            }
            #[cfg(not(target_os = "android"))]
            for (i, (what, label)) in [(window::Power::Sleep, tr!("Veille")), (window::Power::Restart, tr!("Redémarrer le PC")), (window::Power::Off, tr!("Éteindre le PC"))].into_iter().enumerate() {
                if self.ux.button(ui, slot(i as f32).translate(vec2(0.0, low)), Id::unique(("quitter pc", i)), label, ui::Kind::Plain) {
                    self.leaving = false;
                    if what != window::Power::Sleep && self.running.as_ref().is_some_and(|r| r.progress.playing) {
                        self.power_asked = Some(what);
                    } else {
                        self.power(what);
                    }
                }
            }
        });
        if beside {
            self.leaving = false;
        } else if self.leaving && !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = self.ux.first;
        }
    }

    /// Decompii finit d'abord ce qu'il fait, comme en quittant. Windows laisse les autres programmes demander d'enregistrer.
    #[cfg(not(target_os = "android"))]
    fn power(&mut self, what: window::Power) {
        if what != window::Power::Sleep {
            self.power = Some(what);
            return self.leave();
        }
        if let Err(e) = window::power(what) {
            self.toast(tr!("Impossible : {0}", e));
        }
    }

    #[cfg(not(target_os = "android"))]
    fn ask_power(&mut self, ctx: &Context) {
        let Some(what) = self.power_asked else { return };
        let game = self.running.as_ref().map_or_else(String::new, |r| r.title.clone());
        let said = tr!("{0} est ouvert : ce que tu n'y as pas sauvegardé sera perdu.", game);
        let title = if what == window::Power::Off { tr!("Éteindre le PC ?") } else { tr!("Redémarrer le PC ?") };
        let Some(yes) = self.question(ctx, (title, &said), true) else { return };
        self.power_asked = None;
        if yes {
            self.power(what);
        }
    }

    /// Le clavier à l'écran et les dossiers, par-dessus tout le reste.
    fn overlays(&mut self, ctx: &Context) {
        #[cfg(not(target_os = "android"))]
        self.ask_power(ctx);
        #[cfg(not(target_os = "android"))]
        self.folders(ctx);
        self.keyboard(ctx);
    }

    fn overlaid(&self) -> bool {
        #[cfg(not(target_os = "android"))]
        if self.browser.is_some() {
            return true;
        }
        self.ux.typing.is_some()
    }

    /// Une seule fois, l'accueil et les nouveautés passés ; ensuite, c'est dans les réglages.
    fn asking(&self) -> bool {
        #[cfg(not(target_os = "android"))]
        let wanted = self.cfg.auto_archive.is_none() && self.cfg.welcomed && self.running.is_none() && !self.quick_menu;
        #[cfg(target_os = "android")]
        let wanted = !self.cfg.menu_asked || self.cfg.auto_archive.is_none() && self.running.is_none();
        wanted && !self.ask_later && !self.setup_open() && self.tour.is_none() && self.atelier.is_none() && self.drawing.is_none() && !self.album_open() && self.sheet.is_none() && !self.notes_open && self.pull.is_none() && self.shown_badge.is_none() && !self.leaving
    }

    /// `careful` : le curseur attend sur « Non », pour qu'un appui de trop n'accepte rien.
    fn question(&mut self, ctx: &Context, (question, note): (&str, &str), careful: bool) -> Option<bool> {
        (self.ux.first, self.ux.last) = (None, None);
        let mut answer = None;
        let beside = ui::popup(ctx, "question", vec2(600.0, 262.0), 150, self.upper, |ui, rect| {
            let (pal, p) = (self.ux.pal, ui.painter().clone());
            self.ux.shadow(&p, rect, 30.0, 24);
            ui::gradient(&p, rect, 30.0, [pal.plate[1], pal.bg[0]]);
            let title = ui::text(&p, rect.min + vec2(32.0, 28.0), Align2::LEFT_TOP, question, 24.0, true, pal.text, 536.0);
            self.ux.spoken = format!("{question} {note}");
            ui::paragraph(&p, title.left_bottom() + vec2(0.0, 10.0), note, 15.0, false, pal.muted, 536.0, 5);
            let slot = |i: f32| Rect::from_min_size(pos2(rect.left() + 32.0 + i * 184.0, rect.bottom() - 66.0), vec2(168.0, 46.0));
            if self.ux.button(ui, slot(0.0), Id::unique("question oui"), tr!("Oui"), ui::Kind::Primary) {
                answer = Some(true);
            }
            if self.ux.button(ui, slot(1.0), Id::unique("question non"), tr!("Non"), ui::Kind::Plain) {
                answer = Some(false);
            }
        });
        if beside {
            answer = answer.or(Some(false));
        }
        if answer.is_none() && !self.ux.aside && self.ux.last.is_none() && self.ux.refocus.is_none() {
            self.ux.refocus = if careful { Some(Id::unique("question non")) } else { self.ux.first };
        }
        answer
    }

    #[cfg(target_os = "android")]
    fn ask_menu(&mut self, ctx: &Context) {
        let said = (tr!("Faire de Decompii le menu de la console ?"), tr!("Il s'ouvrira à l'allumage et avec le bouton Accueil. Son bouton d'arrêt mènera au menu d'Android, avec tes autres applications."));
        let Some(yes) = android::is_menu().then_some(false).or_else(|| self.question(ctx, said, false)) else { return };
        self.cfg.menu_asked = true;
        self.save();
        if yes {
            android::call("devenirMenu", &["demander"]);
        }
    }

    fn ask(&mut self, ctx: &Context) {
        if !self.asking() {
            return;
        }
        #[cfg(target_os = "android")]
        if !self.cfg.menu_asked {
            return self.ask_menu(ctx);
        }
        let said = (tr!("Archiver tout seul les jeux délaissés ?"), tr!("Un jeu pas lancé depuis un mois prendra moins de place. Il reviendra identique quand tu le lanceras, après une courte attente. Tant qu'il est archivé, les autres logiciels ne savent pas lire sa copie. Un .zip laisse la place au jeu qu'il contient. Ce choix se change dans Réglages."));
        if let Some(yes) = self.question(ctx, said, true) {
            self.cfg.auto_archive = Some(yes);
            self.save();
        }
    }

    fn toggle_big(&mut self) {
        self.cfg.big_picture = !self.cfg.big_picture;
        self.save();
        self.switch(Tab::Home);
    }

    fn on_rail(&self) -> bool {
        self.railed() && self.tab == Tab::Home && !self.games.is_empty()
    }

    /// L'accueil montre-t-il les jeux sur une rangée qui défile ?
    fn railed(&self) -> bool {
        self.plan() == Plan::Rail
    }

    /// La disposition de l'accueil en ce moment. Celle en croix se range dans la grille.
    pub fn plan(&self) -> Plan {
        let (style, big) = (&self.cfg.style, self.cfg.big_picture);
        match style.plan {
            _ if big && !style.big_grid => Plan::Rail,
            1 => Plan::Channels,
            2 => Plan::Pages,
            3 if self.arranging.is_some() => Plan::Grid,
            3 => Plan::Cross,
            _ if style.rail => Plan::Rail,
            _ if style.classic && !big => Plan::Sections,
            _ => Plan::Grid,
        }
    }

    /// Une jaquette au hasard en fond, une autre chaque minute.
    fn lucky_wall(&mut self) {
        let minute = chrono::Local::now().timestamp() / 60;
        self.next_wall = None;
        if self.lucky == minute {
            return;
        }
        let loaded: Vec<_> = self.games.iter().filter_map(|g| self.covers.get(&g.key)?.as_ref()).collect();
        if let Some(c) = loaded.get((minute as usize).wrapping_mul(7919) % loaded.len().max(1)) {
            (self.next_wall, self.lucky) = (Some(Wall { blur: Some(c.blur.id()), accent: c.accent }), minute);
        }
    }

    fn shortcuts(&mut self) {
        self.keys.clear();
        if self.overlaid() {
            // Entrée reste : c'est elle qui appuie sur la touche choisie. Les écrans du dessous ne doivent rien voir des autres.
            let keys = &mut self.keys;
            self.ctx.input_mut(|i| i.events.retain(|e| match e {
                egui::Event::Key { key, pressed: true, .. } if *key != Key::Enter => {
                    keys.push(*key);
                    false
                }
                _ => true,
            }));
            if self.keys.contains(&Key::Escape) {
                self.cue = Some(sounds::Cue::Back);
                #[cfg(not(target_os = "android"))]
                if self.ux.typing.is_none() {
                    self.folder_up();
                }
            }
            return;
        }
        if !self.ux.was_editing() && self.tour.is_none() && self.atelier.is_none() && self.drawing.is_none() && !self.album_open() && !self.leaving {
            self.follow_code();
        }
        let pressed = |k| self.ctx.input(|i| i.key_pressed(k));
        // L'annonce qui attend une réponse prend le curseur, où qu'il soit.
        if pressed(Key::T) && !self.ux.was_editing() && self.toasts.iter().any(|n| n.from.is_some()) {
            self.ux.refocus = Some(Id::unique(if self.quick.is_some() { "réponse" } else { "répondre" }));
        }
        if self.spending.is_some() {
            return;
        }
        let (esc, prev, next, full, tidy) = (pressed(Key::Escape), pressed(Key::PageUp), pressed(Key::PageDown), pressed(Key::F11), pressed(Key::R));
        if full && self.atelier.is_none() {
            self.toggle_big();
        }
        if self.full != self.cfg.big_picture {
            self.full = self.cfg.big_picture;
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full));
        }
        if self.ux.was_editing() {
            self.ux.escaped = esc;
            return;
        }
        if esc {
            self.cue = Some(sounds::Cue::Back);
        }
        if esc && self.quick.is_some() {
            self.ux.escaped = true; // à la manette, la réponse en cours n'est pas un champ d'egui
            return;
        }
        #[cfg(not(target_os = "android"))]
        if self.power_asked.is_some() {
            self.power_asked = self.power_asked.filter(|_| !esc);
            return;
        }
        if self.asking() {
            // Retour remet la question au prochain démarrage.
            self.ask_later = esc;
            return;
        }
        // Le menu rapide vient par-dessus tout : retour le ferme d'abord, sans toucher à ce qu'il couvre.
        if esc && self.close_quick() {
        } else if self.links.is_some() {
            if esc {
                self.close_links();
            }
        } else if self.displaying {
            if esc {
                self.close_display();
            }
        } else if self.leaving {
            self.leaving = !esc;
        } else if self.door.is_some() {
            // Pas encore entré : on peut renoncer.
            self.door = self.door.take().filter(|d| !esc || d.open());
        } else if self.setup_open() {
        } else if self.tour.is_some() {
            if esc || prev != next {
                self.turn_tour(next && !esc);
            }
        } else if self.album_on_top() {
            self.album_keys(esc, i32::from(next) - i32::from(prev));
        } else if self.drawing.is_some() {
            if esc {
                self.leave_drawing(false);
            }
        } else if self.atelier.is_some() {
            if esc {
                self.leave_atelier();
            } else if prev != next {
                self.turn_atelier(next);
            }
        } else if self.visiting() && self.tab == Tab::Home {
            if esc && !self.close_folder() {
                self.leave_trial();
            }
        } else if esc && self.trial.is_some() {
            self.leave_trial();
        } else if esc && self.close_home_edit() {
        } else if esc && self.arranging.is_some() {
            self.leave_arranging();
        } else if esc {
            self.back();
        } else if tidy && self.can_arrange() {
            self.toggle_arranging();
        } else if prev != next {
            let tabs = tabs();
            let at = tabs.iter().position(|t| t.0 == self.tab).unwrap_or(0);
            let step = if next { 1 } else { tabs.len() - 1 };
            self.switch(tabs[(at + step) % tabs.len()].0);
        }
    }

    /// Chaque menu a son fond, à la couleur de son icône : la couleur, et son dégradé.
    fn menu_tones(&self) -> (Color32, [Color32; 2]) {
        let (pal, color) = (self.ux.pal, TABS.iter().find(|t| t.0 == self.tab).map_or(self.ux.pal.accent, |t| t.4));
        (color, [pal.bg[0].lerp_to_gamma(color, 0.38), pal.bg[1].lerp_to_gamma(color, 0.12)])
    }

    fn background_wall(&mut self, ui: &Ui, screen: Rect) {
        if self.cfg.style.lucky && self.cfg.style.back == Back::Cover {
            self.lucky_wall();
        }
        if let Some(next) = self.next_wall.take()
            && next != self.wall[1]
        {
            self.wall.swap(0, 1);
            self.wall[1] = next;
            self.fade = 0.0;
        }
        let (dt, time) = ui.input(|i| (i.stable_dt.min(0.05), i.time as f32));
        let time = if self.light() || self.cfg.style.still { 12.0 } else { time }; // un fond qui ne bouge pas
        self.fade = (self.fade + dt * 2.2).min(1.0);
        self.lean(ui, screen);
        let pal = self.ux.pal;
        let p = ui.painter();
        let style = &self.cfg.style;
        // Le carrousel écrit directement sur ce fond : il lui faut plus de contraste.
        let mut veil = if self.on_rail() || self.tab == Tab::Home && self.plan() == Plan::Cross { pal.veil.max(0.72) } else { pal.veil };
        let mut tint = pal.accent;
        // Chaque couche couvre tout l'écran : on ne dessine pas celles qu'une autre cache, une puce intégrée le sentirait.
        match (style.back, &self.backdrop) {
            (Back::Colors, _) if style.scene > 0 => {
                decors::scene(p, screen, time, &pal, style.scene);
                veil = decors::veil(style.scene, self.cfg.dark);
            }
            (Back::Colors, _) => {
                ui::gradient(p, screen, 0.0, [pal.bg[0].lerp_to_gamma(pal.accent, 0.3), pal.bg[1].lerp_to_gamma(pal.second, 0.22)]);
                veil = 0.0;
            }
            // À deux écrans, les jeux restent affichés sous ce fond : le menu a le sien sur l'autre.
            (Back::Cover, _) if !self.dual && !matches!(self.tab, Tab::Home | Tab::Games) => {
                let (color, tones) = self.menu_tones();
                ui::gradient(p, screen, 0.0, tones);
                (veil, tint) = (0.0, color);
            }
            (Back::Picture, Some(image)) => ui::picture(p, screen, 0.0, image.id(), style::fill(image.resolution_vec2(), screen.size()), Color32::WHITE),
            _ => {
                tint = self.wall[0].accent.lerp_to_gamma(self.wall[1].accent, self.fade);
                if self.fade < 1.0 || self.wall[1].blur.is_none() {
                    ui::gradient(p, screen, 0.0, pal.bg);
                }
                for (wall, alpha) in [(&self.wall[0], 1.0 - self.fade), (&self.wall[1], self.fade)] {
                    if let Some(tex) = wall.blur.filter(|_| alpha > 0.0) {
                        ui::picture(p, screen, 0.0, tex, ui::FULL, Color32::WHITE.gamma_multiply(alpha));
                    }
                }
            }
        }
        veil = style.dim(veil);
        if veil > 0.0 {
            p.rect_filled(screen, 0.0, pal.bg[1].gamma_multiply(veil));
        }
        if style.waves {
            pass::effect(p, screen, time, tint, style.effect);
        }
        self.ux.skin.atmosphere(p, screen, time, &pal, self.light() || style.still);
    }

    /// Un bouton de la barre du haut : clic, et sous le curseur ou non. Au clavier et à la manette, seul « haut » y mène ;
    /// sinon « droite » y sauterait depuis n'importe quel écran.
    fn corner(&mut self, ui: &Ui, rect: Rect, name: &str, label: &str) -> (bool, bool) {
        let on_top = ui.memory(|m| m.focused()).is_some_and(|f| ["mon mii", "bouton quitter", "bouton connexions", "bouton big picture"].map(Id::unique).contains(&f));
        if on_top || ui.input(|i| i.key_pressed(Key::ArrowUp)) {
            let resp = self.ux.hit(ui, rect, Id::unique(name), label);
            if resp.has_focus() {
                self.ux.ring(ui, rect, rect.height() / 2.0);
            }
            return (resp.clicked(), resp.has_focus());
        }
        let resp = ui.interact(rect, Id::unique((name, "souris")), egui::Sense::CLICK);
        self.ux.pressed |= resp.clicked();
        if resp.hovered() {
            self.ux.label = label.into();
        }
        (resp.clicked(), resp.hovered())
    }

    fn net_status(&self, online: usize) -> String {
        match self.social.net() {
            Net::Off => tr!("Hors ligne").to_string(),
            Net::Starting => tr!("Connexion…").into(),
            Net::Failed(_) => tr!("Réseau indisponible").into(),
            Net::On => tr!("{0} en ligne", online),
        }
    }

    /// Les informations de la barre du haut, sur l'autre écran : la grille prend leur place.
    #[cfg(target_os = "android")]
    fn marquee(&mut self) {
        let friends = self.social.friends();
        let requests = friends.iter().filter(|(_, f)| f.state == State::Incoming).count() as u32;
        let news = requests + self.social.unread().values().sum::<u32>();
        let mut status = self.net_status(friends.iter().filter(|(_, f)| f.online()).count());
        if news > 0 {
            status += &tr!("  ·  {0} à lire", news);
        }
        if let Some(r) = &self.running {
            status += &format!("  ·  {} : {}", if r.progress.playing { tr!("En cours") } else { &r.progress.label }, r.title);
        } else if let Some((key, p)) = self.work() {
            // Un archivage : sur PC, c'est la carte en bas à droite.
            let title = self.games.iter().find(|g| g.key == key).map_or("", |g| &g.title);
            status += &format!("  ·  {} {title}", p.label);
        } else if let Some(song) = self.now_playing().filter(|_| self.tab != Tab::Music && !(self.jukebox.menu && self.jukebox.on_game)) {
            status += &tr!("  ·  ♪ {0}", song);
        }
        let open = self.sheet.as_ref().and_then(|key| self.games.iter().find(|g| g.key == *key));
        // Les jauges, dessinées par Android à côté de l'heure : mêmes lignes que `battery::parse`.
        let charges = self.charges.iter().map(|c| format!("{}|{}|{}|{}\n", c.name, c.player, c.percent, c.charging as u8)).collect();
        let now = [status, open.map_or_else(|| self.title(), |g| g.title.clone()), format!("{}   {}", self.cfg.name, chrono::Local::now().format("%H:%M   %d/%m")), charges];
        if now != self.shown {
            android::call("bandeau", &now.each_ref().map(String::as_str));
            self.shown = now;
        }
    }

    /// Relit les batteries toutes les vingt secondes ; une qui passe sous le seuil est annoncée une fois, et le sera de
    /// nouveau après une recharge.
    fn watch_batteries(&mut self) {
        if self.charged.is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
            return;
        }
        self.charged = Some(Instant::now());
        #[cfg(target_os = "android")]
        let found = battery::parse(&android::call("batteries", &[]).unwrap_or_default());
        #[cfg(not(target_os = "android"))]
        let found: Vec<_> = battery::device().into_iter().chain(self.pad.pads().into_iter().filter_map(|p| p.1)).collect();
        for c in &found {
            let who = if c.player == 0 { String::new() } else { format!("{} {}", battery::player(c.player), c.name) };
            if c.charging || c.percent > battery::LOW + 5 {
                self.warned.remove(&who);
            } else if c.percent <= battery::LOW && self.warned.insert(who.clone()) {
                self.toast(if c.player == 0 { tr!("Batterie faible ({0} %)", c.percent) } else { tr!("Batterie faible : {0} ({1} %)", who, c.percent) });
            }
        }
        self.charges = found;
    }

    fn top_bar(&mut self, ui: &Ui, screen: Rect) {
        let pal = self.ux.pal;
        let p = &ui.painter().clone();
        let mid = screen.top() + 42.0;

        // Amis en ligne, à gauche.
        let friends = self.social.friends();
        let online: Vec<_> = friends.iter().filter(|(_, f)| f.online()).collect();
        let shown = online.len().min(4);
        let status = self.net_status(online.len());
        let left = Rect::from_min_max(pos2(screen.left() - 30.0, mid - 22.0), pos2(screen.left() + 170.0 + shown as f32 * 22.0, mid + 22.0));
        self.ux.glass(p, left, 22.0);
        for (i, (id, f)) in online.iter().take(shown).enumerate() {
            self.portrait(p, pos2(screen.left() + 34.0 + i as f32 * 22.0, mid), 15.0, id.as_bytes(), f.mii.as_deref(), false);
        }
        let x = screen.left() + if shown > 0 { 38.0 + shown as f32 * 22.0 } else { 26.0 };
        ui::text(p, pos2(x, mid), Align2::LEFT_CENTER, &status, 15.0, true, pal.text, 140.0);

        if let Some(r) = self.update_button(screen)
            && self.ux.button(ui, r, Id::unique("passer à la nouvelle version"), if cfg!(target_os = "android") { tr!("Installer") } else { tr!("Redémarrer") }, ui::Kind::Primary)
        {
            self.finish_update();
        }

        // Horloge et demandes d'ami, à droite.
        let clock = chrono::Local::now().format("%H:%M   %d/%m").to_string();
        let requests = friends.iter().filter(|(_, f)| f.state == State::Incoming).count();
        // Les jauges se rangent devant l'heure ; la plaque s'allonge pour elles.
        let gauges = self.gauges();
        let right = Rect::from_min_max(pos2(screen.right() - 222.0 - gauges, mid - 22.0), pos2(screen.right() + 30.0, mid + 22.0));
        self.ux.glass(p, right, 22.0);
        let clocked = ui::text(p, pos2(screen.right() - 74.0, mid), Align2::RIGHT_CENTER, &clock, 15.0, true, pal.text, 140.0);
        battery::draw(p, pos2(clocked.left() - 12.0, mid), &self.charges, pal.text);
        let face = pos2(screen.right() - 38.0, mid);
        let (round, off) = (Rect::from_center_size(face, vec2(48.0, 48.0)), Rect::from_center_size(pos2(right.left() - 30.0, mid), vec2(44.0, 44.0)));
        let look = self.mii.as_ref().map(mii::Mii::look);
        self.portrait(p, face, 24.0, self.social.id().as_bytes(), look.as_deref(), false);
        pass::dress(p, face, 24.0, self.cfg.pass.frame, self.cfg.pass.hat);
        self.worn_badge(ui, p, face, 24.0, self.cfg.pass.badge);
        let edit = self.corner(ui, round, "mon mii", tr!("Modifier mon Mii")).0;
        self.ux.glass(p, off, 22.0);
        let (quit, lit) = self.corner(ui, off, "bouton quitter", tr!("Quitter Decompii"));
        self.ux.skin.icon(p, off.center(), 9.5, Icon::Power, if lit { pal.ink(pal.accent) } else { pal.text });
        self.leaving |= quit;
        let links = off.translate(vec2(-50.0, 0.0));
        self.ux.glass(p, links, 22.0);
        let (clicked, lit) = self.corner(ui, links, "bouton connexions", tr!("Wi-Fi, Bluetooth et son"));
        self.ux.skin.icon(p, links.center(), 9.0, Icon::Links, if lit { pal.ink(pal.accent) } else { pal.text });
        if clicked {
            self.open_links();
        }
        if self.big_button() {
            let grow = off.translate(vec2(-100.0, 0.0));
            self.ux.glass(p, grow, 22.0);
            let (clicked, lit) = self.corner(ui, grow, "bouton big picture", tr!("Passer en Big Picture"));
            self.ux.skin.icon(p, grow.center(), 9.5, Icon::Screen, if lit { pal.ink(pal.accent) } else { pal.text });
            if clicked {
                self.toggle_big();
            }
        }
        if edit {
            self.open_atelier(false);
        }
        let news = requests + self.social.unread().values().sum::<u32>() as usize;
        if news > 0 {
            let c = pos2(screen.right() - 18.0, mid - 18.0);
            p.circle_filled(c, 10.0, CORAL);
            ui::text(p, c, Align2::CENTER_CENTER, &news.to_string(), 12.0, true, Color32::BLACK, 20.0);
        }
    }

    fn title(&self) -> String {
        let label = match self.ux.label.as_str() {
            _ if self.cfg.big_picture && self.on_rail() && self.pad.used => &tr!("Big Picture  ·  {0} pour quitter", self.pad.label(Key::F11)),
            _ if self.cfg.big_picture && self.on_rail() => tr!("Big Picture  ·  F11 pour quitter"),
            "" => "Decompii",
            label => label,
        };
        if self.arranging.is_some() { tr!("Édition  ·  {0}", label) } else { label.into() }
    }

    /// À deux écrans, il est au bout de la barre du bas : voir `dock`.
    fn big_button(&self) -> bool {
        !self.cfg.big_picture && !self.dual
    }

    /// La place que prennent les jauges de batterie, à droite.
    fn gauges(&self) -> f32 {
        self.charges.iter().map(|c| if c.player == 0 { 39.0 } else { 59.0 }).sum()
    }

    fn title_pill(&self, ui: &Ui, screen: Rect) {
        // Centré : il cède des deux côtés la place des jauges et des boutons.
        let wide = (screen.width() - if self.big_button() { 790.0 } else { 690.0 } - 2.0 * self.gauges()).min(430.0);
        let wide = self.update_button(screen).map_or(wide, |r| wide.min(2.0 * (screen.center().x - r.right() - 10.0)));
        if wide < 100.0 {
            return; // une toute petite fenêtre : les boutons d'abord
        }
        let pill = Rect::from_center_size(pos2(screen.center().x, screen.top() + 42.0), vec2(wide, 44.0));
        self.ux.glass(ui.painter(), pill, 22.0);
        ui::text(ui.painter(), pill.center(), Align2::CENTER_CENTER, &self.title(), 17.0, true, self.ux.pal.text, pill.width() - 34.0);
    }

    /// La case d'un menu dans le dock.
    pub fn dock_cell(&self, screen: Rect, tab: Tab) -> Option<Rect> {
        let (tabs, wide) = (tabs(), if self.dual { 104.0 } else { 80.0 });
        let i = tabs.iter().position(|t| t.0 == tab)?;
        let bar = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 49.0), vec2(tabs.len() as f32 * wide + 32.0, if self.dual { 84.0 } else { 76.0 }));
        Some(Rect::from_center_size(pos2(bar.left() + 16.0 + (i as f32 + 0.5) * wide, bar.center().y), vec2(wide - if self.dual { 12.0 } else { 4.0 }, 64.0)))
    }

    fn dock(&mut self, ui: &Ui, screen: Rect) {
        let pal = self.ux.pal;
        let (tabs, wide) = (tabs(), if self.dual { 104.0 } else { 80.0 });
        let bar = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 49.0), vec2(tabs.len() as f32 * wide + 32.0, if self.dual { 84.0 } else { 76.0 }));
        self.ux.glass(ui.painter(), bar, 28.0);
        self.ux.skin.dock_ornaments(ui.painter(), bar, &pal, if self.light() || self.cfg.style.still { 12.0 } else { ui.input(|i| i.time as f32) });
        let names = if self.pad.used { [self.pad.label(Key::PageUp), self.pad.label(Key::PageDown)] } else { ["PgUp", "PgDn"] };
        for (x, name) in [(bar.left() + 8.0, names[0]), (bar.right() - 8.0, names[1])] {
            let chip = Rect::from_center_size(pos2(x, bar.top()), vec2(if self.pad.used { 30.0 } else { 44.0 }, 20.0));
            let chip_ink = self.ux.skin.chip(ui.painter(), chip, &pal);
            ui::text(ui.painter(), chip.center(), Align2::CENTER_CENTER, name, 11.0, true, chip_ink, 42.0);
        }
        // Du bord de l'écran, egui ne voit pas la barre : elle est trop de côté. « Bas » y mène quand même ; « Haut » mène au
        // tri et à la recherche, puis aux boutons du haut.
        let focused = ui.memory(|m| m.focused());
        let free = !self.ux.fenced && ui.memory(|m| m.top_modal_layer().is_none()) && self.ux.refocus.is_none();
        let pressed = |k| ui.input(|i| i.key_pressed(k));
        let top = ["mon mii", "bouton quitter", "bouton connexions", "bouton big picture"].map(Id::unique);
        let tools = ["tri", "recherche"].map(Id::unique);
        if let Some((_, up)) = self.stuck.take().filter(|(id, _)| focused == Some(*id) && free) {
            self.ux.refocus = match focused {
                _ if !up => Some(dock_id(self.tab)),
                Some(id) if top.contains(&id) => None,
                Some(id) if !tools.contains(&id) && ui.ctx().read_response(tools[0]).is_some() => Some(tools[0]),
                _ if self.dual => None,
                _ => Some(top[1]),
            };
        } else if free && (pressed(Key::ArrowDown) || self.arranging.is_none() && pressed(Key::ArrowUp)) {
            self.stuck = focused.map(|id| (id, pressed(Key::ArrowUp)));
        }
        let [big, near] = ["bouton big picture", "bouton connexions"].map(Id::unique);
        // Gauche et droite restent dans la barre : egui irait chercher plus haut une fois au bout.
        if let Some(at) = tabs.iter().position(|t| focused == Some(dock_id(t.0))) {
            let sideways = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(dock_id(tabs[at].0), sideways));
            let [left, right] = [Key::ArrowLeft, Key::ArrowRight].map(|k| ui.input(|i| i.key_pressed(k)));
            let to = (at + usize::from(right)).saturating_sub(usize::from(left)).min(tabs.len() - 1);
            if right && at == tabs.len() - 1 && ui.ctx().read_response(Id::unique("compilation")).is_some() {
                self.ux.refocus = Some(Id::unique("compilation"));
            } else if right && at == tabs.len() - 1 && self.dual && !self.cfg.big_picture {
                self.ux.refocus = Some(big);
            } else if left && at == 0 && self.dual {
                self.ux.refocus = Some(near);
            } else if to != at {
                self.ux.refocus = Some(dock_id(tabs[to].0));
            }
        }
        // À deux écrans, le bouton Big Picture est au bout de la barre : la gauche y ramène.
        if self.dual && focused == Some(big) {
            ui.memory_mut(|m| m.set_focus_lock_filter(big, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            if ui.input(|i| i.key_pressed(Key::ArrowLeft)) {
                self.ux.refocus = Some(dock_id(tabs[tabs.len() - 1].0));
            }
        }
        // Celui des connexions est à l'autre bout.
        if self.dual && focused == Some(near) {
            ui.memory_mut(|m| m.set_focus_lock_filter(near, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            if ui.input(|i| i.key_pressed(Key::ArrowRight)) {
                self.ux.refocus = Some(dock_id(tabs[0].0));
            }
        }
        // Un écran encore vide, le temps d'un chargement : le curseur attend sur sa case, pas sur la première.
        self.ux.first.get_or_insert(dock_id(self.tab));
        for (tab, icon, name, short, color) in tabs {
            let Some(cell) = self.dock_cell(screen, tab) else { continue };
            let resp = self.ux.hit(ui, cell, dock_id(tab), name);
            let active = tab == self.tab;
            if self.dual {
                // Petit écran : pas de nom, il est en haut, mais une grande icône sur sa couleur.
                let dual_col = if self.ux.skin == crate::habillage::Skin::Standard { color } else { pal.accent };
                ui.painter().rect_filled(cell, 20.0, if active { dual_col } else { dual_col.gamma_multiply(0.2) });
                self.ux.skin.icon(ui.painter(), cell.center(), 22.0, icon, if active { ui::INK } else { pal.ink(dual_col) });
                if resp.has_focus() {
                    self.ux.ring(ui, cell, 20.0);
                }
                if resp.clicked() {
                    self.switch(tab);
                }
                continue;
            }
            let ink = if active {
                self.ux.skin.dock_active(ui.painter(), cell, &pal, color)
            } else {
                pal.text
            };
            self.ux.skin.icon(ui.painter(), cell.center() - vec2(0.0, 9.0), 16.0, icon, ink);
            ui::text(ui.painter(), pos2(cell.center().x, cell.bottom() - 6.0), Align2::CENTER_BOTTOM, short, 13.0, true, ink, cell.width());
            if resp.has_focus() {
                self.ux.ring(ui, cell, 16.0);
            }
            if resp.clicked() {
                self.switch(tab);
            }
        }
        if self.dual {
            for (id, x, icon, label) in [(near, screen.left() + bar.left(), Icon::Links, tr!("Wi-Fi, Bluetooth et son")), (big, bar.right() + screen.right(), Icon::Screen, tr!("Passer en Big Picture"))] {
                if id == big && self.cfg.big_picture {
                    continue;
                }
                let r = Rect::from_center_size(pos2(x / 2.0, bar.center().y), vec2(64.0, 64.0));
                self.ux.glass(ui.painter(), r, 20.0);
                let resp = self.ux.hit(ui, r, id, label);
                self.ux.skin.icon(ui.painter(), r.center(), 14.0, icon, if resp.has_focus() { pal.ink(pal.accent) } else { pal.text });
                if resp.has_focus() {
                    self.ux.ring(ui, r, 20.0);
                }
                if resp.clicked() && id == big {
                    self.toggle_big();
                } else if resp.clicked() {
                    self.open_links();
                }
            }
            return; // le reste est écrit en haut : voir marquee
        }
        let [enter, esc, like, tidy] = if self.pad.used { [Key::Enter, Key::Escape, Key::F, Key::R].map(|k| self.pad.label(k)) } else { [tr!("Entrée"), tr!("Échap"), "F", "R"] };
        let held = self.arranging.as_ref().filter(|_| self.home_editing.is_none()).map(|mode| mode.held.is_some() || self.grid_held.is_some());
        let mut hints = match held {
            Some(true) => vec![(enter, tr!("Poser")), (esc, tr!("Annuler"))],
            Some(false) if self.tab == Tab::Home && !self.on_rail() => {
                let size = if self.pad.used { self.pad.label(Key::T) } else { "T" };
                vec![(enter, tr!("Prendre")), (like, tr!("Retirer")), (size, if self.plan() == Plan::Sections { tr!("Taille") } else { tr!("Régler") }), (esc, tr!("Terminer"))]
            }
            Some(false) => vec![(enter, tr!("Prendre")), (esc, tr!("Terminer"))],
            None if self.visiting() => vec![(esc, tr!("Repartir"))],
            None if self.can_arrange() && self.tab == Tab::Home => vec![(enter, tr!("Ouvrir")), (tidy, tr!("Modifier")), (like, tr!("Favori"))],
            None if self.can_arrange() => vec![(enter, tr!("Ouvrir")), (esc, tr!("Retour")), (tidy, tr!("Ranger"))],
            None if self.feats.page.is_some() => vec![(enter, tr!("Ouvrir")), (esc, tr!("Retour"))],
            None => vec![(enter, tr!("Ouvrir")), (esc, tr!("Retour")), (like, tr!("Favori"))],
        };
        if self.toasts.iter().any(|n| n.from.is_some()) {
            hints.insert(0, (if self.pad.used { self.pad.label(Key::T) } else { "T" }, tr!("Répondre")));
        }
        // Fenêtre presque carrée : il n'y a pas la place de tout écrire à côté de la barre.
        let room = screen.right() - bar.right() - 50.0;
        let mut place = Rect::from_min_max(pos2(bar.right() + 26.0, screen.bottom() - 96.0), pos2(screen.right() - 16.0, screen.bottom() - 30.0));
        if place.width() < 150.0 {
            // Pas la place à côté de la barre : au-dessus d'elle.
            place = Rect::from_min_size(pos2(screen.right() - 256.0, bar.top() - 78.0), vec2(240.0, 66.0));
        }
        let busy = self.work_card(ui, place) && place.left() > bar.right();
        let hints: Vec<String> = hints.iter().map(|(k, v)| format!("{k}  {v}")).collect();
        let shown = &hints[..hints.len().min(if room < 280.0 { 2 } else { 3 })]; // tuile en main : deux aides seulement
        let lines = if room < 200.0 { shown.to_vec() } else { vec![shown.join("      ")] };
        // Sous la carte de compilation, il reste une ligne.
        let written: Vec<(&String, f32)> = lines.iter().rev().zip([0.0, 22.0]).take(if room < 90.0 { 0 } else if busy { 1 } else { 2 }).collect();
        if !written.is_empty() {
            let (low, size) = if busy { (15.0, 12.0) } else { (40.0, 14.0) };
            let line = |p: &egui::Painter, (line, y): &(&String, f32)| ui::text(p, pos2(screen.right() - 24.0, screen.bottom() - low - y), Align2::RIGHT_CENTER, line, size, true, pal.text, room);
            self.on_plate(ui, 0.0, |p| written.iter().fold(Rect::NOTHING, |all, one| all.union(line(p, one))));
        }
        if let Some(r) = self.running.as_ref().filter(|r| r.progress.playing) {
            let text = format!("{} : {}", tr!("En cours"), r.title);
            self.on_plate(ui, 0.0, |p| ui::text(p, pos2(screen.left() + 24.0, screen.bottom() - 40.0), Align2::LEFT_CENTER, &text, 13.0, true, pal.ink(pal.second), room.min(290.0)));
        } else {
            self.music_corner(ui, screen);
        }
        // Le logo du thème, à gauche de la barre : rien ne passe devant, et il ne passe devant rien.
        if self.cfg.style.back == style::Back::Colors {
            let line = self.running.as_ref().is_some_and(|r| r.progress.playing) || self.now_playing().is_some() && self.tab != Tab::Music;
            let free = Rect::from_min_max(pos2(screen.left() + 24.0, screen.bottom() - 98.0), pos2(bar.left() - 34.0, screen.bottom() - if line { 60.0 } else { 16.0 }));
            univers::sign(ui.painter(), free, self.cfg.style.scene);
        }
    }

    /// Une ligne écrite à même le fond : sur une image ou sous un habillage, une plaque la garde lisible. `before` : la place
    /// d'une icône devant elle.
    pub fn on_plate(&self, ui: &Ui, before: f32, write: impl Fn(&egui::Painter) -> Rect) {
        let skinned = self.ux.skin != habillage::Skin::Standard;
        if skinned || self.cfg.style.back == style::Back::Picture {
            let mut unseen = ui.painter().clone();
            unseen.set_invisible();
            let mut r = write(&unseen).expand2(if skinned { vec2(14.0, 7.0) } else { vec2(10.0, 2.0) });
            r.min.x -= before;
            if skinned {
                self.ux.glass(ui.painter(), r, 14.0);
            } else {
                ui.painter().rect_filled(r, r.height() / 2.0, self.ux.pal.glass);
            }
        }
        write(ui.painter());
    }

    /// À la fréquence de l'écran tant que quelque chose bouge, puis 30 images par seconde quand personne ne touche à rien
    /// (il ne reste que le fond, très lent), et une seule quand un jeu nous recouvre, pour lui laisser la machine. Le fond
    /// s'arrête au bout de dix secondes, sauf devant une fiche : elle montre parfois une bannière animée.
    fn calm(&self) -> bool {
        let still = self.stirred.elapsed();
        // Ce qu'on regarde sans y toucher bouge plus longtemps : le guide, une barre qui avance, des tuiles qu'on range.
        let watched = self.tour.is_some() || self.setup_open() || self.arranging.is_some() || self.work().is_some();
        // Le mode léger s'arrête presque aussitôt, mais pas au milieu d'une animation : l'horloge en pause, elle ne finirait jamais.
        cfg!(target_os = "android") && still > Duration::from_secs(15) || still > Duration::from_secs(if self.light() { 1 } else if watched { 60 } else { 10 }) && (self.light() || self.sheet.is_none()) && !self.ctx.requested_repaint_last_pass()
    }

    /// L'écran du haut : la bannière du jeu sous le curseur, et au départ celle du dernier joué.
    #[cfg(target_os = "android")]
    fn spotlight(&mut self, ctx: &Context) {
        let focused = ctx.memory(|m| m.focused());
        let under = |g: &&Game| Some(&g.key) == self.sheet.as_ref() || ["jeu", "favori"].iter().any(|kind| focused == Some(Id::unique((*kind, &g.key))));
        let last = || self.games.iter().filter(|_| self.star.is_none()).min_by_key(|g| std::cmp::Reverse(self.cfg.stats.get(&g.key).map_or(0, |s| s.last)));
        let found = self.games.iter().find(under);
        self.jukebox.on_game = found.is_some() && (self.sheet.is_some() || matches!(self.tab, Tab::Home | Tab::Games));
        let Some(game) = found.or_else(last) else { return };
        let here = self.jukebox.on_game || self.star.is_none();
        let speaker = (here && self.cfg.style.sounds && (self.jukebox.menu || self.now_playing().is_none())).then_some(&self.speaker);
        android::present(&game.rom, speaker);
        if self.star.is_none() && self.tab == Tab::Games {
            self.ux.refocus = Some(Id::unique(("jeu", &game.key)));
        }
        if self.star.as_ref() != Some(&game.key) {
            self.star = Some(game.key.clone());
        }
    }

    /// Les jeux et la barre sur un écran ; fenêtres, menus et annonces sur l'autre, par-dessus la bannière.
    #[cfg(target_os = "android")]
    fn two_screens(&mut self, ui: &mut Ui, screen: Rect) {
        let ctx = ui.ctx().clone();
        let top = android::upper(&ctx);
        self.upper = Some(top);
        let main = |tab| matches!(tab, Tab::Home | Tab::Games);
        if main(self.tab) {
            self.base = self.tab;
        }
        let menu = self.atelier.is_some() || !main(self.tab);
        self.ux.fenced = menu || self.sheet.is_some() || self.displaying || self.links.is_some() || self.leaving || self.tour.is_some() || self.trial.is_some() || self.door.is_some() || self.asking();
        self.ux.inert = self.visiting();
        let (whole, screen) = (screen, self.trial_room(screen));
        let (real, had) = (std::mem::replace(&mut self.tab, self.base), self.sheet.is_some());
        if self.drawing.is_some() {
            self.drawing_screen(ui, screen);
        } else {
            self.screen(ui, Rect::from_min_max(screen.min + vec2(24.0, 18.0), screen.max - vec2(24.0, 100.0)));
        }
        // Un jeu touché en bas ferme le menu du haut : sa fiche prend la place. Une fiche venue de ce menu y revient.
        if self.tab == self.base && (had || self.sheet.is_none()) {
            self.tab = real;
        }
        if self.drawing.is_none() {
            self.dock(ui, screen);
        }
        (self.ux.fenced, self.ux.inert) = (false, false);
        self.trial_band(ui, whole);
        if self.tour.is_some() {
            self.tour_overlay(ui, screen);
        }

        let mut above = ui.new_child(egui::UiBuilder::new().max_rect(top));
        above.set_clip_rect(top);
        let covered = menu && self.sheet.is_none();
        android::cover(covered);
        if covered {
            self.ux.first = None;
            // La bannière reste au jeu choisi.
            let (color, tones) = self.menu_tones();
            ui::gradient(above.painter(), top, 0.0, tones);
            if self.cfg.style.waves {
                pass::effect(above.painter(), top, ctx.input(|i| i.time as f32), color, self.cfg.style.effect);
            }
            if self.atelier.is_some() {
                self.atelier_screen(&mut above, top.with_min_y(top.top() + 30.0));
            } else if !main(self.tab) {
                let wide = (top.width() - 48.0).min(1180.0);
                let area = Rect::from_center_size(pos2(top.center().x, (top.top() + ui::BAR + top.bottom() - 24.0) / 2.0), vec2(wide, top.height() - 86.0));
                self.screen(&mut above, area);
            }
        }
        self.show_sheet(&ctx);
        self.show_display(&ctx);
        self.show_links(&ctx);
        self.ask_to_leave(&ctx);
        self.ask(&ctx);
        #[cfg(not(target_os = "android"))]
        self.show_quick(&ctx);
        if self.tour.is_none() {
            self.show_notes(&ctx);
        }
        self.show_pull(&ctx);
        self.overlays(&ctx);
        self.draw_opening(top);
        self.draw_surprise(&ctx, top);
        self.draw_door(&ctx, top);
        self.draw_toasts(top);
        self.announce(&ctx);
        self.ux.end(&ctx);
        self.echo();
        self.marquee();
        self.spotlight(&ctx);
        android::project(ui, top);
        self.pace(&ctx);
    }

    fn pace(&mut self, ctx: &Context) {
        // L'anneau du curseur a fini de glisser ; chaque image coûte autant, qu'elle montre un mouvement ou non.
        const SETTLED: Duration = Duration::from_millis(350);
        let (focused, input) = ctx.input(|i| (i.focused, !i.events.is_empty()));
        let news = self.toasts.iter().any(|n| n.at.is_none_or(|at| at.elapsed() < Duration::from_secs(1)));
        if input || news || self.fade < 1.0 || self.opening.is_some() || self.unveil.is_some() || self.spending.is_some() {
            self.stirred = Instant::now();
        }
        // Réduite ou cachée, la fenêtre n'a rien à dessiner : `raw_input_hook` la réveille au besoin.
        if self.hidden || ctx.input(|i| i.viewport().minimized == Some(true)) {
            return;
        }
        let behind = || {
            let (place, k) = ctx.input(|i| (i.viewport().inner_rect, i.pixels_per_point()));
            place.is_none_or(|r| tray::covered([r.left(), r.top(), r.right(), r.bottom()].map(|v| (v * k) as i32)))
        };
        // Derrière une autre fenêtre, personne ne voit les animations. Ailleurs que sous Windows, on ne le sait que pendant une partie.
        let unseen = !focused && self.opening.is_none() && (cfg!(windows) || self.running.as_ref().is_some_and(|r| r.progress.playing)) && behind();
        self.trim(unseen);
        let still = self.stirred.elapsed();
        match () {
            _ if unseen || self.calm() => ctx.request_repaint_after(Duration::from_secs(1)),
            _ if !focused && still > SETTLED => ctx.request_repaint_after(Duration::from_millis(50)),
            // Ce qui glisse encore demande lui-même l'image suivante.
            _ if still > SETTLED => ctx.request_repaint_after(Duration::from_millis(33)),
            _ => ctx.request_repaint(),
        }
    }

    /// Hors de vue, Decompii rend sa mémoire vive au jeu ; Windows la lui redonne page par page au retour.
    fn trim(&mut self, unseen: bool) {
        #[cfg(not(target_os = "android"))]
        if !unseen {
            self.trimmed = false;
        } else if !self.trimmed && self.stirred.elapsed() > Duration::from_secs(5) {
            self.trimmed = true;
            storage::give_back_memory();
        }
        #[cfg(target_os = "android")]
        let _ = unseen;
    }

    /// Le curseur se déplace, le décor penche : posé avant de dessiner le fond.
    fn lean(&self, ui: &Ui, screen: Rect) {
        let aim = self.ux.place().filter(|_| !self.light() && !self.cfg.style.still).map_or(egui::Vec2::ZERO, |c| ((c - screen.center()) / screen.size() * 2.0).clamp(vec2(-1.0, -1.0), vec2(1.0, 1.0)));
        let (id, dt) = (Id::unique(mondes::LEAN), ui.input(|i| i.stable_dt.min(0.05)));
        ui.data_mut(|d| {
            let now: egui::Vec2 = d.get_temp(id).unwrap_or_default();
            d.insert_temp(id, now + (aim - now) * (1.0 - (-dt * 4.0).exp()));
        });
    }

    /// L'ouverture d'un thème : un rideau à ses couleurs s'écarte, son nom passe.
    fn draw_unveil(&mut self, screen: Rect) {
        const LONG: f32 = 1.9;
        let Some((at, name, [one, two])) = &self.unveil else { return };
        let t = at.elapsed().as_secs_f32();
        if t > LONG {
            self.unveil = None;
            return;
        }
        let ease = |from: f32, to: f32| { let x = ((t - from) / (to - from)).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
        let p = self.ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::unique("ouverture du thème")));
        let half = screen.height() / 2.0 * (1.0 - ease(0.75, 1.45));
        let night = Color32::from_rgb(13, 12, 20);
        p.rect_filled(screen.with_max_y(screen.top() + half), 0.0, night);
        p.rect_filled(screen.with_min_y(screen.bottom() - half), 0.0, night);
        let (shown, c) = (ease(0.05, 0.35) * (1.0 - ease(1.5, LONG)), screen.center());
        let line = screen.width() * 0.5 * ease(0.0, 0.7);
        for (y, color) in [(screen.top() + half, *one), (screen.bottom() - half, *two)] {
            p.line_segment([pos2(c.x - line, y), pos2(c.x + line, y)], egui::Stroke::new(3.0, color.gamma_multiply(1.0 - ease(1.2, 1.45))));
        }
        for (d, color) in [(vec2(0.0, 3.0), Color32::from_black_alpha(170)), (vec2(0.0, 0.0), Color32::WHITE)] {
            ui::text(&p, c + vec2(0.0, -34.0) + d, egui::Align2::CENTER_CENTER, name, 46.0, true, color.gamma_multiply(shown), screen.width() * 0.8);
        }
        self.ctx.request_repaint();
    }

    fn draw_toasts(&mut self, screen: Rect) {
        self.draw_spending(&self.ctx.clone(), screen);
        self.draw_unveil(screen);
        // Au retour d'une longue absence, seulement les derniers : les autres se relisent dans les réglages.
        let writing = self.quick.as_ref().map(|(id, _)| *id);
        let busy = |n: &Notice| writing.is_some() && n.from.map(|(id, _)| id) == writing;
        while self.toasts.len() > 4 {
            // Jamais celle où une réponse s'écrit.
            let oldest = self.toasts.iter().position(|n| !busy(n)).unwrap_or(0);
            self.toasts.remove(oldest);
        }
        // Deux annonces sans réponse à la fois, les plus récentes : au-delà, elles cacheraient l'écran. Les autres attendent leur tour.
        let mut plain = self.toasts.iter().filter(|n| n.from.is_none()).count();
        // Le temps ne court que pour un message affiché, et laisse celui de lire les longs.
        self.toasts.retain_mut(|n| {
            if n.from.is_none() {
                plain -= 1;
                if plain >= 2 {
                    return true;
                }
            }
            let base = if n.from.is_some() { 15 } else { 6 };
            let busy = busy(n);
            n.at.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(base + n.text.chars().count() as u64 / 20) || busy
        });
        let before = self.ux.last.take();
        let mut done = None;
        // Au-dessus de tout, y compris d'une fiche ouverte.
        let ctx = self.ctx.clone();
        let toasts = std::mem::take(&mut self.toasts);
        let friends = if toasts.iter().any(|n| n.from.is_some()) { self.social.friends() } else { vec![] };
        // Sur le titre du haut, qui ne dit rien d'urgent, plutôt que sur l'écran lui-même.
        let mut top = screen.top() + if self.dual { 62.0 } else { 18.0 };
        let mut plain = 0;
        for (i, Notice { text, at, from, badge }) in toasts.iter().rev().enumerate() {
            plain += usize::from(from.is_none());
            if from.is_none() && plain > 2 {
                continue;
            }
            // Peinte dans la couche de ses boutons, sinon elle les couvrirait.
            let place = from.map_or(Id::unique("messages"), |(id, _)| Id::unique(("annonce", &id)));
            let p = egui::Painter::new(ctx.clone(), egui::LayerId::new(egui::Order::Tooltip, place), screen);
            // La place du visage.
            let inset = if from.is_some() || badge.is_some() { 82.0 } else { 38.0 };
            let wide = (screen.width() - 40.0).min(620.0) - 22.0 - inset - match from {
                Some((_, friends::Why::Trophy)) => 60.0,
                Some((_, friends::Why::Drawing)) => 176.0,
                _ => 0.0,
            };
            let enter = (at.map_or(0.0, |at| at.elapsed().as_secs_f32()) * 6.0).min(1.0);
            let said = p.layout(text.clone(), egui::FontId::new(14.0, FontFamily::Name("bold".into())), Color32::WHITE, wide).size();
            let lines = said.y.min(76.0).max(if badge.is_some() { 42.0 } else { 0.0 });
            let room = if from.is_some() { 48.0 } else { 0.0 };
            let across = if from.is_some() { (screen.width() - 40.0).min(620.0) } else { said.x + inset + 24.0 };
            let pill = Rect::from_min_size(pos2(screen.center().x - across / 2.0, top - (1.0 - enter) * 24.0), vec2(across, if matches!(from, Some((_, friends::Why::Drawing))) { 118.0 } else { lines + 22.0 + room }));
            top += pill.height() + 8.0;
            self.ux.shadow(&p, pill, 20.0, 10);
            ui::gradient(&p, pill, 20.0, self.ux.pal.plate);
            ui::paragraph(&p, pill.min + vec2(inset, 11.0 + if badge.is_some() { (lines - said.y).max(0.0) / 2.0 } else { 0.0 }), text, 14.0, true, self.ux.pal.text, wide, 4);
            let Some((id, why)) = *from else {
                if let Some(badge) = badge {
                    self.draw_badge(&p, Rect::from_center_size(pill.left_center() + vec2(43.0, 0.0), vec2(48.0, 48.0)), badge);
                    continue;
                }
                p.circle_filled(pill.left_center() + vec2(22.0, 0.0), 5.0, self.ux.pal.accent);
                continue;
            };
            let friend = friends.iter().find(|(i, _)| *i == id).map(|(_, f)| f);
            let look = friend.and_then(|f| f.mii.as_deref());
            // Le plus récent, en image, à droite.
            if let Some(t) = friend.filter(|_| why == friends::Why::Trophy).and_then(|f| f.trophies.first()) {
                self.draw_badge(&p, Rect::from_center_size(pill.right_center() - vec2(44.0, 0.0), vec2(52.0, 52.0)), &t.badge);
            }
            // Le dessin lui-même : on ne répond pas à ce qu'on n'a pas vu.
            if why == friends::Why::Drawing
                && let Some(note) = self.social.notes(&id).into_iter().rfind(|n| !n.mine && n.drawing.is_some())
                && let Some(tex) = self.letter_tex(&note)
            {
                let r = Rect::from_center_size(pill.right_center() - vec2(101.0, 0.0), vec2(160.0, 90.0));
                dessin::sheet(&p, r, &tex, &id, friend.map_or("", |f| &f.name));
            }
            self.portrait(&p, pill.left_center() + vec2(43.0, 0.0), 27.0, id.as_bytes(), look, false);
            // Le premier bouton de l'annonce du haut porte le nom que cherche le raccourci.
            let fresh = !toasts.iter().rev().take(i).any(|n| n.from.is_some());
            let name = |n: usize| if n == 0 && fresh { Id::unique("répondre") } else { Id::unique(("répondre", &id, n)) };
            let row = Rect::from_min_max(pos2(pill.left() + inset, pill.bottom() - 48.0), pill.max - vec2(22.0, 10.0));
            let slot = |n: usize| Rect::from_min_size(row.min + vec2(n as f32 * 152.0, 0.0), vec2(142.0, row.height()));
            let area = egui::Area::new(place).order(egui::Order::Tooltip).fixed_pos(pill.min).constrain(false).fade_in(false);
            area.show(&ctx, |ui| {
                ui.set_clip_rect(screen);
                ui.allocate_rect(pill, egui::Sense::hover());
                if let Some((_, words)) = self.quick.as_mut().filter(|(to, _)| *to == id) {
                    let left = self.ux.field(ui, row.with_max_x(row.right() - 130.0), Id::unique("réponse"), words, tr!("Ta réponse"), friends::MAX_TEXT);
                    let entered = left && ui.input(|i| i.key_pressed(Key::Enter));
                    if self.ux.button(ui, row.with_min_x(row.right() - 118.0), name(1), tr!("Envoyer"), ui::Kind::Primary) || entered {
                        done = Some((id, Some(Quick::Say(words.clone()))));
                    } else if self.ux.escaped {
                        done = Some((id, None));
                    }
                    return;
                }
                let choices = match why {
                    friends::Why::Message => vec![(tr!("Répondre"), Quick::Write), (tr!("Coucou"), Quick::Say(t(chat::WAVE).into()))],
                    friends::Why::Drawing => vec![(tr!("Répondre"), Quick::Draw), (t(chat::BRAVO), Quick::Say(t(chat::BRAVO).into()))],
                    friends::Why::Invite => vec![(t(chat::COMING), Quick::Say(t(chat::COMING).into())), (t(chat::LATER), Quick::Say(t(chat::LATER).into())), (tr!("Répondre"), Quick::Write)],
                    friends::Why::Trophy => vec![(t(chat::BRAVO), Quick::Say(t(chat::BRAVO).into())), (tr!("Répondre"), Quick::Write)],
                    friends::Why::Knock => vec![(tr!("Ouvrir ma porte"), Quick::Door)],
                    friends::Why::Request => vec![(tr!("Accepter"), Quick::Judge(true)), (tr!("Refuser"), Quick::Judge(false))],
                };
                for (n, (label, quick)) in choices.into_iter().enumerate() {
                    if self.ux.button(ui, slot(n), name(n), label, if n == 0 { ui::Kind::Primary } else { ui::Kind::Plain }) {
                        done = Some((id, Some(quick)));
                    }
                }
            });
        }
        self.toasts = toasts;
        self.ux.aside = self.ux.last.is_some();
        self.ux.last = self.ux.last.or(before);
        let Some((id, quick)) = done else { return };
        self.quick = None;
        match quick {
            Some(Quick::Write) => (self.quick, self.ux.refocus) = (Some((id, String::new())), Some(Id::unique("réponse"))),
            Some(Quick::Draw) => {
                self.settle(id);
                self.draw_back(id);
            }
            Some(Quick::Say(words)) => self.reply(id, &words),
            Some(Quick::Judge(yes)) => self.judge(id, yes),
            Some(Quick::Door) => self.open_door(id),
            None => {}
        }
    }

    /// Dit aux lecteurs d'écran la question posée, ou le dernier message : ils ne sont que peints.
    fn announce(&self, ctx: &Context) {
        let latest = self.toasts.last().map_or("", |n| &n.text);
        let words = if self.ux.spoken.is_empty() { latest } else { &self.ux.spoken };
        ctx.accesskit_node_builder(Id::unique("annonce"), |node| {
            node.set_role(egui::accesskit::Role::Status);
            node.set_live(egui::accesskit::Live::Polite);
            node.set_label(words);
        });
    }
}

impl eframe::App for App {
    /// Appelé aussi quand la fenêtre est réduite.
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.awake.store(true, std::sync::atomic::Ordering::Relaxed);
        self.receive();
        self.follow_work();
        self.keep_playing();
        // Pendant une partie aussi : les amis l'apprennent sans attendre la fin.
        if let Some(engine) = self.running.as_ref().map(|r| r.engine)
            && self.asked_trophies.is_none_or(|at| at.elapsed() > Duration::from_secs(180))
        {
            self.refresh_trophies(Some(engine));
        }
        self.warm_focused();
        #[cfg(not(target_os = "android"))]
        self.update_engines();
        #[cfg(not(target_os = "android"))]
        self.keep_building();
        self.keep_archiving();
        // Android : la nouvelle version s'installe d'elle-même, jamais pendant une partie (l'installation ferme l'appli).
        #[cfg(target_os = "android")]
        if matches!(self.update, updating::State::Ready(_)) && !self.apk_asked && self.running.is_none() {
            self.apk_asked = true;
            if let Err(e) = updating::install_apk(&self.dir) {
                self.toast(e);
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            // Sans icône près de l'horloge, fermer la fenêtre, c'est quitter.
            self.quit |= !self.stays();
            if self.busy() || !self.quit {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide();
            }
        } else if self.quit && self.hidden && !self.busy() {
            self.leave();
        }
        if let Some(tray) = &self.tray {
            let unread: u32 = self.social.unread().values().sum();
            if self.hidden && unread != self.told {
                self.told = unread;
                tray.tell(&if unread > 0 { tr!("Decompii  ·  {0} message{1} non lu{1}", unread, if unread > 1 { "s" } else { "" }) } else { "Decompii".into() });
            }
        }
        if self.hidden || ctx.input(|i| i.viewport().minimized == Some(true)) {
            self.trim(true);
            // Rien à suivre : un coup d'œil toutes les cinq secondes. Messages, clics sur l'icône et Select + Start réveillent tout de suite.
            let idle = self.running.is_none() && !self.quit && !self.busy();
            ctx.request_repaint_after(Duration::from_secs(if idle { 5 } else { 1 }));
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        #[cfg(not(target_os = "android"))]
        self.stop_building();
        if let Some(tray) = &self.tray {
            tray.clear();
        }
        #[cfg(not(target_os = "android"))]
        if let Some(what) = self.power {
            let _ = window::power(what);
        }
        if self.restart
            && let Ok(exe) = updating::me()
        {
            let _ = std::process::Command::new(exe).args([updating::AFTER, &std::process::id().to_string()]).spawn();
        }
    }

    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        #[cfg(not(target_os = "android"))]
        {
            self.beat.wait(raw.viewport().monitor_refresh_rate);
            #[cfg(not(windows))]
            window::FRONT.store(raw.focused, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(now) = raw.time {
            if self.calm() {
                self.paused += now - self.seen;
            }
            self.seen = now;
            raw.time = Some(now - self.paused);
        }
        // Seuls les jeux GameCube et Steam se servent de l'adaptateur.
        #[cfg(not(target_os = "android"))]
        gcpad::want(!self.running.as_ref().is_some_and(|r| ["dolnative", "steam"].contains(&r.engine)));
        self.pad.feed(raw, ctx.pixels_per_point());
        if self.pad.weighing() {
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        #[cfg(not(target_os = "android"))]
        if let Some(live) = self.live.as_mut().filter(|l| l.id.is_none()) {
            live.id = Some(frame.register_native_glow_texture(live.tex));
        }
        #[cfg(target_os = "android")]
        let _ = frame;
        self.receive_themes();
        let ctx = ui.ctx().clone();
        self.pad.patient = false; // une tuile sous le curseur le redira
        ctx.data_mut(|d| d.insert_temp(screens::carried(), self.arranging.as_ref().is_some_and(|m| m.held.as_ref().is_some_and(|h| h.dragged))));
        #[cfg(not(target_os = "android"))]
        self.develop();
        self.watch_batteries();
        if let Some((i, button)) = self.pad.caught.take() {
            // Toute la table est retenue : l'échange avec l'action qui avait ce bouton aussi.
            let mut map = pad::mapped(&self.cfg.pad);
            if let Some(other) = map.iter().position(|b| *b == button) {
                map[other] = map[i];
            }
            map[i] = button;
            self.cfg.pad = pad::ACTIONS.iter().zip(map).map(|(a, b)| (a.0.to_string(), b.to_string())).collect();
            self.pad.remap(&self.cfg.pad);
            self.save();
        }
        // Toute l'interface est dessinée pour 720 points de haut, comme sur une console.
        let size = ctx.content_rect().size() * ctx.zoom_factor();
        // L'écran du bas est petit et presque carré : moins de place en largeur, mais des textes plus gros.
        let wide = if cfg!(target_os = "android") { 940.0 } else { 1120.0 };
        let zoom = (size.x / wide).min(size.y / 720.0).clamp(0.4, 5.0) * self.cfg.style.scale();
        if (zoom - ctx.zoom_factor()).abs() > 0.005 {
            ctx.set_zoom_factor(zoom);
        }
        if let Some(screen) = ctx.input(|i| i.viewport().monitor_size) {
            let lines = screen.x.min(screen.y) * ctx.pixels_per_point();
            covers::SIDE.store((lines * if self.light() { 0.36 } else { 0.5 }).clamp(360.0, 700.0) as u32, std::sync::atomic::Ordering::Relaxed);
        }
        self.follow_windows();
        self.ux.begin(&ctx);
        (self.ux.pad, self.pad.brisk) = (self.pad.used, false);
        self.shortcuts();

        let screen = ctx.content_rect();
        self.social.read(self.chat.filter(|_| ctx.input(|i| i.focused)));
        self.players = self.social.friends();
        self.players.retain(|(_, f)| f.status().is_some_and(|s| s.playing.is_some()));
        self.background_wall(ui, screen);
        #[cfg(target_os = "android")]
        if self.dual {
            self.two_screens(ui, screen);
            return;
        }
        if self.setup_open() || self.atelier.is_some() || self.drawing.is_some() || self.album_open() {
            #[cfg(not(target_os = "android"))]
            if self.setup.is_some() {
                self.setup_screen(ui, screen);
            } else if self.album_on_top() {
                self.album_screen(ui, screen);
            } else if self.drawing.is_some() {
                self.drawing_screen(ui, screen);
            } else {
                self.atelier_screen(ui, screen);
            }
            #[cfg(target_os = "android")]
            if self.drawing.is_some() {
                self.drawing_screen(ui, screen);
            } else {
                self.atelier_screen(ui, screen);
            }
            #[cfg(not(target_os = "android"))]
            if self.setup.is_none() {
                self.show_quick(&ctx);
            }
            self.overlays(&ctx);
            self.draw_toasts(screen);
            self.announce(&ctx);
            self.ux.end(&ctx);
            self.echo();
            self.pace(&ctx);
            return;
        }
        // Pendant la visite, l'interface se montre sans réagir : seul Deco a la main.
        self.ux.fenced = self.tour.is_some() || self.trial.is_some() || self.door.is_some();
        self.ux.inert = self.visiting();
        let (whole, screen) = (screen, self.trial_room(screen));
        // Le curseur arrive sur l'écran, pas sur la barre du haut dessinée avant lui.
        self.top_bar(ui, screen);
        self.ux.first = None;
        let area = Rect::from_min_max(screen.min + vec2(44.0, 82.0), screen.max - vec2(44.0, 100.0));
        self.screen(ui, area);
        self.dock(ui, screen);
        self.title_pill(ui, screen);
        (self.ux.fenced, self.ux.inert) = (false, false);
        self.trial_band(ui, whole);
        self.tour_overlay(ui, screen);
        self.show_sheet(&ctx);
        self.show_display(&ctx);
        self.show_links(&ctx);
        self.ask_to_leave(&ctx);
        self.ask(&ctx);
        #[cfg(not(target_os = "android"))]
        self.show_quick(&ctx);
        if self.tour.is_none() {
            self.show_notes(&ctx);
        }
        self.show_pull(&ctx);
        self.overlays(&ctx);
        self.draw_opening(screen);
        self.draw_surprise(&ctx, screen);
        self.draw_door(&ctx, whole);
        self.draw_toasts(screen);
        self.announce(&ctx);
        #[cfg(not(target_os = "android"))]
        self.draw_pointer(ui, &ctx);
        self.ux.end(&ctx);
        self.echo();
        self.pace(&ctx);
    }
}

fn logo(ctx: &Context, engine: &Engine) -> Option<TextureHandle> {
    let img = ::image::load_from_memory(engine.logo).ok()?.into_rgba8();
    let img = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], &img);
    Some(ctx.load_texture(engine.id, img, TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear))))
}

/// La jaquette faite de la bannière de ce jeu : déjà photographiée, ou à photographier.
#[cfg(not(target_os = "android"))]
async fn photographed(key: String, rom: PathBuf, cache: PathBuf) -> Option<Event> {
    let file = covers::kept(&cache, &format!("bannière 2 {}", rom.display()));
    let work = move || match std::fs::read(&file) {
        Ok(png) => Some(Event::Cover(key, covers::prepare(&::image::load_from_memory(&png).ok()?)?)),
        Err(_) => Some(Event::Shoot(key, banner::Banner::open(&rom, langue::code())?, file)),
    };
    tokio::task::spawn_blocking(work).await.ok()?
}

/// Ces fils ne font qu'attendre le réseau ; un par cœur, c'est autant de mémoire pour rien.
fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    tokio::runtime::Builder::new_multi_thread().worker_threads(cores.clamp(2, 4)).enable_all().build()
}

/// Une panne de réseau : on redemandera dans une minute, si c'est encore à l'écran.
async fn forget(key: String) -> Event {
    tokio::time::sleep(Duration::from_secs(60)).await;
    Event::Forget(key)
}

/// Suit un jeu par son journal jusqu'à sa fin. Le temps de jeu ne compte pas la préparation.
#[cfg(not(target_os = "android"))]
fn follow(mut child: Child, log: &Path, mut progress: Progress, tell: impl Fn(Progress)) -> Event {
    let (mut at, mut since) = (0, Instant::now());
    loop {
        let status = child.try_wait();
        let mut text = vec![];
        // Seulement les lignes finies, sauf à la fin.
        if let Ok(mut f) = File::open(log)
            && f.seek(SeekFrom::Start(at)).and_then(|_| f.read_to_end(&mut text)).is_ok()
        {
            let whole = if matches!(status, Ok(None)) { text.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1) } else { text.len() };
            at += whole as u64;
            let before = progress.clone();
            String::from_utf8_lossy(&text[..whole]).lines().for_each(|l| progress.line(l));
            if !progress.playing {
                since = Instant::now();
            }
            if progress != before {
                tell(progress.clone());
            }
        }
        match status {
            Ok(None) => std::thread::sleep(Duration::from_millis(300)),
            Ok(Some(s)) => return Event::Exited { played: since.elapsed(), error: (!s.success()).then_some(progress.last) },
            Err(e) => return Event::Exited { played: since.elapsed(), error: Some(e.to_string()) },
        }
    }
}

/// Les polices de l'appareil pour les écritures que la nôtre n'a pas, normale et grasse : fichier, et place dans le fichier.
/// Leur nom change d'une distribution à l'autre : fontconfig, qu'elles ont toutes, dit laquelle sait écrire cette langue.
#[cfg(target_os = "linux")]
fn native_fonts(code: &str) -> Option<[(PathBuf, u32); 2]> {
    let lang = match code {
        "ru" | "ja" | "ko" => code,
        "zh" => "zh-cn",
        "zh-tw" => code,
        _ => return None,
    };
    let find = |weight: &str| {
        let out = engines::quiet("fc-match").args(["-f", "%{index} %{file}", &format!("sans:lang={lang}:weight={weight}")]).output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        let (index, file) = text.split_once(' ')?;
        // Les bits du haut choisissent une variante d'une police variable.
        Some((file.into(), index.parse::<u32>().ok()? & 0xFFFF))
    };
    Some([find("medium")?, find("bold")?])
}

/// Les polices de l'appareil pour les écritures que la nôtre n'a pas, normale et grasse : fichier, et place dans le fichier.
#[cfg(not(target_os = "linux"))]
fn native_fonts(code: &str) -> Option<[(PathBuf, u32); 2]> {
    let (medium, bold, index) = if cfg!(target_os = "android") {
        let cjk = "NotoSansCJK-Regular.ttc";
        match code {
            "ru" => ("Roboto-Regular.ttf", "Roboto-Regular.ttf", 0),
            "ja" => (cjk, cjk, 0),
            "ko" => (cjk, cjk, 1),
            "zh" => (cjk, cjk, 2),
            "zh-tw" => (cjk, cjk, 3),
            _ => return None,
        }
    } else {
        match code {
            "ru" => ("segoeui.ttf", "segoeuib.ttf", 0),
            "ja" => ("YuGothM.ttc", "YuGothB.ttc", 0),
            "ko" => ("malgun.ttf", "malgunbd.ttf", 0),
            "zh" => ("msyh.ttc", "msyhbd.ttc", 0),
            "zh-tw" => ("msjh.ttc", "msjhbd.ttc", 0),
            _ => return None,
        }
    };
    let dir = if cfg!(target_os = "android") { "/system/fonts".into() } else { Path::new(&std::env::var_os("WINDIR")?).join("Fonts") };
    Some([(dir.join(medium), index), (dir.join(bold), index)])
}

/// `choice` : 0 la nôtre, 1 celle du système, 2 celle du joueur, rangée dans `home`.
fn fonts(ctx: &Context, choice: u8, home: &Path) {
    let mut defs = FontDefinitions::default();
    let medium: &[u8] = include_bytes!("../assets/fonts/rounded_medium.ttf");
    let bold: &[u8] = include_bytes!("../assets/fonts/rounded_extrabold.ttf");
    for (name, bytes) in [("medium", medium), ("bold", bold)] {
        defs.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    let chosen = match choice {
        1 => native_fonts("ru").map(|[a, b]| [a, b].map(|(file, index)| (std::fs::read(file).unwrap_or_default(), index))),
        2 => std::fs::read(home.join("police.ttf")).ok().map(|b| [(b.clone(), 0), (b, 0)]),
        _ => None,
    };
    let chosen = chosen.filter(|all| all.iter().all(|(b, _)| perso::font_ok(b))).map(|all| {
        for (name, (bytes, index)) in ["choisie", "choisie grasse"].into_iter().zip(all) {
            defs.font_data.insert(name.into(), Arc::new(FontData { index, ..FontData::from_owned(bytes) }));
        }
    });
    // Les polices d'egui restent en secours pour les caractères absents.
    let mut fallback = defs.families[&FontFamily::Proportional].clone();
    // Celles d'egui n'ont pas tous les émojis que des amis s'envoient (dont la main de « Coucou ») ; Windows, si.
    #[cfg(windows)]
    let symbols = Path::new(&std::env::var_os("WINDIR").unwrap_or_default()).join("Fonts/seguisym.ttf");
    // Une police en noir et blanc qui a la main ; celles en couleurs ne se dessinent pas ici.
    #[cfg(not(windows))]
    let symbols = if cfg!(target_os = "android") { Vec::new() } else { engines::quiet("fc-list").args(["-f", "%{file}\n", ":charset=1f44b:color=false"]).output().map(|o| o.stdout).unwrap_or_default() };
    #[cfg(not(windows))]
    let symbols = Path::new(std::str::from_utf8(&symbols).unwrap_or_default().lines().next().unwrap_or_default());
    if let Ok(bytes) = std::fs::read(symbols) {
        defs.font_data.insert("symboles".into(), Arc::new(FontData::from_owned(bytes)));
        fallback.insert(0, "symboles".into());
    }
    for (family, name) in [(FontFamily::Proportional, "medium"), (FontFamily::Name("bold".into()), "bold")] {
        let own = native_fonts(langue::code()).and_then(|[normal, thick]| {
            let (file, index) = if name == "bold" { thick } else { normal };
            let name = format!("{name} du système");
            let bytes = std::fs::read(file).ok()?;
            defs.font_data.insert(name.clone(), Arc::new(FontData { index, ..FontData::from_owned(bytes) }));
            Some(name)
        });
        let first = chosen.map(|()| if name == "bold" { "choisie grasse" } else { "choisie" }.to_string());
        defs.families.insert(family, first.into_iter().chain([name.to_string()]).chain(own).chain(fallback.clone()).collect());
    }
    ctx.set_fonts(defs);
}

fn main() -> eframe::Result {
    #[cfg(windows)]
    window::only_windows_dlls();
    langue::follow();
    let dir = library::data_dir();
    let args: Vec<String> = std::env::args().collect();
    #[cfg(not(target_os = "android"))]
    if args.get(1).is_some_and(|a| a == install::UNINSTALL) {
        install::uninstall();
        return Ok(());
    }
    #[cfg(not(target_os = "android"))]
    if archive::work(&args).is_some() {
        return Ok(());
    }
    // Lancé avec Windows : la fenêtre attend, cachée, qu'on clique sur l'icône près de l'horloge.
    let hidden = cfg!(not(target_os = "android")) && args.get(1).is_some_and(|a| a == "--demarrage");
    #[cfg(not(target_os = "android"))]
    if let [_, flag, pid] = &std::env::args().collect::<Vec<_>>()[..]
        && flag == updating::AFTER
        && let Ok(pid) = pid.parse()
    {
        tray::wait_for(pid);
    }
    #[cfg(not(target_os = "android"))]
    if let Ok(exe) = updating::me()
        && updating::roll_back(&exe, updating::VERSION)
    {
        let _ = std::process::Command::new(exe).args([updating::BACK, updating::VERSION]).spawn();
        return Ok(());
    }
    #[cfg(not(target_os = "android"))]
    let Some(signal) = tray::only_one(&dir) else { return Ok(()) };
    let icon = egui::IconData { rgba: tray::logo(128), width: 128, height: 128 };
    let options = eframe::NativeOptions {
        #[cfg(target_os = "android")]
        android_app: android::app(),
        viewport: egui::ViewportBuilder::default().with_title("Decompii").with_app_id("decompii").with_icon(icon).with_inner_size([1280.0, 720.0]).with_min_inner_size([720.0, 440.0]).with_visible(!hidden),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Decompii",
        options,
        Box::new(move |cc| {
            std::fs::create_dir_all(&dir)?;
            #[cfg_attr(target_os = "android", allow(unused_mut))]
            let mut app = App::new(&cc.egui_ctx, #[cfg(not(target_os = "android"))] rfd::AsyncFileDialog::new().set_parent(cc), dir)?;
            #[cfg(not(target_os = "android"))]
            if let Some(get) = &cc.get_proc_address {
                // SAFETY: eframe vient de rendre le contexte de la fenêtre actif dans ce fil, et les noms finissent par zéro.
                app.camera = covers::Camera::new(|| unsafe { eframe::glow::Context::from_loader_function_cstr(|name| get(name)) });
                app.live = covers::Live::new(|| unsafe { eframe::glow::Context::from_loader_function_cstr(|name| get(name)) });
            }
            // Un PC console : ouvert en grand dès l'allumage.
            let console = hidden && app.cfg.console;
            app.cfg.big_picture |= console;
            // Sans icône près de l'horloge, plus rien ne la rouvrirait.
            let hidden = hidden && !console && app.stays();
            app.hidden = hidden;
            if hidden {
                // eframe montre la fenêtre après sa première image, quoi que dise `with_visible`.
                cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
            #[cfg(not(target_os = "android"))]
            {
                let wake = app.remote();
                tray::wait_for_others(signal, move || wake(Event::Open));
                let wake = app.remote();
                pad::watch_chord(move |call| {
                    wake(match call {
                        pad::Call::Menu => Event::Chord,
                        pad::Call::Capture => Event::Capture(false),
                        #[cfg(windows)]
                        pad::Call::CaptureKey => Event::Capture(true),
                    })
                });
            }
            Ok(Box::new(app))
        }),
    );
    #[cfg(not(target_os = "android"))]
    if result.is_ok() {
        updating::closed_cleanly();
    }
    #[cfg(not(target_os = "android"))]
    if let Err(e) = &result {
        // Sans console, une erreur de démarrage serait invisible.
        rfd::MessageDialog::new().set_title("Decompii").set_description(e.to_string()).set_level(rfd::MessageLevel::Error).show();
    }
    result
}
