//! Langage visuel : verre sur jaquette floutée, plaques de plastique, curseur aux deux couleurs choisies par le joueur.
use eframe::egui::{
    style::ScrollAnimation, Align2, Color32, Context, CornerRadius, FontFamily, FontId, Id, Mesh, Painter, Pos2, Rect, Response, Sense, Shadow, Shape, Stroke, StrokeKind,
    TextureId, Ui, Vec2, WidgetInfo, accesskit::Role, epaint::RectShape, pos2, text::{LayoutJob, TextWrapping}, vec2,
};
use std::f32::consts::{PI, TAU};

pub const CORAL: Color32 = Color32::from_rgb(242, 118, 148);
pub const TEAL: Color32 = Color32::from_rgb(70, 208, 190);
pub const AMBER: Color32 = Color32::from_rgb(240, 180, 76);
pub const IRIS: Color32 = Color32::from_rgb(138, 136, 238);
pub const GREEN: Color32 = Color32::from_rgb(84, 204, 136);
pub const INK: Color32 = Color32::from_rgb(38, 26, 44);
pub const FULL: Rect = Rect { min: Pos2::ZERO, max: pos2(1.0, 1.0) };

#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: [Color32; 2],
    pub glass: Color32,
    pub edge: Color32,
    pub plate: [Color32; 2],
    pub text: Color32,
    pub muted: Color32,
    pub veil: f32,
    /// Boutons et curseur, puis la couleur d'appoint.
    pub accent: Color32,
    pub second: Color32,
    pub dark: bool,
    shadow: u8,
}

impl Pal {
    /// Les fonds et les plaques prennent une teinte, sans changer de clarté : tout reste aussi lisible.
    pub fn tinted(mut self, base: Color32) -> Pal {
        let tone = |c: Color32| crate::perso::tinted(c, base);
        (self.bg, self.plate) = (self.bg.map(tone), self.plate.map(tone));
        let [r, g, b, a] = self.glass.to_srgba_unmultiplied();
        let glass = tone(Color32::from_rgb(r, g, b));
        self.glass = Color32::from_rgba_unmultiplied(glass.r(), glass.g(), glass.b(), a);
        self
    }

    /// Une couleur vive, assombrie en thème clair pour rester lisible en texte ou en trait.
    pub fn ink(&self, color: Color32) -> Color32 {
        if self.dark { color } else { color.lerp_to_gamma(Color32::BLACK, 0.45) }
    }

    pub fn new(dark: bool, accent: Color32, second: Color32) -> Pal {
        let c = Color32::from_rgb;
        if dark {
            Pal {
                bg: [c(30, 24, 44), c(13, 10, 22)],
                glass: Color32::from_rgba_unmultiplied(34, 28, 50, 138),
                edge: Color32::from_white_alpha(38),
                plate: [c(62, 54, 84), c(44, 38, 62)],
                text: c(245, 240, 250),
                muted: c(184, 174, 200),
                veil: 0.36,
                accent,
                second,
                dark,
                shadow: 120,
            }
        } else {
            Pal {
                bg: [c(246, 243, 237), c(226, 221, 211)],
                glass: Color32::from_rgba_unmultiplied(255, 253, 249, 170),
                edge: Color32::from_rgba_unmultiplied(70, 46, 60, 46),
                plate: [c(255, 255, 255), c(243, 239, 232)],
                text: c(42, 32, 48),
                muted: c(104, 92, 112),
                veil: 0.5,
                accent,
                second,
                dark,
                shadow: 44,
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Plain,
}

/// Un texte en train de s'écrire à la manette (voir `saisie.rs`).
pub struct Typing {
    pub id: Id,
    pub hint: String,
    pub value: String,
    pub limit: usize,
    pub secret: bool,
    /// Le curseur, en lettres depuis le début.
    pub at: usize,
    pub page: usize,
    pub capital: bool,
    pub cancelled: bool,
}

/// État de navigation partagé par tous les écrans. Le focus lui-même est celui d'egui.
pub struct Ux {
    pub pal: Pal,
    /// L'habillage d'interface du thème actif (voir `habillage.rs`).
    pub skin: crate::habillage::Skin,
    /// L'allure du curseur : 0 deux couleurs, 1 une seule, 2 épais, 3 fin.
    pub cursor: u8,
    /// Ce que la vue doit montrer en entier quand le curseur y entre, au lieu de la case seule.
    pub whole: Option<Rect>,
    /// Nom de l'élément sous le curseur, affiché en haut de l'écran.
    pub label: String,
    pub first: Option<Id>,
    pub last: Option<Id>,
    pub refocus: Option<Id>,
    /// Où le curseur vient d'être envoyé, et pour combien d'images encore : voir `end`.
    owed: Option<(Id, u8)>,
    pub editing: bool,
    /// Échap vient de quitter un champ : le curseur va au premier bouton, pas dans un autre champ.
    pub escaped: bool,
    /// Un élément a été cliqué pendant cette image.
    pub pressed: bool,
    /// La question posée à l'écran, pour les lecteurs d'écran : elle n'est que peinte.
    pub spoken: String,
    /// Le curseur est dans une annonce : une fiche ouverte en dessous ne doit pas le reprendre.
    pub aside: bool,
    /// Ce qu'on dessine se touche, mais la manette est occupée sur l'autre écran.
    pub fenced: bool,
    /// Chez un ami : le curseur se promène, mais rien ne s'ouvre.
    pub inert: bool,
    /// La manette mène : un champ ouvre le clavier à l'écran.
    pub pad: bool,
    pub typing: Option<Typing>,
    /// Ce clavier s'est fermé : le champ, son nouveau texte, et s'il est validé.
    pub written: Option<(Id, String, bool)>,
    was_editing: bool,
    /// La souris mène : la vue ne doit pas courir après le curseur.
    pub moved: bool,
    ring: Option<Rect>,
    /// Le dernier que la vue a rejoint.
    pub joined: Option<Id>,
    /// La vue rejoint le curseur : où il était à l'image d'avant.
    chase: Option<f32>,
    /// Sa vitesse, en points par seconde.
    speed: f32,
}

impl Ux {
    pub fn new(pal: Pal) -> Ux {
        Ux { pal, skin: crate::habillage::Skin::Standard, cursor: 0, whole: None, label: String::new(), first: None, last: None, refocus: None, owed: None, editing: false, escaped: false, pressed: false, spoken: String::new(), aside: false, fenced: false, inert: false, pad: false, typing: None, written: None, was_editing: false, moved: false, ring: None, joined: None, chase: None, speed: 0.0 }
    }

    pub fn begin(&mut self, ctx: &Context) {
        self.label.clear();
        self.spoken.clear();
        self.first = None;
        self.pressed = false;
        self.was_editing = std::mem::take(&mut self.editing);
        self.moved = ctx.input(|i| i.pointer.delta() != Vec2::ZERO || i.pointer.any_down());
    }

    pub fn was_editing(&self) -> bool {
        self.was_editing
    }

    /// Le curseur ne disparaît jamais : une manette n'aurait aucun moyen de le retrouver.
    pub fn end(&mut self, ctx: &Context) {
        self.escaped = false;
        let focused = ctx.memory(|m| m.focused());
        // Une fenêtre qui se ferme garde ce qui est dessous une image de trop : egui y refuse le curseur, on le redemande.
        let owed = self.owed.take();
        self.owed = self.refocus.map(|id| (id, 2)).or(owed.filter(|o| o.1 > 1).map(|(id, n)| (id, n - 1)));
        let target = self.refocus.take().or(if focused.is_none() { owed.map(|o| o.0).or(self.first) } else { None });
        if let Some(id) = target {
            ctx.memory_mut(|m| {
                m.request_focus(id);
                // La touche qui a mené ici est servie : egui repartirait de là, d'un pas de plus.
                m.move_focus(eframe::egui::FocusDirection::None);
            });
            ctx.request_repaint();
        }
    }

    pub fn hit(&mut self, ui: &Ui, rect: Rect, id: Id, label: &str) -> Response {
        if self.fenced {
            let resp = ui.interact(rect, id, if self.inert { Sense::hover() } else { Sense::CLICK });
            // Une autre fenêtre a la main : gardé ici, le curseur y serait invisible et sourd aux touches.
            ui.memory_mut(|m| m.surrender_focus(id));
            self.pressed |= resp.clicked();
            return resp;
        }
        let resp = ui.interact(rect, id, if self.inert { Sense::focusable_noninteractive() } else { Sense::click() });
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        self.first.get_or_insert(id);
        self.pressed |= resp.clicked();
        if resp.hovered() && self.moved && !self.was_editing {
            resp.request_focus();
        }
        // Sans passer par la réponse : elle dit non dès que la fenêtre est en arrière-plan.
        if ui.memory(|m| m.has_focus(id)) {
            self.label = label.into();
            self.reach(ui, rect, id);
        }
        resp
    }

    /// Une surface où l'on dessine : elle prend les glissés, et le curseur comme un bouton.
    pub fn board(&mut self, ui: &Ui, rect: Rect, id: Id, label: &str) -> Response {
        let resp = ui.interact(rect, id, Sense::drag());
        resp.widget_info(|| WidgetInfo::labeled(Role::Canvas, true, label));
        self.first.get_or_insert(id);
        if resp.is_pointer_button_down_on() || resp.hovered() && self.moved && !self.was_editing {
            resp.request_focus();
        }
        if ui.memory(|m| m.has_focus(id)) {
            self.last = Some(id);
        }
        resp
    }

    /// La tuile sous le curseur a changé de place : la vue la suit.
    pub fn follow(&mut self) {
        self.chase = Some(f32::NAN);
    }

    /// Le curseur est ici. S'il vient d'arriver sans la souris, la vue le suit ; `gained_focus` ne voit pas passer les flèches.
    /// D'un seul élan : le défilement d'egui repart de l'arrêt à chaque appui, et une liste parcourue vite avançait par à-coups.
    fn reach(&mut self, ui: &Ui, rect: Rect, id: Id) {
        // `last` ne suffit pas : les fenêtres par-dessus l'oublient à chaque image, et la vue repartirait sans fin.
        self.last = Some(id);
        if self.joined.replace(id) != Some(id) {
            self.follow();
        }
        let Some(before) = self.chase.filter(|_| !self.moved) else { return self.rest() };
        let left = gap(self.whole.unwrap_or_else(|| around(rect)), ui.clip_rect());
        // Arrivé, ou au bout de la liste.
        if left.abs() < 0.5 || rect.top() == before {
            return self.rest();
        }
        self.chase = Some(rect.top());
        let step = glide(left, &mut self.speed, ui.input(|i| i.stable_dt.min(0.05)));
        let least = 1.0 / ui.pixels_per_point();
        ui.scroll_with_delta_animation(vec2(0.0, if step * left.signum() < least { least.copysign(left) } else { step }), ScrollAnimation::none());
        ui.ctx().request_repaint();
    }

    fn rest(&mut self) {
        (self.chase, self.speed) = (None, 0.0);
    }

    /// Où est le curseur.
    pub fn place(&self) -> Option<Pos2> {
        self.ring.map(|r| r.center())
    }

    /// Anneau animé autour de l'élément actif ; il glisse d'un élément à l'autre.
    pub fn ring(&mut self, ui: &Ui, rect: Rect, radius: f32) {
        let (dt, time) = ui.input(|i| (i.stable_dt.min(0.05), i.time as f32));
        let target = rect.expand(4.0);
        // Venu de l'autre écran, il ne traverse pas celui-ci : il se resserre sur place.
        let from = self.ring.filter(|r| (r.center().x - target.center().x).abs() < 1200.0).unwrap_or(target.expand(14.0));
        let k = 1.0 - (-dt * 24.0).exp();
        let now = Rect::from_min_max(from.min.lerp(target.min, k), from.max.lerp(target.max, k));
        self.ring = Some(now);

        let soft = 1.0 / ui.pixels_per_point();
        let thick = [4.0, 4.0, 7.0, 2.0][self.cursor.min(3) as usize];
        if self.cursor > 3 {
            let (p, line) = (ui.painter(), outline(now.expand(2.0), radius + 2.0));
            let color = self.pal.accent;
            match self.cursor {
                4 => {
                    let (r, long) = (now.expand(5.0 + 2.0 * (time * 3.0).sin()), (now.size().min_elem() * 0.28).min(30.0));
                    for (c, x, y) in [(r.left_top(), 1.0, 1.0), (r.right_top(), -1.0, 1.0), (r.left_bottom(), 1.0, -1.0), (r.right_bottom(), -1.0, -1.0)] {
                        p.add(Shape::line(vec![c + vec2(x * long, 0.0), c, c + vec2(0.0, y * long)], Stroke::new(5.0, color)));
                    }
                }
                5 => {
                    let closed: Vec<Pos2> = line.iter().chain(line.first()).copied().collect();
                    p.extend(Shape::dashed_line_with_offset(&closed, Stroke::new(4.0, color), &[13.0], &[9.0], (time * 24.0).rem_euclid(22.0)));
                }
                _ => {
                    p.add(Shape::closed_line(line, Stroke::new(2.5, color)));
                    p.add(Shape::closed_line(outline(now.expand(8.0), radius + 8.0), Stroke::new(2.0, self.pal.second)));
                }
            }
            return;
        }
        let edges = [0.0, soft, thick - soft, thick].map(|grow| outline(now.expand(grow), radius + 4.0 + grow));
        // Halo en contour seulement : un fond plein teinterait la jaquette.
        let glow = RectShape::new(now, radius + 4.0, Color32::TRANSPARENT, Stroke::new(9.0, self.pal.accent.gamma_multiply(0.45)), StrokeKind::Outside);
        if self.cursor != 3 {
            ui.painter().add(glow.with_blur_width(12.0));
        }
        let mut mesh = Mesh::default();
        for i in 0..edges[0].len() {
            let angle = (edges[3][i] - now.center()).angle();
            let mix = if self.cursor == 0 { 0.5 + 0.5 * (angle + time * 1.4).sin() } else { 0.0 };
            let color = self.pal.accent.lerp_to_gamma(self.pal.second, mix);
            for (line, ink) in edges.iter().zip([Color32::TRANSPARENT, color, color, Color32::TRANSPARENT]) {
                mesh.colored_vertex(line[i], ink);
            }
        }
        bands(&mut mesh, 4, edges[0].len() as u32, true);
        ui.painter().add(Shape::mesh(mesh));
    }

    pub fn button(&mut self, ui: &Ui, rect: Rect, id: Id, label: &str, kind: Kind) -> bool {
        self.sign(ui, rect, id, label, label, kind)
    }

    /// Un bouton qui montre un signe et annonce son nom en entier.
    pub fn sign(&mut self, ui: &Ui, rect: Rect, id: Id, label: &str, sign: &str, kind: Kind) -> bool {
        let resp = self.hit(ui, rect, id, label);
        let press = if resp.is_pointer_button_down_on() { 1.5 } else { 0.0 };
        let r = rect.shrink(press);
        let radius = r.height() / 2.0;
        let ink = self.skin.button(ui.painter(), r, radius, kind, &self.pal, |p, r, rad, lift| self.shadow(p, r, rad, lift));
        text(ui.painter(), r.center(), Align2::CENTER_CENTER, sign, 15.0, true, ink, r.width() - 22.0);
        if resp.has_focus() {
            self.ring(ui, r, radius);
        }
        resp.clicked()
    }

    /// Champ de texte ; renvoie vrai quand la saisie est terminée et a changé quelque chose.
    pub fn field(&mut self, ui: &mut Ui, rect: Rect, id: Id, value: &mut String, hint: &str, limit: usize) -> bool {
        self.entry(ui, rect, id, value, hint, limit, false)
    }

    /// Un mot de passe : des points à la place des lettres.
    pub fn secret(&mut self, ui: &mut Ui, rect: Rect, id: Id, value: &mut String, hint: &str, limit: usize) -> bool {
        self.entry(ui, rect, id, value, hint, limit, true)
    }

    #[allow(clippy::too_many_arguments)]
    fn entry(&mut self, ui: &mut Ui, rect: Rect, id: Id, value: &mut String, hint: &str, limit: usize, secret: bool) -> bool {
        let radius = 14.0;
        ui.painter().rect_filled(rect, radius, self.pal.plate[1]);
        ui.painter().rect_stroke(rect, radius, Stroke::new(1.0, self.pal.edge), StrokeKind::Inside);
        let back = self.written.take_if(|w| w.0 == id);
        let entered = back.as_ref().is_some_and(|w| w.2);
        if let Some((_, text, _)) = back {
            *value = text;
            self.refocus = Some(id);
        }
        let left = self.draw_entry(ui, rect, radius, id, value, hint, limit, secret);
        if entered {
            // Valider vaut Entrée : le message part, la connexion se fait.
            let key = eframe::egui::Key::Enter;
            ui.input_mut(|i| i.events.push(eframe::egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }));
        }
        left || entered
    }

    fn draw_entry(&mut self, ui: &mut Ui, rect: Rect, radius: f32, id: Id, value: &mut String, hint: &str, limit: usize, secret: bool) -> bool {
        // Au doigt sur Android, la saisie est celle du système, avec son clavier, ses accents et ses émojis.
        if self.pad || cfg!(target_os = "android") {
            let resp = self.hit(ui, rect, id, hint);
            let dots = "•".repeat(if secret { value.chars().count() } else { 0 });
            let (shown, ink) = match () {
                _ if value.is_empty() => (hint, self.pal.muted),
                _ if secret => (&*dots, self.pal.text),
                _ => (&**value, self.pal.text),
            };
            text(ui.painter(), rect.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, shown, 15.0, false, ink, rect.width() - 28.0);
            if resp.has_focus() {
                self.ring(ui, rect, radius);
            }
            #[cfg(target_os = "android")]
            {
                if resp.clicked() && !ui.input(|i| i.key_pressed(eframe::egui::Key::Enter)) {
                    crate::android::dress(&self.pal);
                    crate::android::ask(id, hint, value, limit, secret);
                    return false;
                }
                if let Some(new) = crate::android::typed(id) {
                    *value = new;
                    // La fenêtre de saisie a pris le curseur, et la page est remontée : elle revient à ce champ.
                    self.refocus = Some(id);
                    return true;
                }
            }
            if resp.clicked() {
                let at = value.chars().count();
                self.typing = Some(Typing { id, hint: hint.into(), value: value.clone(), limit, secret, at, page: 0, capital: false, cancelled: false });
            }
            return false;
        }
        #[cfg(not(target_os = "android"))]
        return self.edit(ui, rect, radius, id, value, hint, limit, secret);
        #[cfg(target_os = "android")]
        false
    }

    #[cfg(not(target_os = "android"))]
    #[allow(clippy::too_many_arguments)]
    fn edit(&mut self, ui: &mut Ui, rect: Rect, radius: f32, id: Id, value: &mut String, hint: &str, limit: usize, secret: bool) -> bool {
        // egui ne donne pas le curseur à un champ hors de la vue : il se perdait en route. Une case prend sa place le temps d'y arriver.
        if !ui.is_rect_visible(rect) {
            self.hit(ui, rect, id, hint);
            return false;
        }
        // egui impose cette couleur au texte d'aide, quoi qu'on lui donne.
        ui.visuals_mut().weak_text_color = Some(self.pal.muted);
        let edit = eframe::egui::TextEdit::singleline(value)
            .id(id)
            .hint_text(hint)
            .char_limit(limit)
            .password(secret)
            .font(FontId::proportional(15.0))
            .text_color(self.pal.text)
            .frame(eframe::egui::Frame::NONE)
            .align(Align2::LEFT_CENTER);
        let resp = ui.put(rect.shrink2(vec2(14.0, 4.0)), edit);
        if !self.escaped {
            self.first.get_or_insert(id);
        }
        if resp.has_focus() {
            self.label = hint.into();
            self.reach(ui, rect, id);
            self.editing = true;
            self.ring(ui, rect, radius);
            // Une seule ligne : haut et bas n'y servent à rien, sinon à en sortir. egui les garderait.
            use eframe::egui::{FocusDirection, Key};
            for (key, way) in [(Key::ArrowUp, FocusDirection::Up), (Key::ArrowDown, FocusDirection::Down)] {
                if ui.input(|i| i.key_pressed(key)) {
                    ui.memory_mut(|m| m.move_focus(way));
                }
            }
        }
        resp.lost_focus()
    }

    pub fn shadow(&self, p: &Painter, rect: Rect, radius: f32, lift: u8) {
        let shadow = Shadow { offset: [0, (lift / 3) as i8], blur: lift * 2, spread: 0, color: Color32::from_black_alpha(self.pal.shadow) };
        p.add(shadow.as_shape(rect, radius));
    }

    pub fn glass(&self, p: &Painter, rect: Rect, radius: f32) {
        self.skin.panel(p, rect, radius, &self.pal, |p, r, rad, lift| self.shadow(p, r, rad, lift));
    }
}

/// Cette tuile avec le titre du dessus et le haut de la rangée suivante : sinon « bas » trouverait la barre de l'écran plus
/// proche que cette rangée encore cachée.
fn around(rect: Rect) -> Rect {
    Rect::from_min_max(rect.min - vec2(26.0, 60.0), rect.max + vec2(26.0, 240.0))
}

/// De combien avancer en `dt` secondes vers un but à `left` points : un ressort sans rebond, dont l'élan survit quand le but recule.
fn glide(left: f32, speed: &mut f32, dt: f32) -> f32 {
    const PULL: f32 = 18.0;
    let (push, calm) = ((*speed - PULL * left) * dt, (-PULL * dt).exp());
    *speed = (*speed - PULL * push) * calm;
    left + (push - left) * calm
}

/// De combien descendre le contenu pour montrer `goal` ; négatif pour le monter. Trop haut pour la vue, il n'en cache pas plus.
fn gap(goal: Rect, view: Rect) -> f32 {
    let (above, below) = (view.top() - goal.top(), goal.bottom() - view.bottom());
    if above > 0.0 { above.min((-below).max(0.0)) } else if below > 0.0 { -below.min(-above) } else { 0.0 }
}

/// Contour d'un rectangle arrondi, toujours avec le même nombre de points.
fn outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let c = rect.shrink(r);
    let corners = [(c.right_bottom(), 0.0), (c.left_bottom(), 0.5), (c.left_top(), 1.0), (c.right_top(), 1.5)];
    corners.iter().flat_map(|&(p, start)| (0..=12).map(move |i| p + r * Vec2::angled((start + i as f32 / 24.0) * PI))).collect()
}

/// Relie des points rangés par tranches de `across`. Les bords de ces formes s'effacent sur un pixel, comme ceux d'egui :
/// l'anticrénelage matériel, lui, quadruplait le travail de la puce graphique.
fn bands(mesh: &mut Mesh, across: u32, slices: u32, closed: bool) {
    for i in 0..slices - u32::from(!closed) {
        for k in 0..across - 1 {
            let (a, b) = (i * across + k, (i + 1) % slices * across + k);
            mesh.add_triangle(a, a + 1, b);
            mesh.add_triangle(b, a + 1, b + 1);
        }
    }
}

/// Dégradé vertical dans un rectangle arrondi.
/// Un grand saut dans une liste : Début/Fin au clavier, gâchettes LT/RT à la manette. −1, 0 ou 1.
pub fn jump(ui: &Ui) -> i32 {
    ui.input(|i| i.key_pressed(eframe::egui::Key::End) as i32 - i.key_pressed(eframe::egui::Key::Home) as i32)
}

/// Où un saut par lettre s'arrête dans `letters`, depuis `at` : le premier élément de la lettre suivante, ou de la précédente.
pub fn next_letter(letters: &[char], at: usize, step: i32) -> Option<usize> {
    let here = *letters.get(at)?;
    if step > 0 {
        return (at..letters.len()).find(|&k| letters[k] != here);
    }
    let before = (0..at).rev().find(|&k| letters[k] != here)?;
    Some((0..=before).rev().take_while(|&k| letters[k] == letters[before]).last().unwrap_or(before))
}

/// La lettre sous laquelle on range un titre.
pub fn initial(title: &str) -> char {
    let c = title.chars().find(|c| c.is_alphanumeric()).unwrap_or(' ');
    match c.to_lowercase().next().unwrap_or(c) {
        'à' | 'á' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        d if d.is_ascii_digit() => '#',
        other => other,
    }
}

pub fn gradient(p: &Painter, rect: Rect, radius: f32, [top, bottom]: [Color32; 2]) {
    let mut mesh = Mesh::default();
    let shade = |q: Pos2| top.lerp_to_gamma(bottom, ((q.y - rect.top()) / rect.height()).clamp(0.0, 1.0));
    let soft = 0.5 / p.pixels_per_point();
    let edge = outline(rect.shrink(soft), (radius - soft).max(0.0));
    for (q, faded) in edge.iter().zip(outline(rect.expand(soft), radius + soft)) {
        mesh.colored_vertex(*q, shade(*q));
        mesh.colored_vertex(faded, Color32::TRANSPARENT);
    }
    let n = edge.len() as u32;
    bands(&mut mesh, 2, n, true);
    mesh.colored_vertex(rect.center(), shade(rect.center()));
    (0..n).for_each(|i| mesh.add_triangle(2 * n, 2 * i, 2 * ((i + 1) % n)));
    p.add(Shape::mesh(mesh));
}

pub fn text(p: &Painter, pos: Pos2, anchor: Align2, s: &str, size: f32, bold: bool, color: Color32, max: f32) -> Rect {
    let shape = |size: f32| {
        let mut job = LayoutJob::simple_singleline(s.into(), font(size, bold), color);
        job.wrap = TextWrapping::truncate_at_width(max);
        p.layout_job(job)
    };
    // Une traduction peut être plus longue que le français : plus petite avant d'être coupée.
    let mut galley = shape(size);
    for less in [0.9, 0.8, 0.7] {
        if galley.elided {
            galley = shape(size * less);
        }
    }
    if galley.elided {
        overflow(s);
    }
    let rect = anchor.anchor_size(pos, galley.size());
    p.galley(rect.min, galley, color);
    rect
}

/// La largeur d'un texte en lettres latines : les signes d'Asie en valent presque deux.
pub fn breadth(s: &str) -> f32 {
    s.chars().map(|c| if c >= '\u{1100}' && !('\u{2000}'..'\u{2E80}').contains(&c) { 1.8 } else { 1.0 }).sum()
}

/// Texte sur plusieurs lignes ; `rows` borne la hauteur.
/// Une fenêtre au centre de l'écran ; `top` : l'autre écran, s'il y en a un. Vrai si on a touché à côté.
/// La hauteur de la barre d'Android sur l'écran du haut.
pub const BAR: f32 = 62.0;

/// Où en est l'arrivée de ce qui vient d'apparaître, de 0 à 1. Absent une image, il arrivera de nouveau.
pub fn arriving(ctx: &Context, id: Id, lasts: f32) -> f32 {
    let (frame, now) = (ctx.cumulative_frame_nr(), ctx.input(|i| i.time));
    let since = ctx.data_mut(|d| {
        let seen = d.get_temp_mut_or(id.with("arrivée"), (frame, now));
        *seen = (frame, if seen.0 + 1 < frame { now } else { seen.1 });
        seen.1
    });
    let t = ((now - since) as f32 / lasts).min(1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    t
}

/// Un peu trop grande, puis à sa taille : le petit rebond des menus de console. `t` : de 0 à 1.
pub fn surge(ui: &mut Ui, r: Rect, t: f32, draw: impl FnOnce(&mut Ui)) {
    if t >= 1.0 {
        return draw(ui);
    }
    let u = t - 1.0;
    let size = 0.45 + 0.55 * (1.0 + 2.9 * u * u * u + 1.9 * u * u);
    let shift = r.center().to_vec2() * (1.0 - size) + vec2(0.0, 30.0 * u * u);
    ui.with_visual_transform(eframe::egui::emath::TSTransform::new(shift, size), |ui| {
        ui.set_opacity((t * 2.5).min(1.0));
        draw(ui);
    });
}

/// Monte de `drop` points en se dévoilant, sans rebond : une grande surface reste calme. `t` : de 0 à 1 ; `from` et `dim` : la taille et
/// l'opacité de départ.
pub fn rise(ui: &mut Ui, r: Rect, t: f32, (from, drop, dim): (f32, f32, f32), draw: impl FnOnce(&mut Ui)) {
    let left = 1.0 - eframe::egui::emath::easing::cubic_out(t);
    // Toujours dans un cadre à part : arrivée finie, ce qui défile dedans garde son nom, donc sa place.
    if left <= 0.0 {
        ui.scope(draw);
        return;
    }
    let size = 1.0 - (1.0 - from) * left;
    ui.with_visual_transform(eframe::egui::emath::TSTransform::new(r.center().to_vec2() * (1.0 - size) + vec2(0.0, drop * left), size), |ui| {
        ui.set_opacity((dim + t * 2.0).min(1.0));
        draw(ui);
    });
}

pub fn popup(ctx: &Context, name: &str, size: Vec2, veil: u8, top: Option<Rect>, show: impl FnOnce(&mut Ui, Rect)) -> bool {
    let id = Id::unique(name);
    // Elle grandit un peu et le fond s'assombrit avec elle : on voit d'où vient la fenêtre.
    let t = arriving(ctx, id, 0.26);
    let veil = Color32::from_black_alpha((f32::from(veil) * (t * 2.0).min(1.0)) as u8);
    let show = |ui: &mut Ui, rect: Rect| rise(ui, rect, t, (0.95, 18.0, 0.0), |ui| show(ui, rect));
    let Some(top) = top else {
        let modal = eframe::egui::Modal::new(id).backdrop_color(veil).frame(eframe::egui::Frame::NONE);
        return modal.show(ctx, |ui| { let (rect, _) = ui.allocate_exact_size(size, Sense::hover()); show(ui, rect) }).backdrop_response.clicked();
    };
    // Une grande fenêtre descend sous la barre du haut, qui cacherait son titre.
    let below = top.with_min_y(top.top() + BAR);
    let rect = Rect::from_center_size(if size.y > top.height() - 2.0 * BAR { below.center() } else { top.center() }, size);
    eframe::egui::Area::new(id).order(eframe::egui::Order::Foreground).fixed_pos(rect.min).constrain(false).fade_in(false).show(ctx, |ui| {
        ui.set_clip_rect(top);
        ui.painter().rect_filled(top, 0.0, veil);
        ui.allocate_exact_size(size, Sense::hover());
        show(ui, rect);
    });
    false
}

pub fn paragraph(p: &Painter, pos: Pos2, s: &str, size: f32, bold: bool, color: Color32, width: f32, rows: usize) -> Rect {
    let mut job = LayoutJob::simple(glued(s), font(size, bold), color, width);
    job.wrap.max_rows = rows;
    let galley = p.layout_job(job);
    if galley.elided {
        overflow(s);
    }
    let rect = Rect::from_min_size(pos, galley.size());
    p.galley(pos, galley, color);
    rect
}

/// Le français met une espace avant « : » ou « ! » : insécable, le signe ne passe jamais seul à la ligne.
fn glued(s: &str) -> String {
    [':', ';', '!', '?', '»', '·'].iter().fold(s.replace("« ", "«\u{a0}"), |s, c| s.replace(&format!(" {c}"), &format!("\u{a0}{c}")))
}

/// Avec `DECOMPII_DEBORDS=<fichier>`, chaque texte coupé faute de place y est noté une fois (voir outils/captures.ps1).
fn overflow(s: &str) {
    static SEEN: std::sync::Mutex<Option<std::collections::HashSet<String>>> = std::sync::Mutex::new(None);
    let Some(file) = std::env::var_os("DECOMPII_DEBORDS") else { return };
    let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if seen.get_or_insert_default().insert(s.to_string()) {
        use std::io::Write;
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(file).and_then(|mut f| writeln!(f, "{}", s.replace('\n', " ")));
    }
}

pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(size, if bold { FontFamily::Name("bold".into()) } else { FontFamily::Proportional })
}

/// Ce qui dépasse à droite et au-dessus d'une boîte en carton, pour une hauteur de 1. Vue surtout par la tranche, qui
/// porte le logo ; la vraie fait 23 mm pour 125 sur Game Boy, 29 pour 135 sur Nintendo 64.
pub const CARTON: Vec2 = vec2(0.16, 0.05);

/// Les côtés d'une boîte en carton : comme les vraies, d'une seule couleur, avec le logo du jeu.
pub struct Sides {
    pub color: Color32,
    pub logo: Option<(TextureId, Vec2)>,
}

/// Une boîte en carton vue de trois quarts, entière dans `area` : sa face, son dessus et sa tranche.
pub fn carton(p: &Painter, area: Rect, tex: TextureId, size: Vec2, sides: Sides) {
    let k = (area.width() / (size.x + CARTON.x * size.y)).min(area.height() / (size.y * (1.0 + CARTON.y)));
    let (face, d) = (size * k, CARTON * size.y * k);
    let front = Rect::from_center_size(area.center() + vec2(-d.x, d.y) / 2.0, face);
    let out = vec2(d.x, -d.y);
    let quad = |tex: TextureId, at: Pos2, x: Vec2, y: Vec2, colors: [Color32; 2]| {
        let mut mesh = Mesh::with_texture(tex);
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            mesh.vertices.push(eframe::egui::epaint::Vertex { pos: at + x * u + y * v, uv: if tex == TextureId::default() { eframe::egui::epaint::WHITE_UV } else { pos2(u, v) }, color: colors[v as usize] });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(mesh);
    };
    // La lumière vient d'en haut : dessus clair, tranche dans l'ombre, de plus en plus vers le fond.
    let tint = |c: Color32, light: f32| c.lerp_to_gamma(Color32::BLACK, 1.0 - light);
    let white = TextureId::default();
    quad(white, front.left_top() + out, vec2(face.x, 0.0), -out, [sides.color.lerp_to_gamma(Color32::WHITE, 0.18), sides.color.lerp_to_gamma(Color32::WHITE, 0.3)]);
    quad(white, front.right_top() + out, vec2(0.0, face.y), -out, [tint(sides.color, 0.62), tint(sides.color, 0.8)]);
    // Le logo se lit de haut en bas.
    if let Some((logo, s)) = sides.logo {
        let thick = 0.84f32.min(0.86 * face.y * s.y / (s.x * d.x));
        let wide = vec2(0.0, thick * d.x * s.x / s.y);
        let corner = front.right_top() + out + (vec2(0.0, face.y) - wide) / 2.0 - out * ((1.0 - thick) / 2.0);
        quad(logo, corner, wide, -out * thick, [tint(Color32::WHITE, 0.82), tint(Color32::WHITE, 0.96)]);
    }
    picture(p, front, 0.0, tex, FULL, Color32::WHITE);
    // Les arêtes du carton accrochent la lumière, son bord du fond la perd.
    let edge = Stroke::new(1.0, Color32::from_white_alpha(80));
    p.line_segment([front.left_top(), front.right_top()], edge);
    p.line_segment([front.right_top(), front.right_bottom()], edge);
    p.line_segment([front.right_top(), front.right_top() + out], Stroke::new(1.0, Color32::from_black_alpha(70)));
}

pub fn picture(p: &Painter, rect: Rect, radius: f32, tex: TextureId, uv: Rect, tint: Color32) {
    p.add(RectShape::filled(rect, CornerRadius::from(radius), tint).with_texture(tex, uv));
}

/// Un cran de molette dans `area` : 1 vers le bas, -1 vers le haut. Un pavé tactile en envoie des dizaines : un à la fois.
pub fn wheel(ui: &Ui, area: Rect) -> i32 {
    if !ui.rect_contains_pointer(area) {
        return 0;
    }
    let (turn, time) = ui.input(|i| {
        let turn: f32 = i.events.iter().map(|e| if let eframe::egui::Event::MouseWheel { delta, .. } = e { delta.x + delta.y } else { 0.0 }).sum();
        (turn, i.time)
    });
    let id = Id::unique("dernier cran");
    if turn == 0.0 || time - ui.data(|d| d.get_temp::<f64>(id)).unwrap_or(-1.0) < 0.12 {
        return 0;
    }
    ui.data_mut(|d| d.insert_temp(id, time));
    -turn.signum() as i32
}

/// Rubans ondulants en bas de l'écran.
pub fn waves(p: &Painter, rect: Rect, time: f32, color: Color32) {
    for (n, (height, speed, alpha)) in [(0.30, 0.16, 0.10), (0.20, -0.22, 0.13), (0.11, 0.30, 0.16)].into_iter().enumerate() {
        let mut mesh = Mesh::default();
        let tint = color.gamma_multiply(alpha);
        for i in 0..=48u32 {
            let x = i as f32 / 48.0;
            let swell = (x * TAU * (0.8 + n as f32 * 0.3) + time * speed * TAU).sin() * 0.035 + (x * 9.0 - time * speed).cos() * 0.012;
            let px = rect.left() + x * rect.width();
            let py = rect.bottom() - (height + swell) * rect.height();
            mesh.colored_vertex(pos2(px, py - 1.0 / p.pixels_per_point()), Color32::TRANSPARENT);
            mesh.colored_vertex(pos2(px, py), tint);
            mesh.colored_vertex(pos2(px, rect.bottom()), tint);
        }
        bands(&mut mesh, 3, 49, false);
        p.add(Shape::mesh(mesh));
    }
}

/// Des rideaux de lumière qui descendent du haut de l'écran.
pub fn aurora(p: &Painter, rect: Rect, time: f32, color: Color32) {
    for n in 0..3 {
        let shift = n as f32;
        let mut mesh = Mesh::default();
        // Chaque rideau tire vers une autre teinte.
        let tint = color.lerp_to_gamma([TEAL, GREEN, IRIS][n], 0.6);
        for i in 0..=48u32 {
            let x = i as f32 / 48.0;
            let fold = (x * (7.0 + shift * 3.0) + time * (0.25 + shift * 0.08)).sin() * 0.5 + (x * 13.0 - time * 0.18 + shift).sin() * 0.3;
            let px = rect.left() + x * rect.width();
            let crest = rect.top() + (0.10 + shift * 0.09 + fold * 0.07) * rect.height();
            let glow = tint.gamma_multiply(0.16 + 0.16 * (x * 21.0 + time * 0.7 + shift * 2.0).sin().abs());
            mesh.colored_vertex(pos2(px, crest - rect.height() * 0.06), Color32::TRANSPARENT);
            mesh.colored_vertex(pos2(px, crest), glow);
            mesh.colored_vertex(pos2(px, crest + rect.height() * (0.45 + 0.08 * fold)), Color32::TRANSPARENT);
        }
        bands(&mut mesh, 3, 49, false);
        p.add(Shape::mesh(mesh));
    }
}

/// Visage tiré de la clé publique : chacun reconnaît un ami sans échanger d'image.
pub fn avatar(p: &Painter, c: Pos2, r: f32, seed: &[u8; 32], dim: bool) {
    let hue = eframe::egui::ecolor::Hsva::new(seed[0] as f32 / 255.0, if dim { 0.12 } else { 0.52 }, if dim { 0.5 } else { 0.92 }, 1.0);
    p.circle_filled(c, r, Color32::from(hue));
    let eye = r * (0.10 + seed[1] as f32 / 255.0 * 0.07);
    let gap = r * (0.26 + seed[2] as f32 / 255.0 * 0.14);
    for x in [-gap, gap] {
        p.circle_filled(c + vec2(x, -r * 0.12), eye, INK);
    }
    let (wide, deep) = (r * (0.24 + seed[3] as f32 / 255.0 * 0.16), r * (0.08 + seed[4] as f32 / 255.0 * 0.2));
    let smile = (0..=10).map(|i| i as f32 / 5.0 - 1.0).map(|t| c + vec2(t * wide, r * 0.22 + deep * (1.0 - t * t))).collect();
    p.line(smile, Stroke::new((r * 0.1).max(1.5), INK));
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Home,
    Pad,
    Box,
    Disk,
    Save,
    Banana,
    Note,
    Smile,
    Star,
    Sliders,
    Power,
    Screen,
    Links,
    Bluetooth,
    Sound,
    Sun,
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Folder,
    #[cfg_attr(target_os = "android", allow(dead_code))]
    Sheet,
}

/// L'interrupteur de `id`. Son bouton s'étire en chemin, dépasse un peu, puis se cale.
pub fn switch(ui: &Ui, track: Rect, id: Id, on: bool, pal: &Pal) {
    let (p, id) = (ui.painter(), id.with("glisse"));
    let go = ui.ctx().animate_bool_with_time_and_easing(id, on, 0.28, eframe::egui::emath::easing::back_out);
    let go = if go > 1.0 { 1.0 + (go - 1.0) * 0.6 } else { go.max(go * 0.6) };
    let (slide, stretch) = (go.clamp(0.0, 1.0), 7.0 * (go * (1.0 - go) * 4.0).max(0.0));
    let round = track.height() / 2.0;
    p.rect_filled(track, round, pal.text.gamma_multiply(0.14).lerp_to_gamma(pal.accent, slide));
    p.rect_stroke(track, round, Stroke::new(1.0, pal.edge), StrokeKind::Inside);
    let knob = pos2(track.left() + round + (track.width() - track.height()) * go, track.center().y);
    p.rect_filled(Rect::from_center_size(knob, Vec2::splat(track.height() - 8.0) + vec2(stretch, 0.0)), round - 4.0, Color32::WHITE);
}

/// Icônes du dock, dessinées.
pub fn icon(p: &Painter, c: Pos2, s: f32, which: Icon, color: Color32) {
    let at = |x: f32, y: f32| c + vec2(x, y) * s;
    let line = Stroke::new(s * 0.17, color);
    let rect = |x0, y0, x1, y1| Rect::from_min_max(at(x0, y0), at(x1, y1));
    match which {
        Icon::Folder => {
            p.rect_filled(rect(-1.0, -0.75, -0.05, 0.0), s * 0.15, color);
            p.rect_filled(rect(-1.0, -0.5, 1.0, 0.8), s * 0.18, color);
        }
        Icon::Sheet => {
            p.rect_stroke(rect(-0.65, -0.85, 0.65, 0.85), s * 0.15, line, StrokeKind::Middle);
            for y in [-0.3, 0.05, 0.4] {
                p.line_segment([at(-0.3, y), at(0.3, y)], line);
            }
        }
        Icon::Save => {
            // Une disquette.
            p.rect_stroke(rect(-0.85, -0.85, 0.85, 0.85), s * 0.2, line, StrokeKind::Middle);
            p.rect_filled(rect(-0.4, -0.85, 0.4, -0.25), s * 0.05, color);
            p.rect_stroke(rect(-0.5, 0.2, 0.5, 0.85), s * 0.05, line, StrokeKind::Middle);
        }
        Icon::Home => {
            p.line(vec![at(-1.0, 0.0), at(0.0, -0.9), at(1.0, 0.0)], line);
            p.line(vec![at(-0.7, -0.1), at(-0.7, 0.85), at(0.7, 0.85), at(0.7, -0.1)], line);
            p.rect_filled(rect(-0.2, 0.25, 0.2, 0.85), s * 0.08, color);
        }
        Icon::Pad => {
            p.rect_stroke(rect(-1.15, -0.65, 1.15, 0.65), s * 0.6, line, StrokeKind::Middle);
            p.line_segment([at(-0.85, 0.0), at(-0.25, 0.0)], line);
            p.line_segment([at(-0.55, -0.3), at(-0.55, 0.3)], line);
            p.circle_filled(at(0.4, 0.18), s * 0.14, color);
            p.circle_filled(at(0.72, -0.18), s * 0.14, color);
        }
        Icon::Box => {
            p.line_segment([at(0.0, -0.95), at(0.0, 0.3)], line);
            p.line(vec![at(-0.45, -0.12), at(0.0, 0.34), at(0.45, -0.12)], line);
            p.line(vec![at(-0.95, 0.2), at(-0.95, 0.85), at(0.95, 0.85), at(0.95, 0.2)], line);
        }
        Icon::Disk => {
            p.rect_stroke(rect(-1.0, -0.7, 1.0, 0.7), s * 0.3, line, StrokeKind::Middle);
            p.line_segment([at(-1.0, 0.15), at(1.0, 0.15)], line);
            p.circle_filled(at(0.6, 0.43), s * 0.13, color);
        }
        Icon::Banana => {
            let bend = |[a, b, c]: [(f32, f32); 3]| {
                let mix = |i: i32, a: f32, b: f32, c: f32| {
                    let t = i as f32 / 12.0;
                    a * (1.0 - t).powi(2) + b * 2.0 * t * (1.0 - t) + c * t * t
                };
                (0..=12).map(move |i| at(mix(i, a.0, b.0, c.0), mix(i, a.1, b.1, c.1)))
            };
            // Un croissant ventru, sa queue en haut et son bout sombre en bas.
            let back = bend([(0.74, -0.6), (1.22, 1.3), (-0.86, 0.94)]);
            let belly = bend([(-0.98, 0.56), (0.02, 0.4), (0.3, -0.56)]);
            p.add(Shape::closed_line(back.chain(belly).chain([at(0.34, -1.0), at(0.66, -1.0)]).collect(), line));
            p.line(bend([(-0.5, 0.68), (0.36, 0.6), (0.58, -0.22)]).collect(), Stroke::new(s * 0.1, color));
        }
        Icon::Note => {
            p.circle_filled(at(-0.52, 0.62), s * 0.32, color);
            p.circle_filled(at(0.6, 0.42), s * 0.32, color);
            p.line(vec![at(-0.28, 0.62), at(-0.28, -0.68), at(0.84, -0.9), at(0.84, 0.42)], line);
            p.line_segment([at(-0.28, -0.28), at(0.84, -0.5)], line);
        }
        Icon::Smile => {
            p.rect_stroke(rect(-0.92, -0.92, 0.92, 0.92), s * 0.5, line, StrokeKind::Middle);
            p.circle_filled(at(-0.34, -0.22), s * 0.13, color);
            p.circle_filled(at(0.34, -0.22), s * 0.13, color);
            let smile = (0..=8).map(|i| i as f32 / 4.0 - 1.0).map(|t| at(t * 0.44, 0.22 + 0.24 * (1.0 - t * t))).collect();
            p.line(smile, line);
        }
        Icon::Star => {
            let tip = |k: usize| {
                let (a, far) = (-PI / 2.0 + k as f32 * PI / 5.0, if k.is_multiple_of(2) { 1.05 } else { 0.5 });
                at(a.cos() * far, a.sin() * far)
            };
            p.add(Shape::closed_line((0..10).map(tip).collect(), line));
        }
        Icon::Power => {
            let arc = (0..=20).map(|i| (-0.5 + 0.18 + i as f32 / 20.0 * 1.64) * PI).map(|a| at(a.cos() * 0.9, a.sin() * 0.9)).collect();
            p.line(arc, line);
            p.line_segment([at(0.0, -1.05), at(0.0, -0.1)], line);
        }
        Icon::Screen => {
            p.rect_stroke(rect(-1.05, -0.8, 1.05, 0.5), s * 0.25, line, StrokeKind::Middle);
            p.line_segment([at(-0.45, 0.9), at(0.45, 0.9)], line);
        }
        Icon::Bluetooth => {
            p.line([(-0.5, -0.5), (0.5, 0.5), (0.0, 1.0), (0.0, -1.0), (0.5, -0.5), (-0.5, 0.5)].map(|(x, y)| at(x, y)).to_vec(), line);
        }
        Icon::Sound => {
            p.add(Shape::convex_polygon([(-0.95, -0.35), (-0.55, -0.35), (-0.05, -0.8), (-0.05, 0.8), (-0.55, 0.35), (-0.95, 0.35)].map(|(x, y)| at(x, y)).to_vec(), color, Stroke::NONE));
            for far in [0.42, 0.85] {
                p.line((0..=10).map(|i| (-0.28 + i as f32 * 0.056) * PI).map(|a| at(0.1 + a.cos() * far, a.sin() * far)).collect(), line);
            }
        }
        Icon::Sun => {
            p.circle_filled(c, s * 0.42, color);
            for k in 0..8 {
                let way = Vec2::angled(k as f32 * PI / 4.0) * s;
                p.line_segment([c + way * 0.68, c + way], line);
            }
        }
        Icon::Links => {
            // Trois ondes au-dessus d'un point.
            for far in [0.55, 1.05, 1.55] {
                p.line((0..=12).map(|i| (-0.75 + i as f32 / 24.0) * PI).map(|a| at(a.cos() * far, 0.7 + a.sin() * far)).collect(), line);
            }
            p.circle_filled(at(0.0, 0.7), s * 0.17, color);
        }
        Icon::Sliders => {
            for (y, x) in [(-0.62, 0.35), (0.0, -0.4), (0.62, 0.15)] {
                p.line_segment([at(-0.95, y), at(0.95, y)], line);
                p.circle_filled(at(x, y), s * 0.26, color);
            }
        }
    }
}

pub fn heart(p: &Painter, c: Pos2, s: f32, color: Color32) {
    let left = c + vec2(-0.45, -0.2) * s;
    let right = c + vec2(0.45, -0.2) * s;
    p.circle_filled(left, s * 0.52, color);
    p.circle_filled(right, s * 0.52, color);
    p.add(Shape::convex_polygon(vec![c + vec2(-0.9, 0.06) * s, c + vec2(0.9, 0.06) * s, c + vec2(0.0, 1.0) * s], color, Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_view_moves_only_as_needed() {
        let view = Rect::from_min_max(pos2(0.0, 100.0), pos2(500.0, 500.0));
        let tile = |top: f32, bottom: f32| Rect::from_min_max(pos2(0.0, top), pos2(50.0, bottom));
        assert_eq!(gap(tile(200.0, 400.0), view), 0.0);
        assert_eq!(gap(tile(450.0, 650.0), view), -150.0);
        assert_eq!(gap(tile(0.0, 200.0), view), 100.0);
        assert_eq!(gap(tile(50.0, 700.0), view), 0.0); // plus haute que la vue : elle ne va pas et vient
        assert_eq!(gap(tile(150.0, 700.0), view), -50.0);
    }

    #[test]
    fn a_held_key_scrolls_evenly() {
        let (mut left, mut speed, mut steps) = (0.0, 0.0, vec![]);
        for frame in 0..240 {
            left += if frame % 12 == 0 { 54.0 } else { 0.0 }; // une ligne tous les dixièmes de seconde
            let step = glide(left, &mut speed, 1.0 / 120.0);
            left -= step;
            steps.push(step);
        }
        let last = &steps[200..];
        let (low, high) = (last.iter().copied().fold(f32::MAX, f32::min), last.iter().copied().fold(0.0, f32::max));
        assert!(low > 3.5 && high < 5.2, "{low} {high}"); // 4,5 points par image en moyenne
        let total: f32 = (0..120).map(|_| { let s = glide(left, &mut speed, 1.0 / 120.0); left -= s; s }).sum();
        assert!(total > 0.0 && left.abs() < 0.5);
    }
}

#[cfg(test)]
mod jump_tests {
    use super::*;

    #[test]
    fn jumps_land_on_the_first_of_a_letter() {
        let letters: Vec<char> = ["Animal", "Étrange", "Elite", "Fire", "Fox", "Zelda"].iter().map(|t| initial(t)).collect();
        assert_eq!(letters, ['a', 'e', 'e', 'f', 'f', 'z']);
        assert_eq!(next_letter(&letters, 0, 1), Some(1));
        assert_eq!(next_letter(&letters, 1, 1), Some(3));
        assert_eq!(next_letter(&letters, 4, -1), Some(1));
        assert_eq!(next_letter(&letters, 5, 1), None);
        assert_eq!(next_letter(&letters, 0, -1), None);
    }
}
