//! Deco, la petite console qui fait visiter Decompii au premier démarrage : il marche sur le dock jusqu'au menu
//! dont il parle, l'ouvre derrière lui, et parle en bulles, avec sa petite voix.
use crate::{
    App, Tab,
    sounds::Cue,
    ui::{self, AMBER, CORAL, INK, IRIS, Kind, TEAL, paragraph, text},
};
use chrono::Datelike;
use eframe::egui::{Align2, Color32, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, pos2, vec2};
use std::{
    f32::consts::{PI, TAU},
    time::{Duration, Instant},
};

/// Lettres écrites par seconde dans la bulle.
const SPEED: f32 = 40.0;
/// Le temps qu'une bulle met à s'ouvrir avant les lettres, et la pause entre deux bulles.
const POP: f32 = 0.2;
const BREATH: f32 = 0.45;
/// Pas de Deco, en points par seconde.
const PACE: f32 = 520.0;

/// Où Deco se rend pour parler, et ce qui s'ouvre derrière lui.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    /// Au milieu, devant l'accueil.
    Center,
    Menu(Tab),
    /// Une rubrique des Réglages.
    Drawer(usize),
    /// Un onglet du Pass : le Pass, la boutique, les badges.
    Shelf(usize),
    /// Les thèmes, dans Personnaliser.
    Themes,
}

impl Place {
    /// Le menu du dock à côté duquel il se pose.
    fn tab(self) -> Option<Tab> {
        match self {
            Place::Center => None,
            Place::Menu(tab) => Some(tab),
            Place::Drawer(_) | Place::Themes => Some(Tab::Settings),
            Place::Shelf(_) => Some(Tab::Pass),
        }
    }
}

const PC: bool = !cfg!(target_os = "android");
/// La dernière version dont `pages` raconte les nouveautés : à qui l'a déjà vue, la fenêtre des notes s'ouvre à la place.
const TOLD: &str = "0.6.6";
/// La grande version juste avant : qui l'a manquée en entend aussi les nouveautés.
const BEFORE: &str = "0.6.5";

/// Ce que Deco raconte : la visite des nouveaux, ou les nouveautés, avec celles de la version d'avant si elle a été sautée.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Told {
    Visit,
    Latest,
    Both,
}

impl Told {
    /// `seen` : la dernière version lancée ici.
    pub fn since(seen: &str) -> Told {
        if seen == BEFORE { Told::Latest } else { Told::Both }
    }
}

/// Deco a-t-il quelque chose à dire à qui a lancé `seen` en dernier ? Une version de corrections n'ouvre que ses notes.
pub fn has_news(seen: &str) -> bool {
    seen.is_empty() || crate::updating::newer(TOLD, seen)
}

type Page = (Place, &'static str);

// Ce que Deco montre aux nouveaux comme à ceux qui mettent à jour.
fn home_page() -> Page {
    (Place::Menu(Tab::Home), tr!("Ici, c'est ton accueil, et il se décore ! Choisis « Modifier », puis « Ajouter » : des widgets, des dossiers et 38 tuiles de personnages t'attendent. Chaque case a sa taille, sa forme, sa couleur et son image."))
}

fn themes_page() -> Page {
    (Place::Themes, tr!("Voici les thèmes : ils changent les cadres, les icônes, le curseur et même la musique. 16 thèmes de jeux cultes sont gratuits. Tu peux aussi composer le tien, et garder plusieurs accueils."))
}

fn shop_page() -> Page {
    (Place::Shelf(1), tr!("En jouant, tu gagnes aussi des points. Dépense-les à la boutique : ses thèmes changent toutes les semaines, et tu peux les essayer avant. Jamais d'argent, seulement du jeu !"))
}

fn badges_page() -> Page {
    (Place::Shelf(2), tr!("Et voici la machine à capsules ! Elle cache 40 pin's, du plus commun au plus rare. Colle-les ensuite sur ton accueil, et pense à les dépoussiérer."))
}

fn drawing_page() -> Page {
    (Place::Menu(Tab::Friends), tr!("Tu peux dessiner pour tes amis, et ils peuvent continuer ton dessin. Quand ils ouvrent leur porte, visite leur accueil !"))
}

fn pad_page() -> Page {
    if PC {
        (Place::Center, tr!("Tout se fait à la manette, même écrire et éteindre le PC. Pour la télé, Big Picture affiche tout en grand : appuie sur F11 ou sur Select."))
    } else {
        (Place::Drawer(1), tr!("Choisis le rôle de chaque bouton, et essaie-les ici. Le mode léger, lui, économise la batterie."))
    }
}

fn links_page() -> Page {
    (Place::Center, tr!("Le bouton aux trois ondes ouvre les connexions : le Wi-Fi, le Bluetooth, le son et la luminosité, à la manette aussi."))
}

/// Ce que dit Deco, page après page : la visite complète des nouveaux, ou les nouveautés après une mise à jour.
fn pages(told: Told) -> Vec<Page> {
    let news = told != Told::Visit;
    let mut all = if news {
        let mut all = vec![
            (Place::Center, tr!("Me revoilà ! Decompii vient de changer de version, et j'ai plein de choses à te montrer. Tu me suis ?")),
            links_page(),
            (Place::Menu(Tab::Home), tr!("Sur l'accueil, garde le doigt ou le bouton appuyé sur une icône : tu la déplaces. Et « Affichage » change la disposition en un appui.")),
            (Place::Drawer(0), tr!("Des joueurs dessinent des icônes et des jaquettes sur iiDB. Ajoute ta clé ici, et tu les choisis sur la page de chaque jeu, dans « Modifier ».")),
        ];
        let before = [
            home_page(),
            themes_page(),
            shop_page(),
            badges_page(),
            drawing_page(),
            (Place::Menu(Tab::Games), tr!("Tes succès RetroAchievements ont leur page, dans Jeux. Elle montre aussi ceux qu'il te reste, les plus courants d'abord.")),
            (Place::Drawer(crate::screens::ENGINES_DRAWER), tr!("Deux consoles arrivent : la Super Nintendo et la NES. Leurs moteurs s'installent ici, une seule fois.")),
            pad_page(),
        ];
        if told == Told::Both {
            all.extend(before);
        }
        all.push((Place::Center, tr!("C'est tout pour cette fois ! La liste complète t'attend dans Réglages, Moteurs, sous « Nouveautés ». Amuse-toi bien !")));
        all
    } else {
        vec![
            (Place::Center, tr!("Salut ! Moi, c'est Deco. Bienvenue dans Decompii ! Je te fais visiter ?")),
            (
                Place::Drawer(crate::screens::ENGINES_DRAWER),
                if PC {
                    tr!("Ici, tes jeux Nintendo et Sega ne sont pas émulés : ils sont recompilés pour tourner directement sur ton PC. Les moteurs qui font ça s'installent ici, une seule fois.")
                } else {
                    tr!("Ici, tes jeux 3DS ne sont pas émulés : ils sont recompilés pour tourner directement sur cette console. Plus fluides, et plus économes en batterie !")
                },
            ),
            home_page(),
            (Place::Menu(Tab::Games), tr!("Dans Jeux, toute ta collection t'attend, avec ses jaquettes et ses bannières animées. Range-la comme tu veux !")),
            (Place::Menu(Tab::Games), tr!("Ouvre un jeu pour voir sa fiche. De là, tu le lances, tu regardes ses succès, et tu le mets dans tes favoris.")),
            (Place::Menu(Tab::Mods), tr!("Dans Mods, trouve de quoi transformer tes jeux, avec des images et une description. Un bouton suffit pour les installer.")),
            (Place::Menu(Tab::Music), tr!("Dans Musique, écoute les morceaux de tes jeux, et choisis ceux qui accompagnent les menus.")),
            (Place::Shelf(0), tr!("Dans Pass, chaque minute de jeu te fait avancer. Des défis changent tous les jours et toutes les semaines, et chaque palier débloque une récompense.")),
            shop_page(),
            badges_page(),
            (Place::Menu(Tab::Friends), tr!("Dans Amis, échange ton code avec tes amis pour vous voir en ligne, vous écrire et vous inviter à jouer.")),
            drawing_page(),
            themes_page(),
            links_page(),
            pad_page(),
            (Place::Center, tr!("Decompii se met à jour tout seul. À chaque grande nouveauté, je reviens te la montrer !")),
            (Place::Center, tr!("Dernière chose : il te faut un visage pour jouer avec tes amis. Créons ton Mii !")),
        ]
    };
    // La console n'a ni page Mods, ni moteurs à installer pour ces consoles.
    all.retain(|(place, _)| PC || *place != Place::Menu(Tab::Mods) && !(news && *place == Place::Drawer(crate::screens::ENGINES_DRAWER)));
    all
}

/// Une phrase par bulle : coupée après « . », « ! » ou « ? » suivis d'une espace, ou après leur forme chinoise et japonaise.
fn sentences(line: &str) -> Vec<&str> {
    let mut out = vec![];
    let mut start = 0;
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    for w in chars.windows(2) {
        if matches!(w[0].1, '.' | '!' | '?') && w[1].1 == ' ' || matches!(w[0].1, '。' | '！' | '？') {
            out.push(line[start..w[1].0].trim());
            start = w[1].0;
        }
    }
    out.push(line[start..].trim());
    out.retain(|s| !s.is_empty());
    out
}

/// Quand chaque bulle s'ouvre, en secondes depuis l'arrivée de Deco.
fn openings(parts: &[&str]) -> Vec<f32> {
    let mut at = 0.3;
    parts
        .iter()
        .map(|part| {
            let start = at;
            at += POP + part.chars().count() as f32 / SPEED + BREATH;
            start
        })
        .collect()
}

/// Où en est la visite.
pub struct Tour {
    page: usize,
    /// Les nouveautés après une mise à jour, plutôt que la visite complète.
    told: Told,
    /// Quand Deco est arrivé là où il parle ; rien tant qu'il marche.
    since: Option<Instant>,
    /// Où il est, en x ; `None` avant sa première image : il entre alors par la gauche.
    x: Option<f32>,
    /// Les lettres déjà dites sur cette page, pour sa voix, et les bulles déjà ouvertes, pour leur son.
    voiced: usize,
    popped: usize,
    /// Le temps passé à marcher, pour ses pas.
    walked: f32,
}

impl Tour {
    pub fn new(told: Told) -> Tour {
        Tour { page: 0, told, since: None, x: None, voiced: 0, popped: 0, walked: 0.0 }
    }

    /// Une autre page ; `None` après la dernière.
    pub fn turn(mut self, more: bool) -> Option<Tour> {
        match (more, self.page) {
            (true, p) if p + 1 >= pages(self.told).len() => return None,
            (true, _) => self.page += 1,
            (false, 0) => {}
            (false, _) => self.page -= 1,
        }
        (self.since, self.voiced, self.popped) = (None, 0, 0);
        Some(self)
    }

    /// Le temps depuis son arrivée.
    fn age(&self) -> f32 {
        self.since.map_or(-1.0, |s| s.elapsed().as_secs_f32())
    }
}

/// La posture de Deco à un instant : décalage, saut, écrasement, angle des bras (0 : à droite, positif vers le bas),
/// pas de marche, et où il regarde.
#[derive(Default)]
pub struct Pose {
    pub hop: f32,
    pub squash: f32,
    pub arms: [f32; 2],
    pub talk: bool,
    pub happy: bool,
    pub stride: f32,
    pub look: f32,
}

/// Les lettres dites après `age` secondes, et s'il parle encore.
pub fn sentences_voice(words: &str, age: f32) -> (usize, bool) {
    let all = words.chars().count();
    let typed = ((age * SPEED).max(0.0) as usize).min(all);
    (typed, age > 0.0 && typed < all)
}

/// Des confettis sur tout l'écran.
pub fn confetti(p: &Painter, screen: Rect, t: f32, accent: Color32) {
    for k in 0..40 {
        let fx = ((k as f32 * 12.9898).sin() * 43758.547).fract().abs();
        let phase = (t * (0.18 + fx * 0.12) + fx * 3.0) % 1.0;
        let at = pos2(screen.left() + fx * screen.width() + (t * 2.0 + k as f32).sin() * 10.0, screen.top() + phase * screen.height());
        let colors = [CORAL, AMBER, TEAL, IRIS, accent];
        p.rect_filled(Rect::from_center_size(at, vec2(8.0, 4.0 + (t * 6.0 + k as f32).sin().abs() * 6.0)), 1.5, colors[k % colors.len()]);
    }
}

/// Le chapeau du jour : bonnet en décembre, sorcière à Halloween, cotillon au Nouvel An.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hat {
    Santa,
    Witch,
    Party,
}

fn hat_of(month: u32, day: u32) -> Option<Hat> {
    match (month, day) {
        (12, 31) | (1, 1) => Some(Hat::Party),
        (12, _) => Some(Hat::Santa),
        (10, 25..) => Some(Hat::Witch),
        _ => None,
    }
}

/// `at` : le milieu du haut de sa coque.
fn hat(p: &Painter, at: Pos2, s: f32, t: f32, hat: Hat) {
    let sway = (t * 2.2).sin() * s * 0.015;
    let (half, tip, color, brim) = match hat {
        Hat::Santa => (0.2, vec2(s * 0.24 + sway, -s * 0.2), Color32::from_rgb(214, 48, 58), Color32::WHITE),
        Hat::Witch => (0.15, vec2(s * 0.05 + sway, -s * 0.34), Color32::from_rgb(70, 46, 110), AMBER),
        Hat::Party => (0.14, vec2(sway, -s * 0.3), TEAL, AMBER),
    };
    let (left, right, tip) = (at - vec2(half * s, 0.0), at + vec2(half * s, 0.0), at + tip);
    if hat == Hat::Santa {
        // Le haut du bonnet plie, puis retombe sur le côté.
        let bend = at + vec2(s * 0.06, -s * 0.27);
        p.add(Shape::convex_polygon(vec![left, bend, right], color, Stroke::NONE));
        p.add(Shape::convex_polygon(vec![bend, tip, right], color, Stroke::NONE));
        p.circle_filled(tip, s * 0.055, brim);
    } else {
        p.add(Shape::convex_polygon(vec![left, tip, right], color, Stroke::NONE));
    }
    let band = |wide: f32, tall: f32, color| p.rect_filled(Rect::from_center_size(at, vec2(wide * s, tall * s)), tall * s / 2.0, color);
    match hat {
        Hat::Santa => band(0.46, 0.08, brim),
        Hat::Witch => {
            band(0.62, 0.05, color);
            p.rect_filled(Rect::from_center_size(at - vec2(0.0, s * 0.045), vec2(s * 0.27, s * 0.035)), 0.0, brim)
        }
        Hat::Party => {
            for k in 1..4 {
                let c = at + (tip - at) * (k as f32 * 0.22);
                p.circle_filled(c, s * 0.022 * (1.2 - k as f32 * 0.2), CORAL);
            }
            p.circle_filled(tip, s * 0.045, brim)
        }
    };
}

/// Deco : une console de poche, son visage sur l'écran.
pub fn deco(p: &Painter, foot: Pos2, s: f32, t: f32, body: Color32, glow: Color32, pose: &Pose) {
    let bob = (t * 2.2).sin() * s * 0.015 + pose.stride.sin().abs() * s * 0.03;
    let up = pose.hop * s;
    p.add(Shape::ellipse_filled(foot, vec2(s * 0.3 * (1.0 - pose.hop.min(1.0) * 0.6), s * 0.045), Color32::from_black_alpha(80)));
    let squash = if pose.squash == 0.0 { 1.0 } else { pose.squash };
    let c = foot + vec2(0.0, -s * 0.42 - bob - up + s * 0.33 * (1.0 - squash));
    let shell = Rect::from_center_size(c, vec2(s * 0.62 * (2.0 - squash), s * 0.66 * squash));
    let dark = body.lerp_to_gamma(Color32::BLACK, 0.3);
    for (k, dx) in [-0.14f32, 0.14].into_iter().enumerate() {
        // En marche, un pied se lève pendant que l'autre pousse.
        let lift = if pose.stride != 0.0 { (pose.stride + k as f32 * PI).sin().max(0.0) * s * 0.06 } else { 0.0 };
        let fx = c.x + dx * s + if pose.stride != 0.0 { (pose.stride + k as f32 * PI).cos() * s * 0.04 * pose.look.signum() } else { 0.0 };
        p.rect_filled(Rect::from_center_size(pos2(fx, shell.bottom() + s * 0.025 - lift), vec2(s * 0.13, s * 0.07)), s * 0.035, dark);
    }
    let arm = Stroke::new(s * 0.045, dark);
    for (side, angle) in [(-1.0, pose.arms[0]), (1.0, pose.arms[1])] {
        let x = if side < 0.0 { shell.left() + s * 0.02 } else { shell.right() - s * 0.02 };
        let shoulder = pos2(x, c.y + s * 0.06);
        let hand = shoulder + vec2(angle.cos(), angle.sin()) * s * 0.17;
        p.line_segment([shoulder, hand], arm);
        p.circle_filled(hand, s * 0.04, body);
    }
    let today = chrono::Local::now();
    let worn = hat_of(today.month(), today.day());
    if worn.is_none() {
        let tip = pos2(c.x + s * 0.06 - pose.look * s * 0.05, shell.top() - s * 0.13);
        p.line_segment([pos2(c.x + s * 0.03, shell.top()), tip], Stroke::new(s * 0.018, dark));
        p.circle_filled(tip, s * 0.05 * (1.0 + (t * 4.0).sin().abs() * 0.25), glow.gamma_multiply(0.35));
        p.circle_filled(tip, s * 0.032, glow);
    }
    p.rect_filled(shell, s * 0.1, body);
    p.rect_filled(Rect::from_min_size(shell.min + vec2(s * 0.05, s * 0.025), vec2(s * 0.3, s * 0.03)), s * 0.015, Color32::from_white_alpha(60));
    if let Some(worn) = worn {
        hat(p, shell.center_top(), s, t, worn);
    }
    let screen = Rect::from_min_size(shell.min + vec2(s * 0.06, s * 0.07), vec2(shell.width() - s * 0.12, s * 0.34 * squash));
    p.rect_filled(screen, s * 0.05, INK);
    let eyes = screen.center() - vec2(0.0, s * 0.03) + vec2(pose.look * s * 0.03, 0.0);
    let blink = if (t % 3.7) < 0.13 { 0.12 } else { 1.0 };
    for dx in [-0.085, 0.085] {
        let e = eyes + vec2(dx * s, 0.0);
        if pose.happy {
            // Les yeux en accent circonflexe : ravi.
            p.line(vec![e + vec2(-s * 0.035, s * 0.015), e - vec2(0.0, s * 0.02), e + vec2(s * 0.035, s * 0.015)], Stroke::new(s * 0.018, Color32::WHITE));
        } else {
            p.add(Shape::ellipse_filled(e, vec2(s * 0.032, s * 0.048 * blink), Color32::WHITE));
        }
    }
    for dx in [-0.14, 0.14] {
        p.circle_filled(eyes + vec2(dx * s, s * 0.065), s * 0.022, CORAL.gamma_multiply(0.7));
    }
    let mouth = eyes + vec2(0.0, s * 0.085);
    if pose.talk {
        let open = 0.25 + (t * 17.0).sin().abs() * 0.75;
        p.add(Shape::ellipse_filled(mouth, vec2(s * 0.035, s * 0.03 * open + s * 0.006), CORAL));
    } else {
        let smile: Vec<Pos2> = (0..=10)
            .map(|k| {
                let a = TAU * (0.08 + 0.34 * k as f32 / 10.0);
                mouth + vec2(a.cos() * s * 0.045, a.sin() * s * 0.03 - s * 0.012)
            })
            .collect();
        p.line(smile, Stroke::new(s * 0.014, Color32::WHITE));
    }
    let under = pos2(c.x, screen.bottom() + (shell.bottom() - screen.bottom()) / 2.0);
    let cross = under - vec2(s * 0.15, 0.0);
    p.rect_filled(Rect::from_center_size(cross, vec2(s * 0.1, s * 0.032)), s * 0.008, dark);
    p.rect_filled(Rect::from_center_size(cross, vec2(s * 0.032, s * 0.1)), s * 0.008, dark);
    p.circle_filled(under + vec2(s * 0.12, s * 0.02), s * 0.026, glow);
    p.circle_filled(under + vec2(s * 0.18, -s * 0.025), s * 0.026, dark);
}

/// Deco qui fait coucou, ravi : pour l'écran d'installation.
pub fn wave(p: &Painter, foot: Pos2, s: f32, t: f32, body: Color32, glow: Color32) {
    let pose = Pose { arms: [2.3, -1.1 + (t * 9.0).sin() * 0.4], happy: (t % 4.0) > 2.0, hop: (t * 2.0).sin().max(0.0) * 0.04, ..Pose::default() };
    deco(p, foot, s, t, body, glow, &pose);
}

/// Une étincelle à quatre branches.
fn sparkle(p: &Painter, c: Pos2, r: f32, color: Color32) {
    p.add(Shape::ellipse_filled(c, vec2(r * 0.22, r), color));
    p.add(Shape::ellipse_filled(c, vec2(r, r * 0.22), color));
}

/// Un rebond qui dépasse un peu avant de se poser, de 0 à 1.
pub fn spring(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 + 2.7 * (x - 1.0).powi(3) + 1.7 * (x - 1.0).powi(2)
}

impl App {
    /// La visite, par-dessus l'interface dessinée juste avant : `screen` est l'écran qui porte le dock.
    pub fn tour_overlay(&mut self, ui: &mut Ui, screen: Rect) {
        let Some(mut tour) = self.tour.take() else { return };
        let keep = self.tour_frame(ui, screen, &mut tour);
        if keep {
            self.tour = Some(tour);
        } else {
            self.end_tour(tour.told != Told::Visit);
        }
    }

    pub fn turn_tour(&mut self, more: bool) {
        let Some(tour) = self.tour.take() else { return };
        let news = tour.told != Told::Visit;
        self.tour = tour.turn(more);
        if self.tour.is_none() {
            self.end_tour(news);
        }
    }

    /// Fin de la visite : retour à l'accueil, puis, pour un nouveau, la création du Mii.
    fn end_tour(&mut self, news: bool) {
        self.tour = None;
        (self.shop, self.drawer) = (0, 0);
        self.switch(Tab::Home);
        if !news {
            self.open_atelier(true);
        }
    }

    /// Ouvre derrière Deco ce dont il parle, s'il n'y est pas déjà.
    fn tour_shows(&mut self, place: Place) {
        let tab = place.tab().unwrap_or(Tab::Home);
        let there = self.tab == tab
            && match place {
                Place::Drawer(d) => self.drawer == d && !self.styling,
                Place::Shelf(s) => self.shop == s,
                Place::Themes => self.styling && self.style_page == 0,
                _ => true,
            };
        if there {
            return;
        }
        match place {
            Place::Drawer(d) => self.open_drawer(d, None),
            Place::Shelf(s) => {
                self.switch(tab);
                self.shop = s;
            }
            Place::Themes => {
                self.switch(tab);
                (self.styling, self.style_page) = (true, 0);
            }
            _ => self.switch(tab),
        }
    }

    fn tour_frame(&mut self, ui: &mut Ui, screen: Rect, tour: &mut Tour) -> bool {
        let pal = self.ux.pal;
        let all = pages(tour.told);
        let (place, line) = all[tour.page.min(all.len() - 1)];
        let tab = place.tab();
        let p = ui.painter().clone();
        let t = ui.input(|i| i.time) as f32;
        let dt = ui.input(|i| i.stable_dt).min(0.1);
        // Rien derrière ne réagit : seuls ses boutons comptent.
        ui.interact(screen, Id::unique("visite"), Sense::click());

        // Le menu dont il parle s'ouvre derrière lui ; son icône du dock reste en lumière.
        if tour.since.is_some() {
            self.tour_shows(place);
        }
        // Le curseur reste sur « Suivant » : ailleurs, il serait sur un bouton caché derrière le voile.
        self.ux.first = Some(Id::unique("visite suivante"));
        if ui.memory(|m| m.focused()).is_some_and(|f| ![Id::unique("visite suivante"), Id::unique("passer visite")].contains(&f)) {
            self.ux.refocus = self.ux.first;
        }
        let spot = tab.and_then(|tab| self.dock_cell(screen, tab));
        let veil = Color32::from_black_alpha(130);
        match spot {
            Some(cell) => {
                let hole = cell.expand(8.0);
                for r in [
                    Rect::from_min_max(screen.min, pos2(screen.right(), hole.top())),
                    Rect::from_min_max(pos2(screen.left(), hole.bottom()), screen.max),
                    Rect::from_min_max(pos2(screen.left(), hole.top()), pos2(hole.left(), hole.bottom())),
                    Rect::from_min_max(pos2(hole.right(), hole.top()), pos2(screen.right(), hole.bottom())),
                ] {
                    p.rect_filled(r, 0.0, veil);
                }
                let color = crate::tabs().iter().find(|x| Some(x.0) == tab).map_or(pal.accent, |x| x.4);
                p.rect_stroke(hole.expand((t * 4.0).sin().abs() * 4.0), 20.0, Stroke::new(3.0, color), eframe::egui::StrokeKind::Outside);
            }
            None => {
                p.rect_filled(screen, 0.0, veil);
            }
        }

        // Il marche sur le dock jusqu'à sa place ; au début, il entre par la gauche.
        let s = (screen.height() * 0.22).clamp(110.0, 180.0);
        let ground = self.dock_cell(screen, Tab::Home).map_or(screen.bottom() - 90.0, |c| c.top() - 14.0);
        let goal = match spot {
            // À côté de l'icône, pour ne pas la cacher.
            Some(cell) => (cell.center().x + if cell.center().x > screen.center().x { -s * 0.55 } else { s * 0.55 }).clamp(screen.left() + s * 0.4, screen.right() - s * 0.4),
            None => screen.center().x - s * 1.2,
        };
        let x = tour.x.get_or_insert(screen.left() - s);
        let gap = goal - *x;
        let walking = gap.abs() > 2.0;
        if walking {
            *x += gap.signum() * (PACE * dt).min(gap.abs());
            tour.since = None;
            let before = (tour.walked * 7.0 / PI) as i32;
            tour.walked += dt;
            if (tour.walked * 7.0 / PI) as i32 != before {
                self.sound(Cue::Step);
            }
        } else if tour.since.is_none() {
            tour.since = Some(Instant::now());
            self.sound(Cue::Land);
            // Entrée ou A fait avancer, pas passer la visite.
            self.ux.refocus = Some(Id::unique("visite suivante"));
        }
        let foot = pos2(*x, ground);
        let age = tour.age();

        let parts = sentences(line);
        let opens = openings(&parts);
        let typed = |i: usize| (((age - opens[i] - POP) * SPEED).max(0.0) as usize).min(parts[i].chars().count());
        let open = (0..parts.len()).filter(|&i| age >= opens[i]).count();
        let talking = (0..open).any(|i| typed(i) < parts[i].chars().count());
        let done = age >= opens[parts.len() - 1] + POP + parts[parts.len() - 1].chars().count() as f32 / SPEED;

        // Sa voix : un petit son toutes les deux lettres, plus ou moins aigu selon la lettre ; et un « pop » par bulle.
        if open > tour.popped {
            tour.popped = open;
            self.sound(Cue::Pop);
        }
        let spoken: Vec<char> = (0..open).flat_map(|i| parts[i].chars().take(typed(i)).collect::<Vec<_>>()).filter(|c| c.is_alphanumeric()).collect();
        if spoken.len() >= tour.voiced + 2 {
            tour.voiced = spoken.len();
            let c = spoken[spoken.len() - 1] as u32;
            self.sound(Cue::Voice((c % 7) as u8));
        }

        let (down_l, down_r, up_l, up_r) = (2.3, 0.85, -2.3, -0.85);
        let mut pose = Pose { arms: [down_l, down_r], talk: talking, happy: !talking && done, look: if walking { gap.signum() } else { 0.0 }, ..Pose::default() };
        if walking {
            pose.stride = tour.walked * 14.0;
            pose.arms = [2.0 + pose.stride.sin() * 0.5, 1.1 - pose.stride.sin() * 0.5];
        } else {
            // Un petit saut à l'arrivée.
            let land = (age / 0.4).min(1.0);
            pose.hop = (land * PI).sin() * 0.12;
            pose.squash = 1.0 - (1.0 - land) * 0.12;
            match (tour.page, place) {
                (0, _) => pose.arms = [down_l, -1.1 + (t * 9.0).sin() * 0.4],
                (_, Place::Drawer(crate::screens::ENGINES_DRAWER) | Place::Shelf(_) | Place::Themes) => {
                    pose.arms = [up_l + (t * 3.0).sin() * 0.15, up_r - (t * 3.0).sin() * 0.15];
                    for k in 0..6 {
                        let phase = (t * 0.6 + k as f32 / 6.0) % 1.0;
                        let a = k as f32 * TAU / 6.0 + t * 0.8;
                        let at = foot - vec2(0.0, s * 0.5) + vec2(a.cos(), a.sin() * 0.8) * s * (0.55 + phase * 0.15);
                        sparkle(&p, at, s * 0.06 * (phase * PI).sin(), AMBER);
                    }
                }
                // Il montre l'icône du doigt.
                (_, Place::Menu(Tab::Home | Tab::Games | Tab::Mods)) => pose.arms = if spot.is_some_and(|c| c.center().x > foot.x) { [down_l, 0.5] } else { [2.6, down_r] },
                (_, Place::Menu(Tab::Music)) => {
                    pose.look = (t * 4.0).sin() * 0.5;
                    pose.hop = (t * 8.0).sin().abs() * 0.05;
                    pose.arms = [2.0 + (t * 8.0).sin() * 0.7, 1.1 - (t * 8.0).sin() * 0.7];
                    for k in 0..4 {
                        let phase = (t * 0.4 + k as f32 / 4.0) % 1.0;
                        let at = foot + vec2((k as f32 - 1.5) * s * 0.28 + (t * 3.0 + k as f32).sin() * s * 0.05, -s * (0.6 + phase * 0.8));
                        ui::icon(&p, at, s * 0.05, ui::Icon::Note, CORAL.gamma_multiply(1.0 - phase));
                    }
                }
                (_, Place::Menu(Tab::Friends)) => {
                    pose.happy = true;
                    pose.arms = [up_l, up_r];
                    for k in 0..5 {
                        let phase = (t * 0.35 + k as f32 / 5.0) % 1.0;
                        let at = foot + vec2((k as f32 - 2.0) * s * 0.22 + (t * 2.0 + k as f32).sin() * s * 0.04, -s * (0.55 + phase * 0.85));
                        ui::heart(&p, at, s * 0.045, CORAL.gamma_multiply((1.0 - phase) * 0.9));
                    }
                }
                (_, Place::Drawer(_)) => {
                    // Il réfléchit, la main sous le menton ; trois points montent.
                    pose.arms = [down_l, -2.6];
                    for k in 0..3 {
                        let on = ((t * 2.0) as usize % 4) > k;
                        p.circle_filled(foot + vec2(s * (0.3 + k as f32 * 0.08), -s * (1.0 + k as f32 * 0.07)), s * 0.02 * (1.0 + k as f32 * 0.4), pal.text.gamma_multiply(if on { 0.9 } else { 0.25 }));
                    }
                }
                _ => {
                    pose.happy = !talking;
                    pose.hop = (t * 5.0).sin().abs() * 0.15;
                    pose.arms = [up_l, up_r];
                    confetti(&p, screen, t, pal.accent);
                }
            }
        }
        deco(&p, foot, s, t, pal.accent, pal.second, &pose);

        // Ses bulles, au-dessus de lui : la plus récente en bas, les autres remontent et pâlissent.
        let width = (screen.width() - 60.0).min(540.0);
        let left = (foot.x - 70.0).min(screen.right() - 24.0 - width).max(screen.left() + 24.0);
        let floor = foot.y - s * 1.12;
        let mut bottom = floor;
        let mut newest = None;
        // Deux bulles à la fois : la nouvelle, et la précédente qui s'efface.
        for (rank, i) in (0..open).rev().take(2).enumerate() {
            let size = paragraph(&p, pos2(left, 0.0), parts[i], 21.0, false, Color32::TRANSPARENT, width - 48.0, 5).size();
            let height = size.y + 34.0 + if i == 0 { 22.0 } else { 0.0 };
            let goal = bottom - height;
            let y = ui.ctx().animate_value_with_time(Id::unique(("bulle", tour.page, i)), goal, 0.25);
            bottom = goal - 12.0;
            let k = spring((age - opens[i]) / POP);
            let fade = if rank == 0 { 1.0 } else { 0.55 };
            let bubble = Rect::from_min_size(pos2(left, y), vec2((size.x + 48.0).max(140.0), height));
            let tail = pos2(foot.x.clamp(bubble.left() + 30.0, bubble.right() - 30.0), bubble.bottom());
            // La bulle s'ouvre depuis sa pointe, côté Deco.
            let grown = Rect::from_min_max(tail + (bubble.left_top() - tail) * k, tail + (bubble.right_bottom() - tail) * k);
            let fill = pal.plate[0].lerp_to_gamma(pal.bg[1], 1.0 - fade);
            if rank == 0 {
                p.add(Shape::convex_polygon(vec![tail + vec2(-14.0, -2.0) * k, tail + vec2(4.0, 26.0) * k, tail + vec2(14.0, -2.0) * k], fill, Stroke::NONE));
                newest = Some(bubble);
            }
            p.rect_filled(grown, 24.0 * k, fill);
            if k > 0.95 {
                let mut y = bubble.top() + 17.0;
                if i == 0 {
                    text(&p, pos2(bubble.left() + 24.0, y), Align2::LEFT_TOP, "Deco", 14.0, true, pal.ink(pal.second), 200.0);
                    y += 22.0;
                }
                let said: String = parts[i].chars().take(typed(i)).collect();
                paragraph(&p, pos2(bubble.left() + 24.0, y), &said, 21.0, false, pal.text.gamma_multiply(fade.max(0.6)), width - 48.0, 5);
            }
        }

        // En haut à droite : les pages, et de quoi passer la visite ; sous la dernière bulle, « Suivant ».
        let corner = pos2(screen.right() - 30.0, screen.top() + 96.0);
        p.rect_filled(Rect::from_min_max(corner + vec2(-440.0, -10.0), corner + vec2(14.0, 74.0)), 20.0, pal.bg[1].gamma_multiply(0.92));
        for i in 0..all.len() {
            let at = corner + vec2(-180.0 - (all.len() - 1 - i) as f32 * 16.0, 20.0);
            p.circle_filled(at, if i == tour.page { 5.5 } else { 4.0 }, if i == tour.page { pal.accent } else { Color32::from_white_alpha(90) });
        }
        let last = tour.page + 1 == all.len();
        let mut keep = true;
        // « Suivant » à côté de la dernière bulle, du côté où il y a la place.
        let next = match newest {
            Some(b) if b.right() + 172.0 < screen.right() => Rect::from_min_size(pos2(b.right() + 14.0, b.bottom() - 42.0), vec2(150.0, 42.0)),
            Some(b) => Rect::from_min_size(pos2(b.left() - 164.0, b.bottom() - 42.0), vec2(150.0, 42.0)),
            None => Rect::from_center_size(pos2(foot.x + s * 0.6, floor - 30.0), vec2(150.0, 42.0)),
        };
        let label = match last && done {
            true if tour.told != Told::Visit => tr!("C'est parti !"),
            true => tr!("Créer mon Mii"),
            false => tr!("Suivant"),
        };
        if !walking && self.ux.button(ui, next, Id::unique("visite suivante"), label, Kind::Primary) {
            if !done {
                // Un appui pendant qu'il parle fait tout dire d'un coup.
                tour.since = tour.since.map(|s| s - Duration::from_secs(120));
                tour.voiced = usize::MAX / 2;
            } else if last {
                keep = false;
            } else if let Some(t) = std::mem::replace(tour, Tour::new(tour.told)).turn(true) {
                *tour = t;
            }
        }
        if tour.voiced > usize::MAX / 4 {
            tour.voiced = spoken.len();
        }
        let skip = Rect::from_min_max(corner + vec2(-150.0, 0.0), corner + vec2(0.0, 40.0));
        if !last && self.ux.button(ui, skip, Id::unique("passer visite"), tr!("Passer"), Kind::Plain) {
            keep = false;
        }
        text(&p, pos2(screen.right() - 30.0, skip.bottom() + 14.0), Align2::RIGHT_TOP, self.tour_hint(), 14.0, true, Color32::from_white_alpha(200), 420.0);
        // Une fois tout dit, Deco attend : la cadence du repos suffit (voir `App::pace`).
        if walking || !done {
            ui.ctx().request_repaint();
        }
        keep
    }

    fn tour_hint(&self) -> &'static str {
        if self.pad.used { tr!("A : continuer  ·  LB / RB : page") } else { tr!("Entrée : continuer  ·  PgUp / PgDn : page") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_bubble_per_sentence() {
        assert_eq!(sentences("Salut ! Moi, c'est Deco. Je te fais visiter ?"), ["Salut !", "Moi, c'est Deco.", "Je te fais visiter ?"]);
        assert_eq!(sentences("3.5 ou 3. Non"), ["3.5 ou 3.", "Non"]);
        let opens = openings(&["ab", "cd"]);
        assert!(opens[1] > opens[0] + 2.0 / SPEED);
    }

    #[test]
    fn deco_dresses_for_the_day() {
        assert_eq!([(12, 23), (12, 31), (1, 1), (1, 2), (10, 24), (10, 31)].map(|(m, d)| hat_of(m, d)), [Some(Hat::Santa), Some(Hat::Party), Some(Hat::Party), None, None, Some(Hat::Witch)]);
    }

    #[test]
    fn the_tour_ends_after_its_last_page() {
        for told in [Told::Visit, Told::Latest, Told::Both] {
            let last = pages(told).len() - 1;
            let mut tour = Some(Tour::new(told));
            for _ in 0..last {
                tour = tour.and_then(|t| t.turn(true));
            }
            let tour = tour.expect("encore une page");
            assert_eq!((tour.page, tour.told), (last, told));
            assert_eq!(tour.turn(false).map(|t| t.page), Some(last - 1));
            assert!(Tour::new(told).turn(false).is_some_and(|t| t.page == 0));
            let mut end = Tour::new(told);
            end.page = last;
            assert!(end.turn(true).is_none());
        }
    }

    #[test]
    fn newcomers_hear_more_than_players_who_update() {
        assert!(has_news("") && has_news("0.6.4") && has_news(BEFORE) && !has_news(TOLD) && !has_news("0.6.7"));
        assert_eq!([Told::since(BEFORE), Told::since("0.6.4"), Told::since("")], [Told::Latest, Told::Both, Told::Both]);
        assert!(pages(Told::Visit).len() > pages(Told::Both).len() && pages(Told::Both).len() > pages(Told::Latest).len());
        // Le panneau des pages, en haut à droite, tient dix-sept points.
        assert!(pages(Told::Visit).len() <= 17);
        assert_eq!(sentences("やあ！ぼくはDeco。見て"), ["やあ！", "ぼくはDeco。", "見て"]);
    }
}
