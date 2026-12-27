//! L'atelier du Mii, et l'accueil du premier démarrage qui y mène pas à pas.
use crate::{
    App, Pick, Tab,
    langue::t,
    mii::{self, Field, Mii},
    ui::{self, CORAL, Kind, TEAL, gradient, paragraph, text},
};
use eframe::egui::{Align2, Color32, Id, Key, Painter, Pos2, Rect, ScrollArea, Stroke, StrokeKind, Ui, UiBuilder, pos2, vec2};
use std::time::{Duration, Instant};

/// Partie du portrait montrée sur les vignettes : tout, ou seulement le trait choisi.
const ALL: [f32; 4] = [0.13, 0.1, 0.87, 0.84];
const FACE: [f32; 4] = [0.24, 0.26, 0.76, 0.78];
/// Le corps entier n'occupe que le milieu de son image.
const BODY: [f32; 4] = [0.18, 0.31, 0.82, 0.95];
const LOW: [f32; 4] = [0.32, 0.46, 0.68, 0.82];

struct Step {
    name: &'static str,
    title: &'static str,
    help: &'static str,
    shapes: &'static [(Field, [f32; 4])],
    colors: &'static [(Field, &'static [u32])],
    fine: &'static [Field],
}

const HAIR_INKS: &[u32] = &[0x2D2828, 0x402010, 0x5C180A, 0x7C3A14, 0x787880, 0x4E3E10, 0x885818, 0xD0A04A];
const FAVOURITES: &[u32] = &[0xD21E14, 0xFF6E19, 0xFFD820, 0x78D220, 0x007830, 0x0A48B4, 0x3CAADE, 0xF55A7D, 0x7328AD, 0x483818, 0xE0E0E0, 0x181814];
const SKINS: &[u32] = &[0xFFD3AD, 0xFFB66B, 0xDE7942, 0xFFAA8C, 0xAD5129, 0x632C18];

const STEPS: [Step; 9] = [
    Step {
        name: later!("Toi"),
        title: later!("Qui es-tu ?"),
        help: later!("Écris ton nom : tes amis et tes jeux 3DS le verront. Choisis ensuite ta couleur préférée et ta silhouette."),
        shapes: &[],
        colors: &[(mii::FAVOURITE, FAVOURITES)],
        fine: &[mii::SEX, mii::HEIGHT, mii::BUILD],
    },
    Step {
        name: later!("Visage"),
        title: later!("La forme de ton visage"),
        help: later!("Choisis le contour le plus proche du tien, puis ton teint."),
        shapes: &[(mii::FACE, ALL)],
        colors: &[(mii::SKIN, SKINS)],
        fine: &[mii::WRINKLES, mii::MAKEUP],
    },
    Step {
        name: later!("Cheveux"),
        title: later!("Ta coiffure"),
        help: later!("Il y en a 132, comme sur 3DS : fais défiler la liste jusqu'à trouver la tienne."),
        shapes: &[(mii::HAIR, ALL)],
        colors: &[(mii::HAIR_COLOR, HAIR_INKS)],
        fine: &[mii::HAIR_FLIP],
    },
    Step {
        name: later!("Yeux"),
        title: later!("Tes yeux"),
        help: later!("Choisis leur forme et leur couleur. Les boutons − et + les déplacent et changent leur taille."),
        shapes: &[(mii::EYES, FACE)],
        colors: &[(mii::EYE_COLOR, &[0x101010, 0x6C7070, 0x663C2C, 0x606030, 0x4654A8, 0x387058])],
        fine: &[mii::EYE_Y, mii::EYE_GAP, mii::EYE_SIZE, mii::EYE_STRETCH, mii::EYE_TURN],
    },
    Step {
        name: later!("Sourcils"),
        title: later!("Tes sourcils"),
        help: later!("Ils changent beaucoup l'expression : essaie de les incliner ou de les remonter."),
        shapes: &[(mii::BROWS, FACE)],
        colors: &[(mii::BROW_COLOR, HAIR_INKS)],
        fine: &[mii::BROW_Y, mii::BROW_GAP, mii::BROW_SIZE, mii::BROW_STRETCH, mii::BROW_TURN],
    },
    Step { name: later!("Nez"), title: later!("Ton nez"), help: later!("Choisis sa forme, puis place-le."), shapes: &[(mii::NOSE, LOW)], colors: &[], fine: &[mii::NOSE_Y, mii::NOSE_SIZE] },
    Step {
        name: later!("Bouche"),
        title: later!("Ta bouche"),
        help: later!("Un sourire, une moue… choisis sa forme et la couleur des lèvres."),
        shapes: &[(mii::MOUTH, LOW)],
        colors: &[(mii::MOUTH_COLOR, &[0xD85208, 0xB80C0C, 0xF54848, 0xF09A74, 0x8C5040])],
        fine: &[mii::MOUTH_Y, mii::MOUTH_SIZE, mii::MOUTH_STRETCH],
    },
    Step {
        name: later!("Barbe"),
        title: later!("Moustache et barbe"),
        help: later!("Rien à faire si tu n'en as pas : passe à la suite."),
        shapes: &[(mii::MOUSTACHE, LOW), (mii::BEARD, LOW)],
        colors: &[(mii::BEARD_COLOR, HAIR_INKS)],
        fine: &[mii::MOUSTACHE_Y, mii::MOUSTACHE_SIZE],
    },
    Step {
        name: later!("Lunettes"),
        title: later!("Lunettes et grain de beauté"),
        help: later!("Les derniers détails. Tu pourras tout retoucher plus tard en cliquant sur ton visage, en haut à droite."),
        shapes: &[(mii::GLASSES, FACE)],
        colors: &[(mii::GLASSES_COLOR, &[0x181818, 0x603810, 0xA81008, 0x203068, 0xA86000, 0x787068])],
        fine: &[mii::GLASSES_Y, mii::GLASSES_SIZE, mii::MOLE, mii::MOLE_SIZE, mii::MOLE_X, mii::MOLE_Y],
    },
];
const DONE: usize = STEPS.len() + 1;

pub struct Atelier {
    mii: Mii,
    name: String,
    /// 0 : bienvenue ; de 1 à 9 : les étapes ; 10 : c'est prêt.
    step: usize,
    guided: bool,
    /// Le joueur avait déjà un Mii dans ctrnative.
    known: bool,
    /// Dernier portrait dessiné, gardé à l'écran pendant que le suivant arrive.
    shown: String,
    /// Celui d'avant, qui s'efface sous le nouveau, et depuis quand.
    fading: Option<(String, Instant)>,
    asked: (String, Instant),
    /// Les derniers portraits montrés, gardés en mémoire : revenir sur un choix le remontre aussitôt.
    kept: std::collections::VecDeque<String>,
}

/// Portraits de 512 points gardés au plus (un mégaoctet chacun).
const KEPT: usize = 24;

fn ink(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

fn uv([x0, y0, x1, y1]: [f32; 4]) -> Rect {
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

impl App {
    /// La clé de l'image d'un Mii, demandée au besoin.
    pub fn want_mii(&mut self, look: &str, pose: &str, width: u32) -> String {
        self.ask_mii(look, pose, width, true)
    }

    /// `queued` faux : le grand aperçu passe devant les vignettes, qui peuvent être plus de cent.
    fn ask_mii(&mut self, look: &str, pose: &str, width: u32, queued: bool) -> String {
        let key = format!("mii:{pose}:{width}:{look}");
        if self.cfg.fetch_covers && !self.covers.contains_key(&key) {
            self.fetch_picture(key.clone(), vec![mii::picture_url(look, pose, width)], None, queued);
        }
        key
    }

    /// Le visage d'un joueur : son Mii, ou à défaut celui tiré de sa clé.
    pub fn portrait(&mut self, p: &Painter, c: Pos2, r: f32, seed: &[u8; 32], look: Option<&str>, dim: bool) {
        let key = look.map(|l| self.want_mii(l, "face", 270));
        let Some(Some(image)) = key.and_then(|k| self.covers.get(&k)) else { return ui::avatar(p, c, r, seed, dim) };
        p.circle(c, r, self.ux.pal.plate[0], Stroke::new(1.0, self.ux.pal.edge));
        let tint = if dim { Color32::from_white_alpha(120) } else { Color32::WHITE };
        ui::picture(p, Rect::from_center_size(c, vec2(2.0 * r, 2.0 * r)), r, image.tex.id(), uv(ALL), tint);
    }

    pub fn open_atelier(&mut self, guided: bool) {
        let name = match &self.mii {
            Some(mii) if !mii.name().is_empty() => mii.name(),
            None if ["Joueur", tr!("Joueur")].contains(&self.cfg.name.as_str()) => String::new(),
            _ => self.cfg.name.clone(),
        };
        let mii = self.mii.clone().unwrap_or_else(Mii::generic);
        let asked = (String::new(), Instant::now());
        self.atelier = Some(Atelier { name, step: usize::from(!guided), guided, known: self.mii.is_some(), shown: String::new(), fading: None, asked, mii, kept: Default::default() });
        self.ux.refocus = None;
        self.ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
    }

    /// Page précédente ou suivante, sans jamais sortir de l'atelier.
    pub fn turn_atelier(&mut self, more: bool) {
        if let Some(a) = self.atelier.as_mut().filter(|a| (1..DONE).contains(&a.step)) {
            a.step = if more { (a.step + 1).min(STEPS.len()) } else { (a.step - 1).max(1) };
        }
    }

    pub fn leave_atelier(&mut self) {
        let Some(a) = &mut self.atelier else { return };
        if a.guided && a.step > 0 && a.step < DONE {
            a.step -= 1;
        } else if !a.guided || a.step == DONE {
            self.close_atelier();
        }
    }

    fn close_atelier(&mut self) {
        self.atelier = None;
        // Les essais n'ont plus à occuper la mémoire ; les visages affichés se relisent du disque.
        self.covers.retain(|k, _| !k.starts_with("mii:"));
        if !self.cfg.welcomed {
            self.cfg.welcomed = true;
            self.save();
        }
        self.ux.refocus = None;
        self.ctx.memory_mut(|m| m.focused().map(|id| m.surrender_focus(id)));
    }

    /// Enregistre le Mii pour Decompii, les amis et tous les jeux 3DS de ctrnative.
    fn keep_mii(&mut self, a: &mut Atelier) -> bool {
        let name = a.name.trim();
        if !name.is_empty() {
            self.cfg.name = name.into();
        }
        a.mii.set_name(&self.cfg.name);
        if let Err(e) = mii::save(&a.mii) {
            self.toast(tr!("Mii non enregistré : {0}", e));
            return false;
        }
        self.mii = Some(a.mii.clone());
        self.save();
        self.tell_friends();
        true
    }

    /// Un seul nom partout : le pseudo changé dans « Amis » est aussi celui du Mii.
    pub fn rename_mii(&mut self) {
        let Some(mii) = &mut self.mii else { return };
        mii.set_name(&self.cfg.name);
        if let Err(e) = mii::save(mii) {
            self.toast(tr!("Mii non enregistré : {0}", e));
        }
    }

    pub fn import_mii(&mut self, path: &std::path::Path) {
        let Some(a) = &mut self.atelier else { return };
        // La base d'une console fait 300 Ko : au-delà de 4 Mo, ce n'est pas un Mii.
        let read = std::fs::metadata(path).and_then(|m| if m.len() > 4 << 20 { Ok(vec![]) } else { std::fs::read(path) });
        match read.map_err(|e| e.to_string()).and_then(|data| Mii::import(&data)) {
            Ok(mii) => {
                (a.name, a.mii) = (mii.name(), mii);
                a.step = a.step.max(1);
                self.toast(tr!("Mii importé : retouche-le ou termine"));
            }
            Err(e) => self.toast(e),
        }
    }

    pub fn atelier_screen(&mut self, ui: &mut Ui, screen: Rect) {
        let Some(mut a) = self.atelier.take() else { return };
        let area = Rect::from_min_max(screen.min + vec2(44.0, 30.0), screen.max - vec2(44.0, 30.0));
        let stay = match a.step {
            0 => self.welcome_page(ui, area, &mut a),
            DONE => self.ready_page(ui, area, &mut a),
            _ => self.edit_page(ui, area, &mut a),
        };
        self.atelier = Some(a);
        if !stay {
            self.close_atelier();
        }
    }

    /// Le Mii en grand. Une demande ne part qu'après une courte pause : parcourir une liste n'en envoie pas une par cran.
    fn model(&mut self, p: &Painter, r: Rect, a: &mut Atelier, pose: &str) {
        let key = format!("mii:{pose}:512:{}", a.mii.look());
        if a.asked.0 != key {
            a.asked = (key.clone(), Instant::now());
        }
        // Une courte pause : une liste parcourue vite n'envoie pas une demande par cran, mais un choix se voit presque aussitôt.
        if a.asked.1.elapsed() > Duration::from_millis(80) {
            self.ask_mii(&a.mii.look(), pose, 512, false);
        }
        if matches!(self.covers.get(&key), Some(Some(_))) && a.shown != key {
            let old = std::mem::replace(&mut a.shown, key.clone());
            if let Some((older, _)) = a.fading.replace((old, Instant::now())) {
                self.keep_portrait(a, older);
            }
        }
        // Le nouveau Mii apparaît en fondu sur l'ancien, avec un petit rebond.
        const FADE: f32 = 0.22;
        let t = a.fading.as_ref().map_or(1.0, |(_, since)| (since.elapsed().as_secs_f32() / FADE).min(1.0));
        if t >= 1.0 {
            if let Some((old, _)) = a.fading.take() {
                self.keep_portrait(a, old);
            }
        } else {
            p.ctx().request_repaint();
        }
        let side = r.width().min(r.height());
        let crop = |key: &str| if key.contains("body") { uv(BODY) } else { ui::FULL };
        if let Some((old, _)) = &a.fading
            && let Some(Some(image)) = self.covers.get(old)
        {
            ui::picture(p, Rect::from_center_size(r.center(), vec2(side, side)), 0.0, image.tex.id(), crop(old), Color32::WHITE.gamma_multiply(1.0 - t));
        }
        match self.covers.get(&a.shown) {
            Some(Some(image)) => {
                let pop = 1.0 + 0.035 * (t * std::f32::consts::PI).sin();
                let ease = 1.0 - (1.0 - t).powi(3);
                ui::picture(p, Rect::from_center_size(r.center(), vec2(side, side) * pop), 0.0, image.tex.id(), crop(&a.shown), Color32::WHITE.gamma_multiply(ease));
            }
            _ => ui::avatar(p, r.center(), side * 0.3, self.social.id().as_bytes(), true),
        }
        let note = if !self.cfg.fetch_covers {
            tr!("Aperçu coupé : active « Images en ligne » dans les réglages")
        } else if a.shown != key && a.asked.1.elapsed() > Duration::from_secs(6) {
            tr!("Aperçu indisponible : pas de réponse de Mii Studio")
        } else {
            return;
        };
        text(p, r.center_bottom() - vec2(0.0, 8.0), Align2::CENTER_BOTTOM, note, 15.0, true, self.ux.pal.text, r.width());
    }

    fn keys_hint(&self) -> &'static str {
        if self.pad.used { tr!("Croix : se déplacer  ·  A : choisir  ·  B : revenir  ·  LB / RB : étape") } else { tr!("Souris, ou flèches et Entrée  ·  Échap : revenir  ·  PgUp / PgDn : étape") }
    }

    fn welcome_page(&mut self, ui: &mut Ui, area: Rect, a: &mut Atelier) -> bool {
        let pal = self.ux.pal;
        let r = Rect::from_center_size(area.center(), vec2(960.0_f32.min(area.width()), area.height().min(600.0)));
        self.ux.glass(ui.painter(), r, 34.0);
        let p = ui.painter().clone();
        let left = Rect::from_min_size(r.min + vec2(20.0, 50.0), vec2(300.0, r.height() - 100.0));
        self.model(&p, left, a, "all_body");
        let (x, width) = (left.right() + 24.0, r.right() - left.right() - 64.0);
        let title = text(&p, pos2(x, r.top() + 28.0), Align2::LEFT_TOP, tr!("Bienvenue dans Decompii"), 34.0, true, pal.text, width);
        let intro = if a.known {
            tr!("Ton Mii est déjà là ! C'est ton visage dans Decompii, auprès de tes amis et dans tes jeux 3DS.")
        } else {
            tr!("Avant de jouer, crée ton Mii. Ce sera ton visage dans Decompii, auprès de tes amis et dans tes jeux 3DS.")
        };
        let line = paragraph(&p, title.left_bottom() + vec2(0.0, 8.0), intro, 18.5, false, pal.text, width, 3);
        let mut at = line.bottom() + 16.0;
        for (n, words) in [
            tr!("Suis les neuf étapes : visage, cheveux, yeux… Le Mii change à chaque choix."),
            tr!("Donne-lui ton nom, en dix lettres au plus."),
            tr!("C'est tout : tes jeux 3DS le reçoivent, sans rien régler."),
        ]
        .into_iter()
        .enumerate()
        {
            p.circle_filled(pos2(x + 15.0, at + 12.0), 15.0, pal.second);
            text(&p, pos2(x + 15.0, at + 12.0), Align2::CENTER_CENTER, &(n + 1).to_string(), 16.0, true, Color32::BLACK, 30.0);
            let line = paragraph(&p, pos2(x + 44.0, at + 1.0), words, 17.5, false, pal.text, width - 44.0, 2);
            at = line.bottom().max(at + 30.0) + 9.0;
        }
        let first = if a.known { tr!("Le retoucher") } else { tr!("Créer mon Mii") };
        if self.ux.button(ui, Rect::from_min_size(pos2(x, at + 8.0), vec2(width, 50.0)), Id::unique("créer mii"), first, Kind::Primary) {
            a.step = 1;
            if !self.pad.used {
                self.ux.refocus = Some(Id::unique("nom mii"));
            }
        }
        let half = (width - 14.0) / 2.0;
        if self.ux.button(ui, Rect::from_min_size(pos2(x, at + 68.0), vec2(half, 44.0)), Id::unique("importer mii"), tr!("Importer de ma 3DS"), Kind::Plain) {
            self.pick(Pick::Mii);
        }
        let later = if a.known { tr!("Le garder") } else { tr!("Plus tard") };
        if self.ux.button(ui, Rect::from_min_size(pos2(x + half + 14.0, at + 68.0), vec2(half, 44.0)), Id::unique("plus tard"), later, Kind::Plain) && (!a.known || self.keep_mii(a)) {
            a.step = DONE;
        }
        text(&p, pos2(x, at + 122.0), Align2::LEFT_TOP, self.keys_hint(), 15.0, true, pal.text, width);
        let who = tr!("Les dessins viennent de Mii Studio, de Nintendo : seule l'apparence lui est envoyée, jamais ton nom. Tu es en ligne : seuls les amis que tu acceptes te voient, et tu peux passer hors ligne dans Amis.");
        paragraph(&p, pos2(x, at + 145.0), who, 14.5, false, pal.text, width, 4);
        true
    }

    fn ready_page(&mut self, ui: &mut Ui, area: Rect, a: &mut Atelier) -> bool {
        let pal = self.ux.pal;
        let r = Rect::from_center_size(area.center(), vec2(960.0_f32.min(area.width()), area.height().min(600.0)));
        self.ux.glass(ui.painter(), r, 34.0);
        let p = ui.painter().clone();
        let left = Rect::from_min_size(r.min + vec2(20.0, 50.0), vec2(300.0, r.height() - 100.0));
        self.model(&p, left, a, "all_body");
        let (x, width) = (left.right() + 24.0, r.right() - left.right() - 64.0);
        let hello = if self.mii.is_some() { tr!("C'est prêt, {0} !", self.cfg.name) } else { tr!("C'est prêt !").into() };
        let title = text(&p, pos2(x, r.top() + 34.0), Align2::LEFT_TOP, &hello, 34.0, true, pal.text, width);
        let mut at = title.bottom() + 22.0;
        #[cfg(target_os = "android")]
        let tour = [
            (ui::Icon::Pad, ui::IRIS, tr!("Mes jeux"), tr!("Ceux du moteur 3DS sont déjà là. Son menu en ajoute depuis un PC ou un téléphone.")),
            (ui::Icon::Smile, TEAL, tr!("Amis"), tr!("Échangez vos codes pour vous voir, vous écrire et vous inviter.")),
            (ui::Icon::Power, CORAL, tr!("Quitter"), tr!("Le bouton rond en haut à droite ferme Decompii.")),
        ];
        #[cfg(not(target_os = "android"))]
        let tour = [
            (ui::Icon::Pad, ui::IRIS, tr!("Mes jeux"), tr!("Choisis le dossier où sont déjà tes jeux : rien n'est copié ni déplacé.")),
            (ui::Icon::Smile, TEAL, tr!("Amis"), tr!("Échangez vos codes pour vous voir, vous écrire et vous inviter.")),
            (ui::Icon::Power, CORAL, tr!("Près de l'horloge"), if cfg!(windows) { tr!("Fermer la fenêtre laisse Decompii ouvert en bas à droite de Windows. Le bouton rond en haut à droite le quitte.") } else { tr!("Fermer la fenêtre laisse Decompii ouvert près de l'horloge. Le bouton rond en haut à droite le quitte.") }),
        ];
        for (icon, color, name, words) in tour {
            p.circle_filled(pos2(x + 21.0, at + 21.0), 21.0, color.gamma_multiply(0.26));
            ui::icon(&p, pos2(x + 21.0, at + 21.0), 10.5, icon, pal.ink(color));
            let head = text(&p, pos2(x + 58.0, at), Align2::LEFT_TOP, name, 18.0, true, pal.text, width - 58.0);
            let line = paragraph(&p, head.left_bottom() + vec2(0.0, 1.0), words, 16.0, false, pal.text, width - 58.0, 2);
            at = line.bottom().max(at + 42.0) + 14.0;
        }
        let mut stay = true;
        let engines = self.cfg.engines.is_empty();
        let label = if engines { tr!("Installer les moteurs") } else { tr!("Entrer dans Decompii") };
        if self.ux.button(ui, Rect::from_min_size(pos2(x, at + 10.0), vec2(width, 52.0)), Id::unique("entrer"), label, Kind::Primary) {
            stay = false;
            if engines {
                self.open_drawer(crate::screens::ENGINES_DRAWER, None);
            } else {
                self.switch(Tab::Home);
            }
        }
        if engines && self.ux.button(ui, Rect::from_min_size(pos2(x, at + 74.0), vec2(width, 44.0)), Id::unique("visiter"), tr!("Visiter d'abord"), Kind::Plain) {
            stay = false;
        }
        stay
    }

    fn edit_page(&mut self, ui: &mut Ui, area: Rect, a: &mut Atelier) -> bool {
        let pal = self.ux.pal;
        let step = &STEPS[a.step - 1];
        let main = area.with_max_y(area.bottom() - 66.0);
        let left = main.with_max_x(main.left() + 330.0);
        let right = main.with_min_x(left.right() + 18.0);
        self.ux.glass(ui.painter(), left, 28.0);
        self.ux.glass(ui.painter(), right, 28.0);
        // La suite d'abord : un champ de texte retiendrait les touches de la manette.
        self.ux.first.get_or_insert(Id::unique("suite mii"));

        let p = ui.painter().clone();
        let stand = Rect::from_min_max(left.min + vec2(12.0, 40.0), left.max - vec2(12.0, 90.0));
        self.model(&p, stand, a, if a.step == 1 { "all_body" } else { "face" });
        let name = if a.name.trim().is_empty() { tr!("Ton Mii") } else { a.name.trim() };
        text(&p, left.center_bottom() - vec2(0.0, 62.0), Align2::CENTER_CENTER, name, 24.0, true, pal.text, left.width() - 40.0);
        text(&p, left.center_bottom() - vec2(0.0, 32.0), Align2::CENTER_CENTER, tr!("Ton visage ici et dans tes jeux 3DS"), 15.5, false, pal.text, left.width() - 40.0);

        // Les étapes, qu'on peut aussi choisir directement.
        let wide = (right.width() - 32.0) / STEPS.len() as f32;
        for (i, s) in STEPS.iter().enumerate() {
            let chip = Rect::from_min_size(right.min + vec2(16.0 + i as f32 * wide, 16.0), vec2(wide - 5.0, 40.0));
            let resp = self.ux.hit(ui, chip, Id::unique(("étape mii", i)), t(s.title));
            let on = i + 1 == a.step;
            p.rect_filled(chip, 15.0, if on { pal.accent } else { pal.plate[1] });
            text(&p, chip.center(), Align2::CENTER_CENTER, t(s.name), 16.0, true, if on { Color32::BLACK } else { pal.text }, chip.width() - 6.0);
            if resp.has_focus() {
                self.ux.ring(ui, chip, 15.0);
            }
            if resp.clicked() {
                a.step = i + 1;
            }
        }
        let count = if a.guided { tr!("Étape {0} sur {1}  ·  {2}", a.step, STEPS.len(), t(step.title)) } else { t(step.title).into() };
        let title = text(&p, right.min + vec2(24.0, 68.0), Align2::LEFT_TOP, &count, 24.0, true, pal.text, right.width() - 48.0);
        let help = paragraph(&p, title.left_bottom() + vec2(0.0, 3.0), t(step.help), 17.5, false, pal.text, right.width() - 48.0, 2);
        let list = Rect::from_min_max(pos2(right.left() + 12.0, help.bottom() + 8.0), right.max - vec2(12.0, 12.0));
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ScrollArea::vertical().id_salt(("atelier", a.step)).auto_shrink(false).show(ui, |ui| {
                let space = Rect::from_min_size(ui.cursor().min, list.size()).shrink2(vec2(12.0, 8.0));
                let bottom = self.options(ui, space, a, step);
                ui.allocate_space(vec2(1.0, bottom - space.top() + 20.0));
            });
        });

        let bar = area.with_min_y(area.bottom() - 48.0);
        let last = a.step == STEPS.len();
        let mut x = bar.left();
        let mut slot = |w: f32| {
            let r = Rect::from_min_size(pos2(x, bar.top()), vec2(w, 46.0));
            x += w + 12.0;
            r
        };
        if self.ux.button(ui, slot(150.0), Id::unique("avant mii"), if a.guided { tr!("Précédent") } else { tr!("Annuler") }, Kind::Plain) {
            if !a.guided {
                return false;
            }
            a.step -= 1;
        }
        if self.ux.button(ui, slot(150.0), Id::unique("hasard mii"), tr!("Au hasard"), Kind::Plain) {
            let mut seed = chrono::Utc::now().timestamp_subsec_nanos() as u64 | 1;
            a.mii.shuffle(|n| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 20) as u32 % n
            });
        }
        if self.ux.button(ui, slot(200.0), Id::unique("importer mii"), tr!("Importer de ma 3DS"), Kind::Plain) {
            self.pick(Pick::Mii);
        }
        let end = |n: f32| Rect::from_min_size(pos2(bar.right() - n * 182.0 + 12.0, bar.top()), vec2(170.0, 46.0));
        if a.guided && !last {
            if self.ux.button(ui, end(2.0), Id::unique("finir mii"), tr!("J'ai fini"), Kind::Plain) && self.keep_mii(a) {
                a.step = DONE;
            }
            if self.ux.button(ui, end(1.0), Id::unique("suite mii"), tr!("Suivant"), Kind::Primary) {
                a.step += 1;
            }
        } else if self.ux.button(ui, end(1.0), Id::unique("suite mii"), if a.guided { tr!("Terminer") } else { tr!("Enregistrer") }, Kind::Primary) && self.keep_mii(a) {
            if !a.guided {
                self.toast(tr!("Mii enregistré : il apparaîtra au prochain lancement d'un jeu"));
                return false;
            }
            a.step = DONE;
        }
        true
    }

    /// Le Mii qu'un choix donnerait, demandé dès que le curseur ou la souris s'y pose : au clic, il est souvent déjà là.
    fn foresee(&mut self, a: &Atelier, change: impl FnOnce(&mut Mii)) {
        self.prepare(a, change, false);
    }

    /// `queued` : derrière les autres demandes, pour les choix voisins de celui visé.
    fn prepare(&mut self, a: &Atelier, change: impl FnOnce(&mut Mii), queued: bool) {
        let mut next = a.mii.clone();
        change(&mut next);
        if next.look() != a.mii.look() {
            self.ask_mii(&next.look(), if a.step == 1 { "all_body" } else { "face" }, 512, queued);
        }
    }

    /// Garde un portrait qui vient de quitter l'écran ; le plus ancien part au-delà de `KEPT`.
    fn keep_portrait(&mut self, a: &mut Atelier, key: String) {
        a.kept.retain(|k| *k != key);
        a.kept.push_back(key);
        while a.kept.len() > KEPT {
            if let Some(old) = a.kept.pop_front().filter(|k| *k != a.shown) {
                self.covers.remove(&old);
            }
        }
    }

    /// Nom, couleurs, réglages fins puis formes. Rend le bas du contenu.
    fn options(&mut self, ui: &mut Ui, space: Rect, a: &mut Atelier, step: &Step) -> f32 {
        let pal = self.ux.pal;
        let p = ui.painter().clone();
        let mut y = space.top();
        if a.step == 1 {
            text(&p, pos2(space.left(), y), Align2::LEFT_TOP, tr!("Ton nom"), 18.0, true, pal.text, 200.0);
            let r = Rect::from_min_size(pos2(space.left(), y + 30.0), vec2(300.0, 44.0));
            let left = self.ux.field(ui, r, Id::unique("nom mii"), &mut a.name, tr!("Dix lettres au plus"), mii::MAX_NAME);
            if left && ui.input(|i| i.key_pressed(Key::Enter)) {
                self.ux.refocus = Some(Id::unique("suite mii"));
            }
            y += 96.0;
        }
        for (field, inks) in step.colors {
            text(&p, pos2(space.left(), y), Align2::LEFT_TOP, t(field.label), 18.0, true, pal.text, 300.0);
            y += 46.0;
            for (i, rgb) in inks.iter().enumerate() {
                let c = pos2(space.left() + 20.0 + i as f32 * 48.0, y);
                let r = Rect::from_center_size(c, vec2(36.0, 36.0));
                let resp = self.ux.hit(ui, r, Id::unique(("couleur mii", field.label, i)), &format!("{} {}", t(field.label), i + 1));
                p.circle(c, 17.0, ink(*rgb), Stroke::new(1.0, pal.edge));
                if a.mii.get(*field) == i as u32 {
                    p.circle_stroke(c, 20.0, Stroke::new(3.0, pal.ink(pal.second)));
                }
                if resp.has_focus() {
                    self.ux.ring(ui, r, 18.0);
                }
                if resp.has_focus() || resp.hovered() {
                    self.foresee(a, |m| m.set(*field, i as u32));
                }
                if resp.clicked() {
                    a.mii.set(*field, i as u32);
                }
            }
            y += 38.0;
        }
        let wide = (space.width() - 12.0) / 2.0;
        for (i, field) in step.fine.iter().enumerate() {
            let r = Rect::from_min_size(pos2(space.left() + (i % 2) as f32 * (wide + 12.0), y + (i / 2) as f32 * 58.0), vec2(wide, 48.0));
            p.rect_filled(r, 24.0, pal.plate[1]);
            let value = match (field.max, a.mii.get(*field)) {
                (1, v) if field.label == mii::SEX.label => if v == 0 { tr!("Homme") } else { tr!("Femme") },
                (1, 0) => tr!("Non"),
                (1, _) => tr!("Oui"),
                _ => "",
            };
            let label = if value.is_empty() { t(field.label).to_string() } else { format!("{} : {value}", t(field.label)) };
            text(&p, r.center(), Align2::CENTER_CENTER, &label, 17.0, true, pal.text, r.width() - 100.0);
            for (more, sign, at) in [(false, "−", r.left() + 24.0), (true, "+", r.right() - 24.0)] {
                let b = Rect::from_center_size(pos2(at, r.center().y), vec2(44.0, 44.0));
                let id = Id::unique(("réglage mii", field.label, i, more));
                if ui.memory(|m| m.has_focus(id)) || ui.rect_contains_pointer(b) {
                    self.foresee(a, |m| m.nudge(*field, more));
                }
                if self.ux.button(ui, b, id, sign, Kind::Plain) {
                    a.mii.nudge(*field, more);
                }
            }
        }
        y += step.fine.len().div_ceil(2) as f32 * 58.0 + 8.0;

        for (field, crop) in step.shapes {
            if step.shapes.len() > 1 {
                text(&p, pos2(space.left(), y), Align2::LEFT_TOP, t(field.label), 18.0, true, pal.text, 300.0);
                y += 26.0;
            }
            let across = (space.width() / 104.0).floor().max(1.0);
            let side = (space.width() - (across - 1.0) * 10.0) / across;
            for i in 0..=field.max {
                let (column, row) = (i as f32 % across, (i as f32 / across).floor());
                let r = Rect::from_min_size(pos2(space.left() + column * (side + 10.0), y + row * (side + 10.0)), vec2(side, side));
                let resp = self.ux.hit(ui, r, Id::unique(("forme mii", field.label, i)), &format!("{} {}", t(field.label), i + 1));
                if ui.is_rect_visible(r) {
                    gradient(&p, r, 18.0, pal.plate);
                    // Toujours sur le même modèle chauve : ces vignettes se gardent d'une fois sur l'autre.
                    let mut model = Mii::generic();
                    model.set(mii::HAIR, 30);
                    model.set(*field, i);
                    let key = self.want_mii(&model.look(), "face", 270);
                    match self.covers.get(&key) {
                        Some(Some(image)) => ui::picture(&p, r.shrink(3.0), 15.0, image.tex.id(), uv(*crop), Color32::WHITE),
                        _ => drop(text(&p, r.center(), Align2::CENTER_CENTER, &(i + 1).to_string(), 22.0, true, pal.muted, side)),
                    }
                    if a.mii.get(*field) == i {
                        p.rect_stroke(r, 18.0, Stroke::new(3.0, pal.ink(pal.second)), StrokeKind::Inside);
                    }
                    if resp.has_focus() {
                        self.ux.ring(ui, r, 18.0);
                    }
                }
                if resp.has_focus() || resp.hovered() {
                    self.foresee(a, |m| m.set(*field, i));
                }
                // À la manette, les voisines aussi : la suivante est prête quand le curseur y arrive.
                if resp.has_focus() {
                    let step = across as u32;
                    for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(step), i + step].into_iter().filter(|&j| j <= field.max) {
                        self.prepare(a, |m| m.set(*field, j), true);
                    }
                }
                if resp.clicked() {
                    a.mii.set(*field, i);
                }
            }
            y += (field.max / across as u32 + 1) as f32 * (side + 10.0) + 8.0;
        }
        y
    }
}
