//! Decompii sur Android, dans l'APK de ctrnative : mêmes fichiers, même identité, mais son propre processus.
//! Le moteur y lit le jeu à ouvrir dans `menu.txt` ; ce qu'il écrit va dans `host.log`. La partie Java est dans `android/`.
use crate::{
    Event, Pick,
    banner::Banner,
    engines::{ENGINES, Progress},
    library::{Game, write_atomic},
    sounds::Cue,
    stage::Stage,
    ui::{INK, Pal},
};
use eframe::{
    egui::{
        self, ClippedPrimitive, Context, Id, Key, LayerId, Order, PointerButton, Pos2, RawInput, Rect, Shape, TouchDeviceId, TouchId, TouchPhase,
        epaint::{ClippedShape, Primitive}, layers::ShapeIdx, pos2, vec2,
    },
    egui_glow,
    glow::{self, HasContext},
};
use android_activity::AndroidApp;
use jni::{
    JNIEnv, JavaVM,
    objects::{JClass, JObject, JString, JValue},
    sys::{jboolean, jfloat, jint},
};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        mpsc::Sender,
    },
    time::{Duration, Instant, SystemTime},
};

type Send = Box<dyn Fn(Event) + std::marker::Send + Sync>;

static APP: OnceLock<AndroidApp> = OnceLock::new();
static OUT: OnceLock<(Context, Send)> = OnceLock::new();
static INPUT: Mutex<Vec<Signal>> = Mutex::new(vec![]);
static TYPED: Mutex<Option<(String, String)>> = Mutex::new(None);
static PICKED: Mutex<Option<Pick>> = Mutex::new(None);

enum Signal {
    Key(Key),
    Arrow(Key, bool),
    /// Un bouton, sous la lettre écrite dessus.
    Button(&'static str, bool),
    Stick(f32, f32),
    /// Les deux sticks (y vers le haut) et les gâchettes, pour le test des boutons.
    Axes([f32; 4], [f32; 2]),
    /// Le nom de la manette touchée.
    Named(String),
    /// Vrai : sur l'écran de la bannière.
    Finger(jint, u64, Pos2, bool),
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(level: i32, tag: *const std::ffi::c_char, text: *const std::ffi::c_char) -> i32;
}

pub fn log(text: &str) {
    if let Ok(text) = std::ffi::CString::new(text) {
        // SAFETY: deux textes terminés par zéro, vivants pendant l'appel.
        unsafe { __android_log_write(5, c"decompii".as_ptr(), text.as_ptr()) };
    }
}

#[unsafe(no_mangle)]
fn android_main(app: AndroidApp) {
    std::panic::set_hook(Box::new(|why| log(&why.to_string())));
    let _ = APP.set(app);
    if let Err(e) = crate::main() {
        log(&format!("arrêt : {e}"));
    }
    std::process::exit(0);
}

pub fn app() -> Option<AndroidApp> {
    APP.get().cloned()
}

pub fn data_dir() -> PathBuf {
    APP.get().and_then(AndroidApp::internal_data_path).unwrap_or_default().join("decompii")
}

/// Le dossier du moteur : un dossier par jeu, et Super Mario 3D Land à la racine.
pub fn home() -> PathBuf {
    APP.get().and_then(AndroidApp::external_data_path).unwrap_or_default()
}

pub fn ready(ctx: &Context, send: impl Fn(Event) + std::marker::Send + Sync + 'static) {
    let _ = OUT.set((ctx.clone(), Box::new(send)));
}

/// Appelle une méthode de `Ecran.java` ; elle prend et rend des textes.
pub fn call(name: &str, args: &[&str]) -> Option<String> {
    let app = APP.get()?;
    let run = || -> jni::errors::Result<String> {
        // SAFETY: la machine et l'activité durent autant que ce processus (voir Ecran.onDestroy).
        let (vm, activity) = unsafe { (JavaVM::from_raw(app.vm_as_ptr().cast())?, JObject::from_raw(app.activity_as_ptr().cast())) };
        let mut env = vm.attach_current_thread()?;
        let texts = args.iter().map(|a| env.new_string(a)).collect::<Result<Vec<_>, _>>()?;
        let values: Vec<JValue> = texts.iter().map(|t| JValue::Object(t)).collect();
        let kind = format!("({})Ljava/lang/String;", "Ljava/lang/String;".repeat(args.len()));
        let found = env.call_method(&activity, name, kind, &values).and_then(|v| v.l());
        if env.exception_check()? {
            env.exception_describe()?;
            env.exception_clear()?;
        }
        let found = JString::from(found?);
        Ok(env.get_string(&found)?.into())
    };
    run().inspect_err(|e| log(&format!("{name} : {e}"))).ok()
}

/// Decompii remplace-t-il le menu d'Android ?
pub fn is_menu() -> bool {
    call("menu", &[]).is_some_and(|a| !a.is_empty())
}

// ---- manette et doigts ----

fn signal(s: Signal) {
    lock(&INPUT).push(s);
    if let Some((ctx, _)) = OUT.get() {
        ctx.request_repaint();
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_touche(_: JNIEnv, _: JClass, code: jint, down: jboolean) -> jboolean {
    let down = down != 0;
    let arrow = |key| Some(Signal::Arrow(key, down));
    let press = |key| down.then_some(Signal::Key(key));
    let button = |name| Some(Signal::Button(name, down));
    let found = match code {
        19 => arrow(Key::ArrowUp),
        20 => arrow(Key::ArrowDown),
        21 => arrow(Key::ArrowLeft),
        22 => arrow(Key::ArrowRight),
        // Les lettres écrites sur les boutons, comme dans les jeux du moteur.
        23 | 66 | 160 => press(Key::Enter),
        4 | 111 => press(Key::Escape),
        96 => button("A"),
        97 => button("B"),
        99 => button("X"),
        100 => button("Y"),
        102 | 92 => button("LB"),
        103 | 93 => button("RB"),
        104 => button("LT"),
        105 => button("RT"),
        106 => button("L3"),
        107 => button("R3"),
        108 => button("Start"),
        109 => button("Select"),
        _ => return 0,
    };
    found.into_iter().for_each(signal);
    1
}

#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_stick(_: JNIEnv, _: JClass, x: jfloat, y: jfloat) {
    signal(Signal::Stick(x, y));
}

#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_axes(_: JNIEnv, _: JClass, lx: jfloat, ly: jfloat, rx: jfloat, ry: jfloat, lt: jfloat, rt: jfloat) {
    signal(Signal::Axes([lx, -ly, rx, -ry], [lt, rt]));
}

#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_manette(mut env: JNIEnv, _: JClass, name: JString) {
    if let Ok(name) = env.get_string(&name) {
        signal(Signal::Named(name.into()));
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_doigt(_: JNIEnv, _: JClass, action: jint, id: jint, x: jfloat, y: jfloat, up: jboolean) {
    signal(Signal::Finger(action, id as u64, pos2(x, y), up != 0));
}

/// Ce que la manette tient, d'une image à l'autre.
#[derive(Default)]
pub struct Hands {
    /// Ce que la manette fait à l'instant, pour le test des boutons.
    pub live: crate::pad::Live,
    arrow: Option<Key>,
    stick: Option<Key>,
    /// Le doigt qui tient lieu de souris.
    finger: Option<u64>,
    /// Ce qu'il fait, une étape par image : egui doit voir le doigt levé avant qu'il disparaisse.
    steps: std::collections::VecDeque<Vec<egui::Event>>,
}

impl Hands {
    /// L'étape de l'image qui vient, ou la dernière en attente.
    fn step(&mut self) -> &mut Vec<egui::Event> {
        if self.steps.is_empty() {
            self.steps.push_back(vec![]);
        }
        self.steps.back_mut().unwrap()
    }

    /// Les touches, les boutons appuyés, et la direction tenue. Les doigts vont droit à egui, comme le ferait winit.
    pub fn read(&mut self, raw: &mut RawInput, scale: f32) -> (Vec<Key>, Vec<&'static str>, Option<Key>) {
        let (mut keys, mut names) = (vec![], vec![]);
        for s in std::mem::take(&mut *lock(&INPUT)) {
            match s {
                Signal::Key(key) => keys.push(key),
                Signal::Named(name) => self.live.name = name,
                Signal::Axes(sticks, triggers) => (self.live.sticks, self.live.triggers) = (sticks, triggers),
                Signal::Button(name, down) => {
                    self.live.pressed.retain(|n| *n != name);
                    if down {
                        self.live.pressed.push(name);
                        names.push(name);
                    }
                }
                Signal::Arrow(key, true) => {
                    keys.push(key);
                    self.arrow = Some(key);
                }
                Signal::Arrow(key, false) => drop(self.arrow.take_if(|k| *k == key)),
                Signal::Stick(x, y) => {
                    self.stick = match (x.abs() > 0.55, y.abs() > 0.55) {
                        (true, _) if x.abs() >= y.abs() => Some(if x > 0.0 { Key::ArrowRight } else { Key::ArrowLeft }),
                        (_, true) => Some(if y > 0.0 { Key::ArrowDown } else { Key::ArrowUp }),
                        _ => None,
                    }
                }
                Signal::Finger(action, id, at, false) => self.finger(raw, action, id, at / scale),
                Signal::Finger(action, id, at, true) => {
                    let (density, corner) = *lock(&UPPER);
                    self.finger(raw, action, id, corner + at.to_vec2() / density);
                }
            }
        }
        raw.events.extend(self.steps.pop_front().unwrap_or_default());
        if let (false, Some((ctx, _))) = (self.steps.is_empty(), OUT.get()) {
            ctx.request_repaint();
        }
        // La croix, comme sur PC, est aussi un bouton du test.
        const PAD: [(Key, &str); 4] = [(Key::ArrowUp, "Haut"), (Key::ArrowDown, "Bas"), (Key::ArrowLeft, "Gauche"), (Key::ArrowRight, "Droite")];
        self.live.pressed.retain(|n| !PAD.iter().any(|p| p.1 == *n));
        self.live.pressed.extend(PAD.iter().filter(|p| self.arrow == Some(p.0)).map(|p| p.1));
        (keys, names, self.arrow.or(self.stick))
    }

    fn finger(&mut self, raw: &mut RawInput, action: jint, id: u64, pos: Pos2) {
        let phase = [TouchPhase::Start, TouchPhase::End, TouchPhase::Move].get(action as usize).copied().unwrap_or(TouchPhase::Cancel);
        raw.events.push(egui::Event::Touch { device_id: TouchDeviceId(0), id: TouchId(id), phase, pos, force: None });
        if phase == TouchPhase::Start && self.finger.is_none() {
            self.finger = Some(id);
        }
        if self.finger != Some(id) {
            return;
        }
        let button = |pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
        let moved = egui::Event::PointerMoved(pos);
        let pressed = |step: &Vec<egui::Event>| step.iter().any(|e| matches!(e, egui::Event::PointerButton { pressed: true, .. }));
        // Doigt levé et parti dans la même image, egui croirait à un clic à côté et lâcherait le curseur ;
        // posé et levé dans la même image, il ne verrait pas le toucher.
        match phase {
            TouchPhase::Start => self.step().extend([moved, button(true)]),
            TouchPhase::Move => self.step().push(moved),
            TouchPhase::End => {
                if self.steps.back().is_some_and(pressed) {
                    self.steps.push_back(vec![]);
                }
                self.step().extend([moved, button(false)]);
                self.steps.push_back(vec![egui::Event::PointerGone]);
            }
            TouchPhase::Cancel => self.step().push(egui::Event::PointerGone),
        }
        if matches!(phase, TouchPhase::End | TouchPhase::Cancel) {
            self.finger = None;
        }
    }
}

// ---- l'écran du haut ----

/// Taille de cet écran, en pixels.
static SIZE: Mutex<[u32; 2]> = Mutex::new([1920, 1080]);
/// Ses pixels par point, et son coin dans l'interface : il y est posé très loin à droite de l'autre.
static UPPER: Mutex<(f32, Pos2)> = Mutex::new((1.0, Pos2::ZERO));
/// L'image des fenêtres et des menus, et le signal qu'elle est finie.
static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
/// Un menu cache toute la bannière : inutile de l'animer dessous.
static COVERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn cover(on: bool) {
    COVERED.store(on, std::sync::atomic::Ordering::Relaxed);
}

struct Shown(glow::Texture, glow::Fence);
// SAFETY: un signal graphique se partage entre les contextes d'un même groupe, quel que soit leur fil.
unsafe impl std::marker::Send for Shown {}

/// De quoi dessiner l'interface dans une image ; dans le fil et le contexte graphique d'eframe.
struct Mirror {
    painter: egui_glow::Painter,
    /// Le nom qu'ont ici les images d'eframe.
    names: HashMap<egui::TextureId, (glow::Texture, egui::TextureId)>,
    /// Trois : une montrée, une qui l'était peut-être encore, une à remplir.
    images: [(glow::Texture, glow::Framebuffer); 3],
    size: [u32; 2],
    turn: usize,
}

/// La place de l'écran du haut dans l'interface, en points.
pub fn upper(ctx: &Context) -> Rect {
    let [w, h] = lock(&SIZE).map(|v| v as f32);
    // Une fiche fait 900 points de large. Au-delà de 1,3 fois la taille où les lettres sont préparées, elles seraient floues.
    let density = (ctx.pixels_per_point() * 1.3).min(w / 940.0);
    let corner = ctx.content_rect().right_top() + vec2(2000.0, 0.0);
    *lock(&UPPER) = (density, corner);
    Rect::from_min_size(corner, vec2(w, h) / density)
}

/// Retire de l'image en cours tout ce qui est posé sur l'écran du haut, et l'y envoie.
pub fn project(ui: &egui::Ui, top: Rect) {
    let ctx = ui.ctx();
    let mut layers = vec![ui.layer_id()];
    layers.extend(ctx.memory(|m| m.layer_ids().collect::<Vec<_>>()).into_iter().filter(|l| *l != ui.layer_id()));
    // Peintes sans être des zones d'egui.
    layers.extend(["messages", "boîtier", "surprise"].map(|name| LayerId::new(Order::Tooltip, Id::unique(name))));
    layers.sort_by_key(|l| l.order);
    let away = -top.min.to_vec2();
    let mut shapes = vec![];
    ctx.graphics_mut(|all| {
        for layer in layers {
            let Some(list) = all.get_mut(layer) else { continue };
            let count = list.all_entries().len();
            for i in 0..count {
                list.mutate_shape(ShapeIdx(i), |s| {
                    if s.clip_rect.left() >= top.left() - 1.0 && s.clip_rect.is_finite() {
                        let mut shape = std::mem::replace(&mut s.shape, Shape::Noop);
                        shape.translate(away);
                        shapes.push(ClippedShape { clip_rect: s.clip_rect.translate(away), shape, ..s.clone() });
                    }
                });
            }
        }
    });
    if shapes.is_empty() {
        if lock(&SHOWN).take().is_some() {
            call("lever", &[]);
        }
        return;
    }
    let (size, density) = (*lock(&SIZE), lock(&UPPER).0);
    let pieces = Mutex::new(ctx.tessellate(shapes, ctx.pixels_per_point()));
    let paint = egui_glow::CallbackFn::new(move |_, painter| {
        MIRROR.with_borrow_mut(|mirror| {
            // SAFETY: eframe appelle ceci dans son fil, son contexte actif.
            unsafe { reflect(mirror, painter, &mut lock(&pieces), size, density) };
        });
    });
    let spot = Rect::from_min_size(ui.ctx().content_rect().min, vec2(1.0, 1.0));
    ctx.layer_painter(ui.layer_id()).add(egui::PaintCallback { rect: spot, callback: Arc::new(paint) });
}

unsafe fn reflect(mirror: &mut Option<Mirror>, source: &egui_glow::Painter, pieces: &mut [ClippedPrimitive], size: [u32; 2], density: f32) {
    let gl = source.gl();
    unsafe {
        if mirror.as_ref().is_none_or(|m| m.size != size) {
            // Les anciennes images restent : elles sont peut-être encore à l'écran. Cela n'arrive que quand on intervertit les écrans.
            let image = || {
                let (texture, frame) = (gl.create_texture().ok()?, gl.create_framebuffer().ok()?);
                gl.bind_texture(glow::TEXTURE_2D, Some(texture));
                gl.tex_storage_2d(glow::TEXTURE_2D, 1, glow::RGBA8, size[0] as i32, size[1] as i32);
                gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(texture), 0);
                Some((texture, frame))
            };
            let images = [image(), image(), image()];
            gl.bind_framebuffer(glow::FRAMEBUFFER, source.intermediate_fbo());
            let ([Some(a), Some(b), Some(c)], Ok(painter)) = (images, egui_glow::Painter::new(gl.clone(), "", None, false)) else { return };
            *mirror = Some(Mirror { painter, names: HashMap::new(), images: [a, b, c], size, turn: 0 });
        }
        let Some(m) = mirror else { return };
        for piece in pieces.iter_mut() {
            let Primitive::Mesh(mesh) = &mut piece.primitive else { continue };
            let Some(texture) = source.texture(mesh.texture_id) else { continue };
            let known = m.names.get(&mesh.texture_id).filter(|(t, _)| *t == texture).map(|(_, name)| *name);
            mesh.texture_id = known.unwrap_or_else(|| {
                let name = m.painter.register_native_texture(texture);
                m.names.insert(mesh.texture_id, (texture, name));
                name
            });
        }
        m.turn = (m.turn + 1) % m.images.len();
        let (texture, frame) = m.images[m.turn];
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(frame));
        gl.disable(glow::SCISSOR_TEST);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        m.painter.paint_primitives(size, density, pieces);
        gl.bind_framebuffer(glow::FRAMEBUFFER, source.intermediate_fbo());
        let Ok(done) = gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0) else { return };
        gl.flush(); // sinon l'autre fil pourrait attendre ce signal pour toujours
        if let Some(Shown(_, old)) = lock(&SHOWN).replace(Shown(texture, done)) {
            gl.delete_sync(old);
        }
    }
    call("lever", &[]);
}

/// Le jeu montré : sa copie, et si Decompii joue son air.
static STAR: Mutex<Option<PathBuf>> = Mutex::new(None);
static NEXT: Mutex<Option<Option<Banner>>> = Mutex::new(None);

thread_local! {
    static MIRROR: RefCell<Option<Mirror>> = const { RefCell::new(None) };
    /// Vit dans le fil qui dessine en haut, avec son contexte graphique.
    static STAGE: RefCell<Option<(Stage, Instant)>> = const { RefCell::new(None) };
}

/// Montre la bannière de ce jeu en haut, avec son air si `speaker` est là. Sans effet si c'est déjà lui.
pub fn present(rom: &Path, speaker: Option<&Sender<Cue>>) {
    let mut star = lock(&STAR);
    if star.as_deref() == Some(rom) {
        return;
    }
    *star = Some(rom.into());
    drop(star);
    raise(rom.into(), speaker.cloned());
}

/// Decompii arrive à l'écran, ou le quitte : sa musique le suit. La langue du téléphone a pu changer entre-temps.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_visible(_: JNIEnv, _: JClass, on: jboolean) {
    if let Some(player) = &*lock(&crate::jukebox::FOLLOW) {
        if on != 0 { player.play() } else { player.pause() }
    }
    if let Some((_, send)) = OUT.get().filter(|_| on != 0 && crate::langue::follow()) {
        send(Event::Language);
    }
}

fn raise(rom: PathBuf, speaker: Option<Sender<Cue>>) {
    std::thread::spawn(move || {
        // Le curseur file peut-être vers un autre jeu : on ne lit que celui où il s'arrête.
        std::thread::sleep(Duration::from_millis(130));
        let wanted = || lock(&STAR).as_ref() == Some(&rom);
        if !wanted() {
            return;
        }
        let mut banner = Banner::open(&rom, crate::langue::code());
        let sound = banner.as_mut().and_then(|b| b.sound.take());
        if !wanted() {
            return;
        }
        *lock(&NEXT) = Some(banner);
        call("lever", &[]);
        if let (Some(speaker), Some(sound)) = (speaker, sound) {
            let _ = speaker.send(Cue::Tune(Arc::new(sound)));
        }
    });
}

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetProcAddress(name: *const std::ffi::c_char) -> *const std::ffi::c_void;
}

/// Un contexte graphique neuf : ce que l'ancien contenait est perdu.
#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_theatre(_: JNIEnv, _: JClass) {
    // SAFETY: Android vient de rendre ce contexte actif dans ce fil, et les noms finissent par zéro.
    let gl = unsafe { glow::Context::from_loader_function_cstr(|name| eglGetProcAddress(name.as_ptr())) };
    STAGE.set(Some((Stage::new(gl), Instant::now())));
    if let Some(rom) = lock(&STAR).clone() {
        raise(rom, None);
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_banniere(_: JNIEnv, _: JClass, width: jint, height: jint) -> jboolean {
    STAGE.with_borrow_mut(|stage| {
        let Some((stage, since)) = stage else { return 0 };
        if let Some(banner) = lock(&NEXT).take() {
            stage.show(banner);
            *since = Instant::now();
        }
        let time = since.elapsed().as_secs_f32();
        *lock(&SIZE) = [width.max(1) as u32, height.max(1) as u32];
        let shown = lock(&SHOWN);
        let covered = COVERED.load(std::sync::atomic::Ordering::Relaxed) && shown.is_some();
        stage.draw([width, height], time, if covered { 0.0 } else { (time / 0.3).min(1.0) }, shown.as_ref().map(|Shown(image, done)| (*image, *done)));
        (!covered && (time < 0.3 || stage.moves())) as jboolean
    })
}

// ---- textes et fichiers ----

/// Donne à Java les couleurs du thème, pour ses boîtes de dialogue.
pub fn dress(pal: &Pal) {
    let hex = |c: egui::Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
    call("teintes", &[&[pal.plate[1], pal.edge.blend(pal.muted.gamma_multiply(0.4)), pal.bg[0], pal.text, pal.muted, pal.accent, INK].map(hex).join(" ")]);
    call("joueur", &[crate::langue::t("J{0}")]);
}

/// Ouvre la saisie d'Android, avec son clavier ; `typed` rendra le texte.
pub fn ask(id: egui::Id, hint: &str, value: &str, limit: usize, secret: bool) {
    call("ecrire", &[&id.value().to_string(), hint, value, &limit.to_string(), if secret { "oui" } else { "" }]);
}

pub fn typed(id: egui::Id) -> Option<String> {
    lock(&TYPED).take_if(|(to, _)| *to == id.value().to_string()).map(|(_, text)| text)
}

#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_texte(mut env: JNIEnv, _: JClass, id: JString, value: JString) {
    if let (Ok(id), Ok(value)) = (env.get_string(&id).map(String::from), env.get_string(&value).map(String::from)) {
        *lock(&TYPED) = Some((id, value));
        if let Some((ctx, _)) = OUT.get() {
            ctx.request_repaint();
        }
    }
}

pub fn pick(what: Pick) {
    *lock(&PICKED) = Some(what);
    call("choisir", &[if matches!(what, Pick::Backdrop | Pick::PartArt) { "image/*" } else { "*/*" }]);
}

#[unsafe(no_mangle)]
extern "system" fn Java_fr_decompii_Ecran_fichier(mut env: JNIEnv, _: JClass, path: JString) {
    if let (Ok(path), Some(what), Some((_, send))) = (env.get_string(&path).map(String::from), lock(&PICKED).take(), OUT.get()) {
        send(Event::Picked(what, path.into()));
    }
}

/// Les autorités d'Android : le vérificateur habituel de reqwest demanderait une bibliothèque Java de plus.
pub fn authorities() -> Vec<reqwest::Certificate> {
    let dirs = ["/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts"];
    let files = dirs.iter().find_map(|d| fs::read_dir(d).ok()).into_iter().flatten().flatten();
    files.filter_map(|f| reqwest::Certificate::from_pem(&fs::read(f.path()).ok()?).ok()).collect()
}

pub fn space(path: &Path) -> Option<(u64, u64)> {
    let path = std::ffi::CString::new(path.to_str()?).ok()?;
    // SAFETY: chemin terminé par zéro, et une structure d'entiers que l'appel remplit.
    let s = unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(path.as_ptr(), &mut s) == 0).then_some(s)
    }?;
    Some((s.f_bavail as u64 * s.f_frsize as u64, s.f_blocks as u64 * s.f_frsize as u64))
}

// ---- une partie ----

/// Le nom que le moteur donne au jeu : son dossier.
fn name(game: &Game) -> String {
    let dir = game.rom.parent().unwrap_or(&game.rom);
    if dir == home() { "sm3dl".into() } else { dir.file_name().unwrap_or_default().to_string_lossy().into_owned() }
}

pub fn is_built(game: &Game) -> bool {
    let module = format!("lib{}_aot.so", name(game));
    game.rom.with_file_name(&module).is_file() || call("bibliotheques", &[]).is_some_and(|d| Path::new(&d).join(&module).is_file())
}

/// La partie en cours, gardée sur le disque : Android peut fermer Decompii pendant que le jeu tourne.
#[derive(Serialize, Deserialize, Clone)]
pub struct Party {
    pub key: String,
    pub title: String,
    /// Millisecondes depuis 1970.
    since: u64,
}

fn party_file() -> PathBuf {
    data_dir().join("en-cours.json")
}

pub fn party() -> Option<Party> {
    serde_json::from_slice(&fs::read(party_file()).ok()?).ok()
}

/// Les codes que le joueur a cochés dans le menu du moteur.
fn cheats(game: &Game) -> Vec<(String, String)> {
    let file = home().join("cheats").join(format!("{}.txt", game.code));
    let on = fs::read_to_string(file.with_extension("on")).unwrap_or_default();
    let on: Vec<&str> = on.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if on.is_empty() || !file.is_file() {
        return vec![];
    }
    vec![("CTRN_CHEATS".into(), file.display().to_string()), ("CTRN_CHEATS_ON".into(), on.join(";"))]
}

pub fn play(game: &Game) -> Result<Party, String> {
    let (base, name) = (home(), name(game));
    let text = |e: io::Error| tr!("Le moteur n'a pas pu être prévenu : {0}", e);
    let _ = fs::remove_file(base.join("jeu.txt")); // celui des essais passerait devant
    let mii = base.join("user/mii.bin");
    if name != "sm3dl" && mii.is_file() {
        // Chaque jeu a ici son propre dossier de console, donc sa copie du Mii.
        let user = base.join(&name).join("user");
        fs::create_dir_all(&user).and_then(|()| fs::copy(&mii, user.join("mii.bin"))).map_err(text)?;
    }
    let settings: String = ENGINES[0].passed().into_iter().chain(cheats(game)).map(|(var, value)| format!("{var}={value}\n")).collect();
    // Pas encore traduit : le menu du moteur le prépare, montre où il en est, puis l'ouvre.
    let (file, head) = if is_built(game) { ("menu.txt", format!("{name}\n")) } else { ("apprendre.txt", format!("{name}\n\n")) };
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let party = Party { key: game.key.clone(), title: game.title.clone(), since };
    write_atomic(&party_file(), &serde_json::to_vec(&party).map_err(|e| e.to_string())?).map_err(text)?;
    fs::write(base.join(file), head + &settings).map_err(text)?;
    call("ouvrir", &[]).ok_or(tr!("Le moteur ne s'ouvre pas"))?;
    Ok(party)
}

/// Suit la partie jusqu'à sa fin. Android gèle Decompii pendant ce temps : les durées viennent du journal, pas d'ici.
pub fn follow(party: &Party, kept: &Path, tell: impl Fn(Progress)) -> Event {
    let since = SystemTime::UNIX_EPOCH + Duration::from_millis(party.since);
    let (log, mut progress, mut at, mut gone) = (home().join("host.log"), Progress { label: tr!("Démarrage").into(), ..Progress::default() }, 0, 0);
    let mut lasted = Duration::ZERO;
    // Entre le menu du moteur et le jeu, il n'y a plus de moteur pendant un instant.
    while gone < 10 {
        std::thread::sleep(Duration::from_millis(500));
        gone = if call("vivant", &[]).is_some_and(|v| !v.is_empty()) { 0 } else { gone + 1 };
        // Plus vieux que la partie : le journal de la précédente.
        let Ok(meta) = fs::metadata(&log) else { continue };
        let Some(written) = meta.modified().ok().filter(|m| *m >= since) else { continue };
        if meta.len() < at {
            at = 0; // le jeu a pris la suite du menu, avec un journal neuf
        }
        let mut text = vec![];
        if File::open(&log).and_then(|mut f| f.seek(SeekFrom::Start(at)).and_then(|_| f.read_to_end(&mut text))).is_err() {
            continue;
        }
        let whole = text.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        at += whole as u64;
        let before = progress.clone();
        String::from_utf8_lossy(&text[..whole]).lines().for_each(|l| progress.line(l));
        if progress.playing {
            // La préparation, s'il y en a eu une, ne compte pas : elle finit à la dernière ligne de son propre journal.
            let prepared = fs::metadata(home().join("preparation.log")).and_then(|m| m.modified()).unwrap_or(since);
            lasted = written.duration_since(prepared.max(since)).unwrap_or_default();
        }
        if progress != before {
            tell(progress.clone());
        }
    }
    let _ = fs::create_dir_all(kept.parent().unwrap_or(kept)).and_then(|()| fs::copy(&log, kept));
    let _ = fs::remove_file(party_file());
    let why = call("fin", &[&party.since.to_string()]).unwrap_or_default();
    let error = match why.as_str() {
        "" => None,
        "journal" => Some(progress.last),
        "plantage" => Some(tr!("plantage").into()),
        "fige" => Some(tr!("il ne répondait plus").into()),
        "memoire" => Some(tr!("Android a manqué de mémoire").into()),
        why => Some(why.into()),
    };
    Event::Exited { played: lasted, error }
}

/// L'entrée de `libarchiver.so` : le même travail que le second Decompii de Windows, dans un processus à part.
///
/// # Safety
/// `what` et `rom` sont des chaînes C vivantes.
#[unsafe(no_mangle)]
unsafe extern "C" fn decompii_travail(what: *const std::ffi::c_char, rom: *const std::ffi::c_char) {
    // SAFETY: promis par l'appelant, qui donne ses propres arguments.
    let args = [what, rom].map(|s| unsafe { std::ffi::CStr::from_ptr(s) }.to_string_lossy().into_owned());
    let [what, rom] = args;
    let _ = crate::archive::work(&[String::new(), what, rom]);
}
