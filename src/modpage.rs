//! La page des mods d'un jeu, celle de chaque mod, et la place qu'ils prennent.
use crate::{
    App, Event, Tab,
    library::Game,
    mods::{self, Mod, Shelf},
    screens::scroll,
    sheet::Flow,
    storage::size,
    ui::{self, CORAL, GREEN, Kind, gradient, paragraph, text},
};
use eframe::egui::{Align2, Color32, Id, OpenUrl, Painter, Rect, Stroke, StrokeKind, Ui, pos2, vec2};
use std::{collections::HashMap, process::Command};

pub struct ModsPage {
    pub game: Game,
    mine: Vec<Mod>,
    /// Place libre et place totale du disque des mods.
    disk: Option<(u64, u64)>,
    /// Le mod ouvert en grand, par son numéro et son nom, et l'image montrée.
    open: Option<(String, String)>,
    shot: usize,
    online: Vec<Mod>,
    page: u32,
    more: bool,
    loading: bool,
    error: String,
    /// Mod en cours d'installation ou de changement : un à la fois.
    busy: Option<String>,
    /// Pourquoi un mod n'a pas pu s'installer, affiché à sa place.
    refused: HashMap<String, String>,
}

/// Ce que `confirm` retient quand on demande avant de supprimer ce mod.
fn doom(m: &Mod) -> String {
    format!("mod:{}:{}", m.id, m.name)
}

impl App {
    fn mods_script(&self, game: &Game) -> Option<Command> {
        game.engine.mods_script(&self.cfg.engines.get(game.engine.id)?.root)
    }

    pub fn open_mods(&mut self, game: &Game) {
        if !matches!(self.tab, Tab::Settings | Tab::Mods) {
            self.switch(Tab::Games);
        }
        self.confirm = None;
        self.mods = Some(ModsPage {
            mine: mods::list(game),
            disk: None,
            open: None,
            shot: 0,
            game: game.clone(),
            online: vec![],
            page: 0,
            more: false,
            loading: false,
            error: String::new(),
            busy: None,
            refused: HashMap::new(),
        });
        // Peser de gros packs de textures figerait la fenêtre.
        let game = game.clone();
        self.background(async move { tokio::task::spawn_blocking(move || Event::ModsMine { key: game.key.clone(), mine: mods::installed(&game) }).await.ok() });
        self.more_mods();
    }

    fn more_mods(&mut self) {
        let Some(page) = &mut self.mods else { return };
        (page.loading, page.error) = (true, String::new());
        let (game, number) = (page.game.clone(), page.page + 1);
        self.ask_mods(game, number, false);
    }

    /// `ahead` : seulement pour la garder, avant que le joueur la demande.
    fn ask_mods(&self, game: Game, number: u32, ahead: bool) {
        let (script, http, cache) = (self.mods_script(&game), self.http.clone(), self.dir.join("images"));
        self.background(async move {
            let key = game.key.clone();
            let found = tokio::task::spawn_blocking(move || mods::online(&http, script, &game, number, &cache)).await.ok()?;
            (!ahead).then_some(Event::ModsFound { key, page: number, found })
        });
    }

    pub fn mods_found(&mut self, key: &str, number: u32, found: Result<(Vec<Mod>, bool), String>) {
        let Some(page) = self.mods.as_mut().filter(|p| p.game.key == key && p.page + 1 == number) else { return };
        page.loading = false;
        match found {
            Ok((found, more)) => {
                page.online.extend(found);
                (page.page, page.more) = (number, more);
                let ahead = more.then(|| page.game.clone());
                // La liste vient d'arriver : le curseur attendait sur « Retour », faute de mieux.
                let first = page.mine.first().map(|m| ("changer", m)).or(page.online.first().map(|m| ("installer", m)));
                if let Some((what, m)) = first.filter(|_| number == 1) {
                    self.ux.refocus = Some(Id::unique(("mod", what, &m.id, &m.name)));
                }
                if let Some(game) = ahead {
                    self.ask_mods(game, number + 1, true);
                }
            }
            Err(e) => page.error = e,
        }
    }

    /// Travail sur un mod, en arrière-plan ; rend la phrase à montrer.
    fn mod_work(&mut self, id: &str, work: impl FnOnce(Option<Command>, &Game) -> Result<String, String> + Send + 'static) {
        if self.moving_files() {
            return;
        }
        let Some(page) = &self.mods else { return };
        if self.modding.is_some() {
            return self.toast(tr!("Un mod est déjà en cours d'installation"));
        }
        if self.running.as_ref().is_some_and(|r| r.key == page.game.key) {
            return self.toast(tr!("Ferme d'abord le jeu"));
        }
        let (game, id) = (page.game.clone(), id.to_string());
        let script = self.mods_script(&game);
        self.modding = Some(game.key.clone());
        if let Some(page) = &mut self.mods {
            page.busy = Some(id.clone());
            page.refused.remove(&id);
        }
        self.background(async move {
            let key = game.key.clone();
            let work = move || {
                let done = work(script, &game);
                (done, mods::installed(&game))
            };
            let (done, mine) = tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| (Err(e.to_string()), Shelf { mods: vec![], disk: None }));
            Some(Event::ModDone { key, id, done, mine })
        });
    }

    pub fn my_mods(&mut self, key: &str, mine: Shelf) {
        if let Some(page) = self.mods.as_mut().filter(|p| p.game.key == key) {
            (page.mine, page.disk) = (mine.mods, mine.disk);
        }
    }

    pub fn mod_done(&mut self, key: &str, id: &str, done: Result<String, String>, mine: Shelf) {
        if let Some(page) = self.mods.as_mut().filter(|p| p.game.key == key) {
            page.busy = None;
            (page.mine, page.disk) = (mine.mods, mine.disk);
            if let Err(e) = &done {
                page.refused.insert(id.into(), e.clone());
            }
        }
        self.toast(done.unwrap_or_else(|e| e));
    }

    pub fn mods_screen(&mut self, ui: &mut Ui, area: Rect) {
        let Some(page) = &self.mods else { return };
        let pal = self.ux.pal;
        let title = page.game.title.clone();
        let (loading, more, error, busy) = (page.loading, page.more, page.error.clone(), page.busy.clone());
        let rows: Vec<Mod> = page.mine.iter().chain(page.online.iter().filter(|o| page.mine.iter().all(|m| m.id != o.id))).cloned().collect();
        let mine = page.mine.len();
        if let Some(m) = page.open.as_ref().and_then(|(id, name)| rows.iter().find(|m| m.id == *id && m.name == *name)) {
            return self.mod_page(ui, area, m, busy.as_deref());
        }
        let back = match self.tab {
            Tab::Settings => tr!("Retour au stockage"),
            Tab::Mods => tr!("Retour à mes jeux"),
            _ => tr!("Retour au jeu"),
        };
        scroll(ui, area, "mods", |ui, space| {
            let head = text(ui.painter(), space.min, Align2::LEFT_TOP, &format!("Mods  ·  {title}"), 22.0, true, pal.text, space.width());
            let state = match (loading, mine) {
                (true, _) => tr!("Recherche sur GameBanana…").into(),
                (_, 0) if rows.is_empty() && error.is_empty() => tr!("GameBanana n'a encore aucun mod pour ce jeu").to_string(),
                (_, 0) => tr!("Aucun installé. Les plus téléchargés de GameBanana d'abord.").to_string(),
                (_, n) => tr!("{0} installé{1}. Puis les plus téléchargés de GameBanana.", n, if n > 1 { "s" } else { "" }),
            };
            text(ui.painter(), head.left_bottom() + vec2(0.0, 4.0), Align2::LEFT_TOP, &state, 14.0, false, pal.muted, space.width());
            self.mods_disk(ui, Rect::from_min_size(space.min + vec2(0.0, 64.0), vec2(space.width(), 84.0)), busy.is_some());
            let mut y = space.top() + 160.0;
            for m in &rows {
                let r = Rect::from_min_size(pos2(space.left(), y), vec2(space.width(), 128.0));
                y += 140.0;
                self.mod_row(ui, r, m, busy.as_deref());
            }
            if !error.is_empty() {
                let end = paragraph(ui.painter(), pos2(space.left(), y), &error, 15.0, true, pal.ink(CORAL), space.width(), 3);
                y = end.bottom() + 16.0;
            }
            let mut flow = Flow { at: pos2(space.left(), y), left: space.left(), width: space.width() };
            if !loading && more && flow.button(self, ui, Id::unique("suite mods"), tr!("Voir la suite"), Kind::Plain) {
                self.more_mods();
            }
            if !loading && !error.is_empty() && flow.button(self, ui, Id::unique("réessayer mods"), tr!("Réessayer"), Kind::Plain) {
                self.more_mods();
            }
            if flow.button(self, ui, Id::unique("retour mods"), back, Kind::Plain) {
                self.back();
            }
            ui.allocate_space(vec2(1.0, y - space.top() + 74.0));
        });
        self.next_wall = self.next_wall.take().or_else(|| {
            let c = self.covers.get(&self.mods.as_ref()?.game.key)?.as_ref()?;
            Some(crate::Wall { blur: Some(c.blur.id()), accent: c.accent })
        });
    }

    fn mod_row(&mut self, ui: &Ui, r: Rect, m: &Mod, busy: Option<&str>) {
        let pal = self.ux.pal;
        let buttons = r.right() - 16.0;
        let left = r.with_max_x(buttons - 268.0);
        let more = self.ux.hit(ui, left, Id::unique(("mod", "fiche", &m.id, &m.name)), &m.name);
        if more.clicked() {
            self.confirm = None;
            if let Some(page) = &mut self.mods {
                (page.open, page.shot) = (Some((m.id.clone(), m.name.clone())), 0);
            }
            self.ux.refocus = Some(Id::unique(("mod", if m.on.is_some() { "changer" } else { "installer" }, &m.id, &m.name)));
        }
        if ui.is_rect_visible(r) {
            let p = ui.painter();
            gradient(p, r, 22.0, pal.plate);
            let art = Rect::from_min_size(r.min + vec2(10.0, 10.0), vec2(176.0, 108.0));
            if m.listed() {
                self.want_about(&m.id);
            }
            self.mod_shot(p, art, &format!("mod:{}", m.id));
            let room = buttons - 276.0 - art.right() - 18.0;
            let name = text(p, pos2(art.right() + 18.0, r.top() + 14.0), Align2::LEFT_TOP, &m.name, 17.0, true, pal.text, room);
            let mut at = name.left_bottom() + vec2(0.0, 12.0);
            if let Some(on) = m.on {
                p.circle_filled(at + vec2(5.0, 0.0), 5.0, if on { GREEN } else { pal.muted });
                let state = text(p, at + vec2(16.0, 0.0), Align2::LEFT_CENTER, if on { tr!("Activé") } else { tr!("Désactivé") }, 13.0, true, pal.text, 100.0);
                at.x = state.right() + 12.0;
            }
            text(p, at, Align2::LEFT_CENTER, &self.mod_facts(m), 13.0, false, pal.muted, art.right() + 18.0 + room - at.x);
            let loud = self.mod_note(m);
            let ink = if loud.is_some() { pal.ink(CORAL) } else { pal.text };
            let bold = loud.is_some();
            let about = loud.unwrap_or_else(|| self.about.get(&m.id).map_or(String::new(), |a| a.text.replace('\n', "  ")));
            paragraph(p, pos2(art.right() + 18.0, at.y + 13.0), &about, 13.0, bold, ink, room, 3);
            if more.has_focus() {
                self.ux.ring(ui, left, 22.0);
            }
        }
        let slot = |n: f32| Rect::from_min_size(pos2(buttons - n * 134.0 + 8.0, r.center().y - 20.0), vec2(126.0, 40.0));
        self.mod_buttons(ui, [slot(1.0), slot(2.0)], m, busy);
    }

    /// Une image de mod, qui remplit son cadre.
    fn mod_shot(&self, p: &Painter, art: Rect, key: &str) {
        match self.covers.get(key) {
            Some(Some(c)) => {
                let fill = art.size() / c.tex.resolution_vec2();
                let uv = Rect::from_center_size(pos2(0.5, 0.5), fill / fill.x.max(fill.y));
                ui::picture(p, art, 14.0, c.tex.id(), uv, Color32::WHITE);
            }
            _ => {
                p.rect_filled(art, 14.0, self.ux.pal.bg[0]);
                ui::icon(p, art.center(), 15.0, ui::Icon::Box, self.ux.pal.muted);
            }
        }
    }

    /// Auteur, sorte, et ce qu'il pèse : sur le disque, ou à télécharger.
    fn mod_facts(&self, m: &Mod) -> String {
        match self.about.get(&m.id).and_then(|a| a.sizes).filter(|_| m.on.is_none()) {
            Some((least, most)) if least == most => format!("{}  ·  {}", size(most), m.detail),
            Some((_, most)) => format!("{}  ·  {}", tr!("jusqu'à {0}", size(most)), m.detail),
            None => m.detail.clone(),
        }
    }

    /// Ce qui passe avant la description : la question avant de supprimer, ou le refus du moteur.
    fn mod_note(&mut self, m: &Mod) -> Option<String> {
        if m.on.is_some() && self.confirm == Some(doom(m)) {
            let after = if m.listed() { tr!("Tu pourras le réinstaller depuis GameBanana.") } else { tr!("Tu l'as ajouté toi-même : Decompii ne pourra pas le retélécharger.") };
            let question = tr!("Supprimer {0} de ton disque ? {1}", m.name, after);
            self.ux.spoken = question.clone();
            return Some(question);
        }
        self.mods.as_ref()?.refused.get(&m.id).cloned()
    }

    /// Referme la page d'un mod ; faux si aucune n'est ouverte.
    pub fn close_mod(&mut self) -> bool {
        let Some((id, name)) = self.mods.as_mut().and_then(|p| p.open.take()) else { return false };
        self.confirm = None;
        self.ux.refocus = Some(Id::unique(("mod", "fiche", &id, &name)));
        true
    }

    /// La place : ce que prennent les mods de ce jeu, ce qui reste sur leur disque, et de quoi en gagner.
    fn mods_disk(&mut self, ui: &Ui, r: Rect, busy: bool) {
        let Some(page) = &self.mods else { return };
        let (pal, p) = (self.ux.pal, ui.painter().clone());
        let (taken, disk) = (page.mine.iter().map(|m| m.bytes).sum::<u64>(), page.disk);
        let idle: Vec<&Mod> = page.mine.iter().filter(|m| m.idle()).collect();
        let (count, spare) = (idle.len(), idle.iter().map(|m| m.bytes).sum::<u64>());
        let asking = count > 0 && self.confirm.as_deref() == Some("mods écartés");
        gradient(&p, r, 22.0, pal.plate);
        let slot = |n: f32| Rect::from_min_size(pos2(r.right() - 8.0 - n * 158.0, r.center().y - 20.0), vec2(150.0, 40.0));
        let shown = if count > 0 { 2.0 } else { 1.0 };
        let (left, right) = (r.left() + 20.0, slot(shown).left() - 20.0);
        if asking {
            let question = tr!("Supprimer les mods désactivés ({0}) ? Tu pourras les réinstaller depuis GameBanana.", size(spare));
            paragraph(&p, pos2(left, r.top() + 20.0), &question, 14.0, true, pal.ink(CORAL), right - left, 2);
            self.ux.spoken = question;
        } else {
            text(&p, pos2(left, r.top() + 24.0), Align2::LEFT_CENTER, &tr!("Mods de ce jeu : {0}", size(taken)), 16.0, true, pal.ink(pal.second), (right - left) / 2.0);
            if let Some((free, total)) = disk {
                let color = if free < total / 10 { CORAL } else { GREEN };
                text(&p, pos2(right, r.top() + 24.0), Align2::RIGHT_CENTER, &tr!("{0} libres sur {1}", size(free), size(total)), 14.0, true, pal.ink(color), (right - left) / 2.0 - 12.0);
                let bar = Rect::from_min_max(pos2(left, r.top() + 48.0), pos2(right, r.top() + 60.0));
                let part = |bytes: u64| bar.width() * (bytes as f64 / total as f64) as f32;
                p.rect_filled(bar, 6.0, pal.bg[0]);
                p.rect_filled(bar.with_max_x(bar.left() + part(total - free).max(12.0)), 6.0, color.gamma_multiply(0.55));
                // Un mod de quelques Mo resterait invisible sur un grand disque.
                if taken > 0 {
                    p.rect_filled(bar.with_max_x(bar.left() + part(taken).max(12.0)), 6.0, pal.second);
                }
            }
        }
        if busy {
            return;
        }
        let id = |what: &str| Id::unique(("place des mods", what));
        if asking {
            if self.ux.button(ui, slot(2.0), id("nettoyer"), tr!("Annuler"), Kind::Plain) {
                self.confirm = None;
            }
            if self.ux.button(ui, slot(1.0), id("confirmer"), tr!("Supprimer"), Kind::Primary) {
                self.confirm = None;
                let cache = self.dir.join("images");
                self.mod_work("", move |_, game| mods::tidy(game).inspect(|()| mods::forget(&cache, game)).map(|()| tr!("{0} de libérés", size(spare))).map_err(|e| e.to_string()));
            }
            return;
        }
        if count > 0 && self.ux.button(ui, slot(2.0), id("nettoyer"), tr!("Nettoyer"), Kind::Plain) {
            self.confirm = Some("mods écartés".into());
        }
        if self.ux.button(ui, slot(1.0), id("déplacer"), tr!("Changer de disque"), Kind::Plain) {
            self.open_places();
        }
    }

    /// Un mod en grand : ses images, sa description entière, et ce qu'on peut en faire.
    fn mod_page(&mut self, ui: &mut Ui, area: Rect, m: &Mod, busy: Option<&str>) {
        let pal = self.ux.pal;
        if m.listed() {
            self.want_about(&m.id);
        }
        let about = self.about.get(&m.id).cloned().unwrap_or_default();
        let shot = self.mods.as_ref().map_or(0, |p| p.shot).min(about.images.len().saturating_sub(1));
        let key = |i: usize| format!("mod:{}:{i}", m.id);
        for (i, [small, large]) in about.images.iter().enumerate() {
            if !self.covers.contains_key(&key(i)) {
                self.want_picture(key(i), vec![large.clone(), small.clone()], None);
            }
        }
        scroll(ui, area, "mod", |ui, space| {
            let p = ui.painter().clone();
            let wide = (space.width() * 0.45).min(500.0);
            let art = Rect::from_min_size(space.min, vec2(wide, wide * 9.0 / 16.0));
            self.mod_shot(&p, art, &key(shot));
            let mut below = art.bottom();
            if about.images.len() > 1 {
                let step = (wide + 10.0) / 6.0;
                for i in 0..about.images.len() {
                    let r = Rect::from_min_size(pos2(art.left() + i as f32 * step, below + 10.0), vec2(step - 10.0, (step - 10.0) * 9.0 / 16.0));
                    let resp = self.ux.hit(ui, r, Id::unique(("image de mod", &m.id, i)), &tr!("Image {0} sur {1}", i + 1, about.images.len()));
                    self.mod_shot(&p, r, &key(i));
                    if i == shot {
                        p.rect_stroke(r, 14.0, Stroke::new(3.0, pal.accent), StrokeKind::Inside);
                    }
                    if resp.has_focus() {
                        self.ux.ring(ui, r, 14.0);
                    }
                    // À la manette, passer sur une image suffit à la voir en grand.
                    if (resp.clicked() || resp.gained_focus()) && let Some(page) = &mut self.mods {
                        page.shot = i;
                    }
                }
                below += 10.0 + (step - 10.0) * 9.0 / 16.0;
            }
            let (x, width) = (art.right() + 24.0, space.right() - art.right() - 24.0);
            let mut end = paragraph(&p, pos2(x, space.top()), &m.name, 22.0, true, pal.text, width, 3);
            if let Some(on) = m.on {
                let c = pos2(x + 6.0, end.bottom() + 18.0);
                p.circle_filled(c, 5.0, if on { GREEN } else { pal.muted });
                end = text(&p, c + vec2(14.0, 0.0), Align2::LEFT_CENTER, if on { tr!("Activé") } else { tr!("Désactivé") }, 14.0, true, pal.text, width - 20.0);
            }
            end = paragraph(&p, pos2(x, end.bottom() + 8.0), &self.mod_facts(m), 14.0, false, pal.muted, width, 3);
            let slot = |n: f32| Rect::from_min_size(pos2(x + n * 158.0, end.bottom() + 16.0), vec2(150.0, 42.0));
            // « Supprimer » n'est jamais le premier.
            self.mod_buttons(ui, if m.on.is_some() { [slot(1.0), slot(0.0)] } else { [slot(0.0), slot(1.0)] }, m, busy);
            let mut end = end.bottom() + 74.0;
            if let Some(note) = self.mod_note(m) {
                end = paragraph(&p, pos2(x, end), &note, 14.0, true, pal.ink(CORAL), width, 5).bottom() + 14.0;
            }
            let words = if about.text.is_empty() { tr!("Pas de description.") } else { &about.text };
            let words = paragraph(&p, pos2(x, end), words, 15.0, false, pal.text, width, 200);
            let y = below.max(words.bottom()) + 20.0;
            let mut flow = Flow { at: pos2(space.left(), y), left: space.left(), width: space.width() };
            if flow.button(self, ui, Id::unique("retour mod"), tr!("Retour aux mods"), Kind::Plain) {
                self.close_mod();
            }
            if m.listed() && flow.button(self, ui, Id::unique("page du mod"), tr!("Voir la page"), Kind::Plain) {
                self.ctx.open_url(OpenUrl::new_tab(format!("https://gamebanana.com/mods/{}", m.id)));
            }
            ui.allocate_space(vec2(1.0, y - space.top() + 74.0));
        });
    }

    /// Pas la place pour l'archive et ce qui en sort : inutile de télécharger.
    fn mod_fits(&self, m: &Mod) -> Result<(), String> {
        let least = self.about.get(&m.id).and_then(|a| a.sizes).map_or(0, |s| s.0) * 2;
        match self.mods.as_ref().and_then(|p| p.disk) {
            Some((free, _)) if free < least => Err(tr!("Pas assez de place : il faut environ {0}, il reste {1}.", size(least), size(free))),
            _ => Ok(()),
        }
    }

    /// Les boutons d'un mod, le premier étant le principal.
    fn mod_buttons(&mut self, ui: &Ui, slots: [Rect; 2], m: &Mod, busy: Option<&str>) {
        let pal = self.ux.pal;
        let asking = m.on.is_some() && self.confirm == Some(doom(m));
        let slot = |n: f32| slots[n as usize - 1];
        let id = |what: &str| Id::unique(("mod", what, &m.id, &m.name));
        let me = m.clone();
        if busy.is_some_and(|b| b == m.id) {
            text(ui.painter(), slot(1.0).right_center(), Align2::RIGHT_CENTER, tr!("En cours…"), 14.0, true, pal.ink(pal.second), 126.0);
            return;
        }
        match m.on {
            None => {
                if self.ux.button(ui, slot(1.0), id("installer"), tr!("Installer"), Kind::Primary) {
                    if let Err(e) = self.mod_fits(m) {
                        return self.toast(e);
                    }
                    let http = self.http.clone();
                    self.mod_work(&m.id, move |script, game| mods::install(&http, script, game, &me.id).map(|()| tr!("{0} est installé", me.name)));
                }
            }
            Some(_) if asking => {
                // « Annuler » prend le curseur : un double appui ne supprime rien.
                if self.ux.button(ui, slot(2.0), id("supprimer"), tr!("Annuler"), Kind::Plain) {
                    self.confirm = None;
                }
                if self.ux.button(ui, slot(1.0), id("confirmer"), tr!("Supprimer"), Kind::Primary) {
                    self.confirm = None;
                    let cache = self.dir.join("images");
                    self.mod_work(&m.id, move |_, game| mods::remove(&me, game).inspect(|()| mods::forget(&cache, game)).map(|()| tr!("{0} est supprimé", me.name)).map_err(|e| e.to_string()));
                }
            }
            Some(on) => {
                if self.ux.button(ui, slot(2.0), id("changer"), if on { tr!("Désactiver") } else { tr!("Activer") }, Kind::Plain) {
                    let done = if on { tr!("{0} est désactivé", m.name) } else { tr!("{0} est activé", m.name) };
                    let me = me.clone();
                    self.mod_work(&m.id, move |script, game| mods::set_on(&me, !on, game, script).map(|()| done));
                }
                if self.ux.button(ui, slot(1.0), id("supprimer"), tr!("Supprimer"), Kind::Plain) {
                    self.confirm = Some(doom(m));
                }
            }
        }
    }
}
