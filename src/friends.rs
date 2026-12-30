//! Amis sans serveur : chaque joueur est une clé Ed25519, les machines se parlent en direct (QUIC).
//!
//! Se trouver : DHT Mainline (celle de BitTorrent) sur Internet, mDNS sur le réseau local.
//! S'authentifier : la poignée de main TLS prouve que l'autre détient la clé de son code ami.
//! Un inconnu ne peut déposer qu'une demande ; tout autre message reste sans réponse.
use crate::{library::{read_saved, write_atomic}, profile::{self, Trophy}, visite::Door};
pub use iroh::EndpointId;
use iroh::{
    Endpoint, RelayMode, SecretKey,
    address_lookup::AddrFilter,
    endpoint::{Connection, Incoming, presets},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tokio::{sync::{Notify, oneshot}, task::JoinSet, time::timeout};

const ALPN: &[u8] = b"decompii/amis/1";
const MAX_MSG: usize = 4096;
/// Une réponse à notre question peut être plus longue : la liste des succès. Un ami peut aussi envoyer un dessin et sa photo.
const MAX_REPLY: usize = 128 * 1024;
/// Un accueil visité, avec ses images ; `visite::ROOM` en laisse un peu pour le reste.
const MAX_HOME: usize = 32 << 20;
/// Le temps de le recevoir, même par une petite connexion.
const VISIT: Duration = Duration::from_secs(90);
/// Longueur d'un message, en caractères : tient toujours dans `MAX_MSG`.
pub const MAX_TEXT: usize = 500;
/// shortcut: on garde les derniers messages de chaque ami ; passer à un fichier par ami pour tout garder.
const MAX_NOTES: usize = 200;
const MAX_INCOMING: usize = 50;
const MAX_SERVED: usize = 64;
const POLL: Duration = Duration::from_secs(15);
/// Au-delà d'un cycle complet raté (connexion + réponse + attente), l'ami est considéré parti.
const STALE: Duration = Duration::from_secs(50);

/// Ce que voient les amis : le jeu en cours, et les derniers joués.
#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Status {
    /// L'apparence de son Mii, sans nom ni numéro de console.
    pub mii: Option<String>,
    pub playing: Option<String>,
    pub games: Vec<Played>,
    /// Le cadre et le titre gagnés dans le pass (voir `pass.rs`) ; absents chez une version plus ancienne.
    #[serde(default)]
    pub frame: u8,
    #[serde(default)]
    pub title: u8,
    #[serde(default)]
    pub hat: u8,
    /// Son badge (voir `gacha.rs`), 0 sans.
    #[serde(default)]
    pub badge: u8,
    /// Les couleurs et le fond de sa carte, gagnés aussi dans le pass.
    #[serde(default)]
    pub color: u8,
    #[serde(default)]
    pub effect: u8,
    /// Change avec ses succès : l'ami les redemande alors, au lieu de les recevoir à chaque cycle. 0 : aucun.
    #[serde(default)]
    pub book: u32,
    /// Sa porte (voir `visite.rs`) : 1 fermée, 2 ouverte ; 0 chez une version qui ne connaît pas les visites.
    #[serde(default)]
    pub door: u8,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Played {
    pub title: String,
    pub secs: u64,
    /// Succès RetroAchievements débloqués, sur combien ; 0 sur 0 sans compte ou sans succès.
    pub done: u32,
    pub total: u32,
}

impl Status {
    /// Vaut dans les deux sens : borne ce qui part, et ce qui vient d'une autre machine.
    fn tidy(mut self) -> Status {
        self.playing = self.playing.map(|g| clean(&g, 60));
        self.mii = self.mii.filter(|m| crate::mii::is_look(m));
        self.games.truncate(4);
        self.games.iter_mut().for_each(|g| g.title = clean(&g.title, 60));
        self
    }
}

#[derive(Serialize, Deserialize, Debug)]
enum Msg {
    Request { name: String },
    Presence { name: String, status: Status },
    Invite { game: String },
    /// Le numéro, propre à l'expéditeur, écarte un message remis deux fois.
    /// Une version sans dessins n'en lit que le texte.
    Chat { number: i64, text: String, #[serde(default, skip_serializing_if = "Option::is_none")] drawing: Option<Arc<str>>, #[serde(default, skip_serializing_if = "Option::is_none")] photo: Option<String> },
    Received,
    /// Un thème offert : couleurs, fond, vagues, sons ; ni image ni musiques, qui restent chez l'expéditeur.
    Theme { theme: crate::style::Theme },
    /// Vide, une question ; pleine, sa réponse. Posée seulement à qui annonce un `Status::book`.
    Trophies { list: Vec<Trophy> },
    /// Il voudrait voir l'accueil. La réponse est l'accueil lui-même, tel quel ; vide, la porte est fermée.
    Visit,
}

/// Ce qu'un contact attend du joueur.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Why {
    Message,
    Drawing,
    Invite,
    Request,
    /// Il vient de gagner un succès : de quoi le féliciter.
    Trophy,
    /// Il a frappé à la porte, et elle est fermée.
    Knock,
}

pub type Caller = (EndpointId, Why);

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum State {
    Incoming,
    Outgoing,
    Friend,
    /// Sa demande revient à chaque cycle : s'en souvenir est le seul moyen de ne plus la montrer.
    Refused,
}

impl State {
    /// Un contact que le joueur a lui-même choisi.
    fn chosen(self) -> bool {
        matches!(self, State::Outgoing | State::Friend)
    }
}

/// Laisse passer `burst` fois d'affilée, puis une fois par `every`.
#[derive(Clone, Default)]
struct Gate(Option<Instant>);

impl Gate {
    fn pass(&mut self, burst: u32, every: Duration) -> bool {
        let now = Instant::now();
        // L'heure à laquelle la réserve sera de nouveau pleine.
        let full = self.0.filter(|t| *t > now).unwrap_or(now) + every;
        let ok = full <= now + every * burst;
        if ok {
            self.0 = Some(full);
        }
        ok
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Friend {
    pub name: String,
    pub state: State,
    /// Son dernier Mii connu, montré même hors ligne.
    #[serde(default)]
    pub mii: Option<String>,
    /// Ses derniers succès, montrés même hors ligne, et le `Status::book` d'où ils viennent.
    #[serde(default)]
    pub trophies: Arc<Vec<Trophy>>,
    #[serde(default)]
    book: u32,
    /// Quand il a demandé : la plus vieille demande laisse sa place quand il y en a trop.
    #[serde(default)]
    asked: i64,
    #[serde(skip)]
    seen: Option<Instant>,
    #[serde(skip)]
    status: Status,
    /// Ses messages, et ses changements de nom ou de visage : chacun s'écrit sur le disque.
    #[serde(skip)]
    words: Gate,
    #[serde(skip)]
    looks: Gate,
    #[serde(skip)]
    knocks: Gate,
}

impl Friend {
    fn new(name: String, state: State) -> Self {
        let asked = chrono::Utc::now().timestamp_millis();
        Friend { name, state, mii: None, trophies: Default::default(), book: 0, asked, seen: None, status: Status::default(), words: Gate::default(), looks: Gate::default(), knocks: Gate::default() }
    }
    pub fn online(&self) -> bool {
        self.state == State::Friend && self.seen.is_some_and(|t| t.elapsed() < STALE)
    }
    pub fn status(&self) -> Option<&Status> {
        self.online().then_some(&self.status)
    }
}

#[derive(Clone, PartialEq)]
pub enum Net {
    Off,
    Starting,
    On,
    Failed(String),
}

type Friends = BTreeMap<EndpointId, Friend>;

#[derive(Serialize, Deserialize, Clone)]
pub struct Note {
    pub number: i64,
    /// Heure de ce PC, à l'envoi ou à la réception.
    pub at: i64,
    pub mine: bool,
    /// Faux tant que l'ami n'a pas accusé réception.
    pub sent: bool,
    pub text: String,
    /// Un succès de l'ami, montré avec son image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trophy: Option<Trophy>,
    /// Une feuille dessinée (voir `dessin.rs`), montrée à la place du texte.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawing: Option<Arc<str>>,
    /// La capture sous le dessin : son fichier, dans `photos` (voir `photo.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
struct Chat {
    unread: u32,
    notes: Vec<Note>,
}

impl Chat {
    fn push(&mut self, note: Note) {
        self.notes.push(note);
        // Un message qui attend encore de partir ne s'efface jamais.
        // Les succès s'effacent avant les mots.
        if self.notes.len() > MAX_NOTES
            && let Some(old) = self.notes.iter().position(|n| n.trophy.is_some()).or_else(|| self.notes.iter().position(|n| n.sent))
        {
            self.notes.remove(old);
        }
    }
}

type Chats = BTreeMap<EndpointId, Chat>;

struct Shared {
    path: PathBuf,
    me: Mutex<(String, Status)>,
    trophies: Mutex<Vec<Trophy>>,
    friends: Mutex<Friends>,
    chats: Mutex<Chats>,
    /// Conversation affichée : ses messages sont lus en arrivant.
    reading: Mutex<Option<EndpointId>>,
    net: Mutex<Net>,
    conns: Mutex<HashMap<EndpointId, Connection>>,
    /// Les demandes d'inconnus, toutes ensemble : changer de clé ne coûte rien.
    strangers: Mutex<Gate>,
    /// Une annonce, et le contact à qui répondre s'il y en a un.
    notify: Box<dyn Fn(String, Option<Caller>) + Send + Sync>,
    wake: Notify,
    /// Les thèmes reçus, que l'interface range parmi « Les miens ».
    themes: Mutex<Vec<crate::style::Theme>>,
    /// L'accueil que les amis peuvent visiter ; `None` : porte fermée.
    door: Mutex<Option<Arc<Door>>>,
}

pub struct Social {
    key: SecretKey,
    shared: Arc<Shared>,
    /// Le lâcher met hors ligne.
    stop: Option<oneshot::Sender<()>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Les noms et titres viennent d'autres machines : ni caractères de contrôle, ni inversion de texte.
pub fn clean(text: &str, max: usize) -> String {
    let out = plain(text, max);
    if out.is_empty() { tr!("Anonyme").into() } else { out }
}

pub fn plain(text: &str, max: usize) -> String {
    let hidden = |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}');
    let out: String = text.chars().filter(|c| !hidden(*c)).take(max).collect();
    out.trim().into()
}

/// Un fichier abîmé n'empêche pas de démarrer, mais il est gardé à côté.
fn load<T: Default + serde::de::DeserializeOwned>(path: &Path, notify: &dyn Fn(String, Option<Caller>)) -> Result<T, String> {
    let Some(bytes) = read_saved(path)? else { return Ok(T::default()) };
    Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        let aside = path.with_extension("abime");
        let _ = fs::rename(path, &aside);
        notify(tr!("{0} était abîmé : il est gardé dans {1}", path.file_name().unwrap_or_default().display(), aside.display()), None);
        T::default()
    }))
}

fn load_key(path: &Path) -> Result<SecretKey, String> {
    match fs::read(path) {
        Ok(bytes) => {
            // Jamais remplacée en silence : perdre la clé, c'est perdre tous ses amis.
            let bytes: [u8; 32] = bytes.try_into().map_err(|_| tr!("Clé d'identité abîmée : {0}", path.display()))?;
            Ok(SecretKey::from_bytes(&bytes))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let key = SecretKey::generate();
            write_atomic(path, &key.to_bytes()).map_err(|e| e.to_string())?;
            #[cfg(unix)]
            fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).map_err(|e| e.to_string())?;
            Ok(key)
        }
        Err(e) => Err(tr!("Clé d'identité illisible : {0}", e)),
    }
}

impl Social {
    pub fn new(dir: &Path, name: &str, notify: impl Fn(String, Option<Caller>) + Send + Sync + 'static) -> Result<Social, String> {
        let path = dir.join("amis.json");
        let friends: Friends = load(&path, &notify)?;
        let chats: Chats = load(&dir.join("messages.json"), &notify)?;
        let shared = Shared {
            path,
            me: Mutex::new((clean(name, 24), Status::default())),
            trophies: Mutex::default(),
            friends: Mutex::new(friends),
            chats: Mutex::new(chats),
            reading: Mutex::default(),
            net: Mutex::new(Net::Off),
            conns: Mutex::default(),
            strangers: Mutex::default(),
            notify: Box::new(notify),
            wake: Notify::new(),
            themes: Mutex::default(),
            door: Mutex::default(),
        };
        Ok(Social { key: load_key(&dir.join("identite.key"))?, shared: Arc::new(shared), stop: None })
    }

    pub fn code(&self) -> String {
        self.key.public().to_z32()
    }
    pub fn id(&self) -> EndpointId {
        self.key.public()
    }
    pub fn friends(&self) -> Vec<(EndpointId, Friend)> {
        lock(&self.shared.friends).iter().filter(|(_, f)| f.state != State::Refused).map(|(k, v)| (*k, v.clone())).collect()
    }
    pub fn take_themes(&self) -> Vec<crate::style::Theme> {
        std::mem::take(&mut lock(&self.shared.themes))
    }
    /// Comme une invitation : le résultat revient par une notification.
    pub fn send_theme(&self, id: EndpointId, theme: crate::style::Theme, rt: &tokio::runtime::Handle) {
        let sh = self.shared.clone();
        rt.spawn(async move {
            let name = lock(&sh.friends).get(&id).map_or(String::new(), |f| f.name.clone());
            let conn = lock(&sh.conns).get(&id).cloned();
            let sent = match conn {
                Some(c) => ask(&c, &Msg::Theme { theme: theme.shared() }).await.is_some(),
                None => false,
            };
            (sh.notify)(if sent { tr!("Thème envoyé à {0}", name) } else { tr!("{0} n'est pas joignable", name) }, None);
        });
    }
    pub fn hang(&self, door: Option<Door>) {
        *lock(&self.shared.door) = door.map(Arc::new);
    }
    /// L'accueil d'un ami ; vide si sa porte est fermée, `None` s'il n'est pas joignable.
    pub fn visit(&self, id: EndpointId) -> impl Future<Output = Option<Vec<u8>>> + Send + 'static {
        let conn = lock(&self.shared.conns).get(&id).cloned();
        async move {
            let conn = conn?;
            let exchange = async {
                let (mut tx, mut rx) = conn.open_bi().await.ok()?;
                tx.write_all(&serde_json::to_vec(&Msg::Visit).ok()?).await.ok()?;
                tx.finish().ok()?;
                // S'il vient de partir, on n'attend pas devant sa porte le temps d'un envoi entier.
                let mut home = vec![0];
                if timeout(Duration::from_secs(15), rx.read(&mut home)).await.ok()?.ok()?.is_none() {
                    return Some(vec![]);
                }
                home.append(&mut rx.read_to_end(MAX_HOME).await.ok()?);
                Some(home)
            };
            timeout(VISIT, exchange).await.ok()?
        }
    }
    pub fn net(&self) -> Net {
        lock(&self.shared.net).clone()
    }

    /// Passe en ligne. À appeler dans le contexte du runtime tokio.
    pub fn connect(&mut self, relays: bool) {
        self.disconnect();
        let (key, sh, (tx, mut stop)) = (self.key.clone(), self.shared.clone(), oneshot::channel());
        self.stop = Some(tx);
        *lock(&sh.net) = Net::Starting;
        tokio::spawn(async move {
            match bind(key, relays).await {
                Ok(ep) => run(sh, ep, stop).await,
                Err(e) => drop(sh.settle(&mut stop, Net::Failed(e))),
            }
        });
    }

    pub fn disconnect(&mut self) {
        let mut net = lock(&self.shared.net);
        self.stop = None;
        *net = Net::Off;
        drop(net);
        lock(&self.shared.conns).clear();
        lock(&self.shared.friends).values_mut().for_each(|f| f.seen = None);
    }

    /// Ce que voient les amis.
    pub fn me(&self) -> Status {
        lock(&self.shared.me).1.clone()
    }

    pub fn set_me(&self, name: &str, mut status: Status, trophies: &[Trophy]) {
        use std::hash::{Hash, Hasher};
        let trophies = profile::tidy(trophies.to_vec());
        let mut stamp = std::hash::DefaultHasher::new();
        trophies.hash(&mut stamp);
        status.book = if trophies.is_empty() { 0 } else { (stamp.finish() as u32).max(1) };
        *lock(&self.shared.trophies) = trophies;
        *lock(&self.shared.me) = (clean(name, 24), status.tidy());
        self.shared.wake.notify_one();
    }

    pub fn add(&self, code: &str) -> Result<(), String> {
        let code: String = code.split_whitespace().collect();
        let id = EndpointId::from_z32(&code).map_err(|_| tr!("Ce code ami n'est pas valide"))?;
        if id == self.id() {
            return Err(tr!("C'est ton propre code").into());
        }
        let mut friends = lock(&self.shared.friends);
        match friends.get_mut(&id) {
            Some(f) if f.state == State::Incoming => f.state = State::Friend,
            Some(f) if f.state == State::Refused => f.state = State::Outgoing,
            Some(_) => return Err(tr!("Déjà dans ta liste").into()),
            None => drop(friends.insert(id, Friend::new(tr!("Demande envoyée").into(), State::Outgoing))),
        }
        self.shared.save(&friends);
        self.shared.wake.notify_one();
        Ok(())
    }

    pub fn accept(&self, id: EndpointId) {
        let mut friends = lock(&self.shared.friends);
        if let Some(f) = friends.get_mut(&id) {
            f.state = State::Friend;
        }
        self.shared.save(&friends);
        self.shared.wake.notify_one();
    }

    /// Ses prochaines demandes resteront muettes, sauf si le joueur ajoute lui-même son code.
    pub fn refuse(&self, id: EndpointId) {
        let mut friends = lock(&self.shared.friends);
        if let Some(f) = friends.get_mut(&id) {
            f.state = State::Refused;
        }
        self.shared.save(&friends);
    }

    pub fn remove(&self, id: EndpointId) {
        let mut friends = lock(&self.shared.friends);
        friends.remove(&id);
        self.shared.save(&friends);
        let mut chats = lock(&self.shared.chats);
        if chats.remove(&id).is_some() {
            self.shared.save_chats(&chats);
            self.shared.sweep(&chats);
        }
        if let Some(c) = lock(&self.shared.conns).remove(&id) {
            c.close(0u32.into(), b"");
        }
    }

    pub fn notes(&self, id: &EndpointId) -> Vec<Note> {
        lock(&self.shared.chats).get(id).map_or(vec![], |c| c.notes.clone())
    }

    pub fn unread(&self) -> HashMap<EndpointId, u32> {
        lock(&self.shared.chats).iter().filter(|(_, c)| c.unread > 0).map(|(id, c)| (*id, c.unread)).collect()
    }

    /// Dit quelle conversation est sous les yeux du joueur.
    pub fn read(&self, id: Option<EndpointId>) {
        *lock(&self.shared.reading) = id;
        let mut chats = lock(&self.shared.chats);
        if let Some(chat) = id.and_then(|id| chats.get_mut(&id)).filter(|c| c.unread > 0) {
            chat.unread = 0;
            self.shared.save_chats(&chats);
        }
    }

    /// Garde le message puis l'envoie ; si l'ami n'est pas joignable, il partira à son retour.
    pub fn say(&self, id: EndpointId, text: &str, rt: &tokio::runtime::Handle) {
        self.post(id, text, None, None, rt);
    }

    /// La photo d'un message, telle que reçue ou envoyée.
    pub fn photo(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.shared.photos().join(name)).ok()
    }

    /// Un message, et la feuille dessinée qui le remplace, posée ou non sur une photo.
    pub fn post(&self, id: EndpointId, text: &str, drawing: Option<String>, photo: Option<&[u8]>, rt: &tokio::runtime::Handle) {
        let text = plain(text, MAX_TEXT);
        if text.is_empty() {
            return;
        }
        let mut chats = lock(&self.shared.chats);
        let chat = chats.entry(id).or_default();
        let now = chrono::Utc::now();
        // Toujours croissant, même si l'horloge recule.
        let number = chat.notes.iter().filter(|n| n.mine).map(|n| n.number + 1).max().unwrap_or(0).max(now.timestamp_micros());
        let photo = photo.and_then(|p| self.shared.keep_photo(p));
        chat.push(Note { number, at: now.timestamp(), mine: true, sent: false, text, trophy: None, drawing: drawing.map(Into::into), photo });
        self.shared.save_chats(&chats);
        self.shared.sweep(&chats);
        drop(chats);
        let sh = self.shared.clone();
        rt.spawn(async move { sh.deliver(id).await });
    }

    /// Le résultat (remis ou non) revient par une notification.
    pub fn invite(&self, id: EndpointId, game: String, rt: &tokio::runtime::Handle) {
        let sh = self.shared.clone();
        rt.spawn(async move {
            let name = lock(&sh.friends).get(&id).map_or(String::new(), |f| f.name.clone());
            let conn = lock(&sh.conns).get(&id).cloned();
            let sent = match conn {
                Some(c) => ask(&c, &Msg::Invite { game }).await.is_some(),
                None => false,
            };
            (sh.notify)(if sent { tr!("Invitation remise à {0}", name) } else { tr!("{0} n'est pas joignable", name) }, None);
        });
    }
}

async fn bind(key: SecretKey, relays: bool) -> Result<Endpoint, String> {
    // Avec relais, la DHT ne publie que l'adresse du relais ; sans, il faut y publier son IP.
    let filter = if relays { AddrFilter::relay_only() } else { AddrFilter::unfiltered() };
    Endpoint::builder(presets::Minimal)
        .secret_key(key)
        .alpns(vec![ALPN.to_vec()])
        .relay_mode(if relays { RelayMode::Default } else { RelayMode::Disabled })
        .address_lookup(iroh_mainline_address_lookup::DhtAddressLookup::builder().addr_filter(filter))
        .address_lookup(iroh_mdns_address_lookup::MdnsAddressLookup::builder())
        .bind()
        .await
        .map_err(|e| tr!("Réseau indisponible : {0}", e))
}

async fn run(sh: Arc<Shared>, ep: Endpoint, mut stop: oneshot::Receiver<()>) {
    if sh.settle(&mut stop, Net::On) {
        tokio::select! {
            _ = stop => {}
            _ = accept_loop(&sh, &ep) => {}
            _ = poll_loop(&sh, &ep) => {}
        }
    }
    ep.close().await;
}

async fn accept_loop(sh: &Arc<Shared>, ep: &Endpoint) {
    let mut served = JoinSet::new();
    while let Some(incoming) = ep.accept().await {
        while served.try_join_next().is_some() {}
        // shortcut: plafond global, pas par adresse ; à affiner si des inconnus saturent les places.
        if served.len() < MAX_SERVED {
            served.spawn(serve(sh.clone(), incoming));
        } else {
            incoming.ignore();
        }
    }
}

async fn serve(sh: Arc<Shared>, incoming: Incoming) -> Option<()> {
    const WAIT: Duration = Duration::from_secs(10);
    let conn = timeout(WAIT, incoming).await.ok()?.ok()?;
    let id = conn.remote_id();
    let mut idle = WAIT;
    loop {
        let (mut tx, mut rx) = timeout(idle, conn.accept_bi()).await.ok()?.ok()?;
        let buf = timeout(WAIT, rx.read_to_end(if sh.trusts(id) { MAX_REPLY } else { MAX_MSG })).await.ok()?.ok()?;
        let msg = serde_json::from_slice(&buf).ok()?;
        if matches!(msg, Msg::Visit) {
            // À part : un accueil met parfois du temps à partir, et les nouvelles n'attendent pas.
            let sh = sh.clone();
            tokio::spawn(async move {
                let home = sh.host(id).await?;
                timeout(VISIT, tx.write_all(&home)).await.ok()?.ok()?;
                tx.finish().ok()
            });
            continue;
        }
        let reply = sh.handle(id, msg)?;
        timeout(WAIT, tx.write_all(&serde_json::to_vec(&reply).ok()?)).await.ok()?.ok()?;
        tx.finish().ok()?;
        // Seul un ami peut garder la connexion ouverte entre deux cycles.
        idle = if matches!(reply, Msg::Presence { .. } | Msg::Trophies { .. }) { STALE } else { WAIT };
    }
}

async fn poll_loop(sh: &Arc<Shared>, ep: &Endpoint) {
    loop {
        let targets: Vec<_> = lock(&sh.friends).iter().filter(|(_, f)| f.state.chosen()).map(|(id, f)| (*id, f.state)).collect();
        let mut calls = JoinSet::new();
        for (id, state) in targets {
            let (sh, ep) = (sh.clone(), ep.clone());
            calls.spawn(async move { sh.poll(&ep, id, state).await });
        }
        calls.join_all().await;
        let _ = timeout(POLL, sh.wake.notified()).await;
    }
}

async fn ask(conn: &Connection, msg: &Msg) -> Option<Msg> {
    let exchange = async {
        let (mut tx, mut rx) = conn.open_bi().await.ok()?;
        tx.write_all(&serde_json::to_vec(msg).ok()?).await.ok()?;
        tx.finish().ok()?;
        serde_json::from_slice(&rx.read_to_end(MAX_REPLY).await.ok()?).ok()
    };
    timeout(Duration::from_secs(8), exchange).await.ok()?
}

impl Shared {
    /// Annonce l'état du réseau, sauf si le joueur est repassé hors ligne entre-temps.
    fn settle(&self, stop: &mut oneshot::Receiver<()>, state: Net) -> bool {
        let mut net = lock(&self.net);
        let live = stop.try_recv() == Err(oneshot::error::TryRecvError::Empty);
        if live {
            *net = state;
        }
        live
    }

    fn trusts(&self, id: EndpointId) -> bool {
        lock(&self.friends).get(&id).is_some_and(|f| f.state == State::Friend)
    }

    /// Un ami, et pas plus souvent qu'un humain n'écrit. Au-delà, sa machine réessaie au cycle suivant : rien ne se perd.
    fn heard(&self, id: EndpointId) -> Option<String> {
        let mut friends = lock(&self.friends);
        let f = friends.get_mut(&id).filter(|f| f.state == State::Friend)?;
        f.words.pass(30, Duration::from_secs(2)).then(|| f.name.clone())
    }

    /// Quelqu'un frappe : l'accueil à lui envoyer, vide si la porte est fermée. `None` : ce n'est pas un ami.
    async fn host(&self, id: EndpointId) -> Option<Vec<u8>> {
        let (name, calm) = {
            let mut friends = lock(&self.friends);
            let f = friends.get_mut(&id).filter(|f| f.state == State::Friend)?;
            (f.name.clone(), f.knocks.pass(4, Duration::from_secs(30)))
        };
        if !calm {
            return Some(vec![]);
        }
        let Some(door) = lock(&self.door).clone() else {
            (self.notify)(tr!("{0} aimerait visiter ton accueil", name), Some((id, Why::Knock)));
            return Some(vec![]);
        };
        let home = tokio::task::spawn_blocking(move || door.pack()).await.ok()?;
        (self.notify)(tr!("{0} visite ton accueil", name), None);
        Some(home)
    }

    /// Range un message reçu ; faux s'il était déjà là. Les invitations ont un numéro négatif, à nous.
    fn receive(&self, id: EndpointId, number: i64, text: String, drawing: Option<Arc<str>>, photo: Option<&[u8]>) -> bool {
        let mut chats = lock(&self.chats);
        let chat = chats.entry(id).or_default();
        if chat.notes.iter().any(|n| !n.mine && n.number == number) {
            return false;
        }
        let read = *lock(&self.reading) == Some(id);
        let photo = photo.and_then(|p| self.keep_photo(p));
        chat.push(Note { number, at: chrono::Utc::now().timestamp(), mine: false, sent: true, text, trophy: None, drawing, photo });
        chat.unread += u32::from(!read);
        self.save_chats(&chats);
        self.sweep(&chats);
        !read
    }

    fn save(&self, friends: &Friends) {
        let saved = serde_json::to_vec_pretty(friends).map_err(Into::into).and_then(|b| write_atomic(&self.path, &b));
        if let Err(e) = saved {
            (self.notify)(tr!("Liste d'amis non enregistrée : {0}", e), None);
        }
    }

    fn photos(&self) -> PathBuf {
        self.path.with_file_name("photos")
    }

    /// Range une photo ; son nom, à noter dans le message.
    fn keep_photo(&self, bytes: &[u8]) -> Option<String> {
        let name = crate::photo::name(bytes);
        let file = self.photos().join(&name);
        match std::fs::create_dir_all(self.photos()).and_then(|()| write_atomic(&file, bytes)) {
            Ok(()) => Some(name),
            Err(e) => {
                (self.notify)(tr!("Messages non enregistrés : {0}", e), None);
                None
            }
        }
    }

    /// Les photos dont le message est parti s'en vont aussi. À appeler sous le verrou des messages.
    fn sweep(&self, chats: &Chats) {
        let used: std::collections::HashSet<&str> = chats.values().flat_map(|c| &c.notes).filter_map(|n| n.photo.as_deref()).collect();
        for file in std::fs::read_dir(self.photos()).into_iter().flatten().flatten() {
            if !file.file_name().to_str().is_some_and(|n| used.contains(n)) {
                let _ = std::fs::remove_file(file.path());
            }
        }
    }

    fn save_chats(&self, chats: &Chats) {
        let saved = serde_json::to_vec(chats).map_err(Into::into).and_then(|b| write_atomic(&self.path.with_file_name("messages.json"), &b));
        if let Err(e) = saved {
            (self.notify)(tr!("Messages non enregistrés : {0}", e), None);
        }
    }

    /// Remet dans l'ordre les messages en attente, jusqu'au premier échec.
    async fn deliver(&self, id: EndpointId) {
        loop {
            let next = lock(&self.chats).get(&id).and_then(|c| c.notes.iter().find(|n| n.mine && !n.sent).cloned());
            let conn = lock(&self.conns).get(&id).cloned();
            let (Some(note), Some(conn)) = (next, conn) else { return };
            // Une version plus ancienne n'annonce pas de porte, et refuserait un message aussi long.
            let draws = lock(&self.friends).get(&id).is_some_and(|f| f.status.door > 0);
            let photo = note.photo.filter(|_| draws).and_then(|n| std::fs::read(self.photos().join(n)).ok()).map(|b| crate::photo::pack(&b));
            if !matches!(ask(&conn, &Msg::Chat { number: note.number, text: note.text, drawing: note.drawing.filter(|_| draws), photo }).await, Some(Msg::Received)) {
                return;
            }
            let mut chats = lock(&self.chats);
            if let Some(n) = chats.get_mut(&id).and_then(|c| c.notes.iter_mut().find(|n| n.mine && n.number == note.number)) {
                n.sent = true;
            }
            self.save_chats(&chats);
        }
    }

    fn presence(&self) -> Msg {
        let (name, status) = lock(&self.me).clone();
        Msg::Presence { name, status }
    }

    async fn poll(&self, ep: &Endpoint, id: EndpointId, state: State) -> Option<()> {
        let cached = lock(&self.conns).get(&id).filter(|c| c.close_reason().is_none()).cloned();
        let conn = match cached {
            Some(c) => c,
            None => timeout(Duration::from_secs(15), ep.connect(id, ALPN)).await.ok()?.ok()?,
        };
        let msg = match state {
            State::Outgoing => Msg::Request { name: lock(&self.me).0.clone() },
            _ => self.presence(),
        };
        match ask(&conn, &msg).await {
            Some(Msg::Presence { name, status }) => {
                // Retiré pendant l'échange : ne pas garder de connexion vers lui.
                if self.befriend(id, &name, Some(status)) {
                    lock(&self.conns).insert(id, conn.clone());
                    self.fetch_trophies(id, &conn).await;
                    self.deliver(id).await;
                }
            }
            _ => drop(lock(&self.conns).remove(&id)),
        }
        Some(())
    }

    /// Ses succès, seulement quand ils ont changé.
    async fn fetch_trophies(&self, id: EndpointId, conn: &Connection) {
        let Some(book) = lock(&self.friends).get(&id).filter(|f| f.status.book != f.book).map(|f| f.status.book) else { return };
        let list = match book {
            0 => vec![], // il ne les partage plus
            _ => match ask(conn, &Msg::Trophies { list: vec![] }).await {
                Some(Msg::Trophies { list }) => profile::tidy(list),
                _ => return,
            },
        };
        let mut friends = lock(&self.friends);
        let Some(f) = friends.get_mut(&id) else { return };
        let fresh = profile::fresh(&f.trophies, &list);
        let news = match fresh[..] {
            [] => None,
            [t] => Some(tr!("{0} a débloqué {1} ({2})", f.name, t.title, t.game)),
            ref all => Some(tr!("{0} a débloqué {1} succès", f.name, all.len())),
        };
        // Une liste qui change sans arrêt n'inonde pas l'écran d'annonces.
        let news = news.filter(|_| f.looks.pass(5, Duration::from_secs(600)));
        if news.is_some() {
            // Dans la conversation aussi, du plus ancien au plus récent, sans compter comme un message à lire.
            let mut chats = lock(&self.chats);
            let chat = chats.entry(id).or_default();
            let now = chrono::Utc::now();
            for (k, t) in fresh.into_iter().take(5).rev().enumerate() {
                chat.push(Note { number: -now.timestamp_micros() - k as i64, at: t.at, mine: false, sent: true, text: t.title.clone(), trophy: Some(t.clone()), drawing: None, photo: None });
            }
            self.save_chats(&chats);
        }
        (f.trophies, f.book) = (Arc::new(list), book);
        self.save(&friends);
        drop(friends);
        if let Some(news) = news {
            (self.notify)(news, Some((id, Why::Trophy)));
        }
    }

    /// Met à jour un contact que *nous* avons choisi ; refuse tous les autres.
    fn befriend(&self, id: EndpointId, name: &str, status: Option<Status>) -> bool {
        let mut friends = lock(&self.friends);
        let Some(f) = friends.get_mut(&id).filter(|f| f.state.chosen()) else { return false };
        let (mut name, was_online) = (clean(name, 24), f.online());
        let status = status.map(Status::tidy);
        let mut mii = status.as_ref().map_or(f.mii.clone(), |s| s.mii.clone());
        let accepted = f.state == State::Outgoing;
        // Trop de changements : on garde l'ancien visage, le nouveau sera proposé à chaque cycle.
        if !accepted && (f.name != name || f.mii != mii) && !f.looks.pass(5, Duration::from_secs(600)) {
            (name, mii) = (f.name.clone(), f.mii.clone());
        }
        let changed = f.name != name || accepted || f.mii != mii;
        (f.name, f.state, f.seen, f.mii) = (name.clone(), State::Friend, Some(Instant::now()), mii);
        if let Some(status) = status {
            f.status = status;
        }
        if changed {
            self.save(&friends);
        }
        drop(friends);
        if accepted {
            (self.notify)(tr!("{0} et toi êtes maintenant amis", name), None);
        } else if !was_online {
            (self.notify)(tr!("{0} est en ligne", name), None);
        }
        true
    }

    /// Réponse à un message reçu ; `None` ferme la connexion sans rien dire.
    fn handle(&self, id: EndpointId, msg: Msg) -> Option<Msg> {
        match msg {
            Msg::Request { name } => {
                if self.befriend(id, &name, None) {
                    return Some(self.presence());
                }
                let mut friends = lock(&self.friends);
                if !friends.contains_key(&id) {
                    // shortcut: une demande par seconde, tous inconnus confondus ; une preuve de travail si quelqu'un sature.
                    if !lock(&self.strangers).pass(5, Duration::from_secs(1)) {
                        return None;
                    }
                    let waiting = || friends.iter().filter(|(_, f)| f.state == State::Incoming);
                    if waiting().count() >= MAX_INCOMING
                        && let Some(oldest) = waiting().min_by_key(|(_, f)| f.asked).map(|(id, _)| *id)
                    {
                        friends.remove(&oldest);
                    }
                    let name = clean(&name, 24);
                    friends.insert(id, Friend::new(name.clone(), State::Incoming));
                    self.save(&friends);
                    drop(friends);
                    (self.notify)(tr!("{0} veut être ton ami", name), Some((id, Why::Request)));
                }
                Some(Msg::Received)
            }
            Msg::Presence { name, status } => self.befriend(id, &name, Some(status)).then(|| self.presence()),
            Msg::Invite { game } => {
                let (name, game) = (self.heard(id)?, clean(&game, 60));
                // Dans la conversation aussi : la fenêtre est peut-être fermée.
                self.receive(id, -chrono::Utc::now().timestamp_micros(), tr!("Viens jouer à {0} !", game), None, None);
                (self.notify)(tr!("{0} t'invite à jouer à {1}", name, game), Some((id, Why::Invite)));
                Some(Msg::Received)
            }
            Msg::Chat { number, text, drawing, photo } => {
                let (name, text) = (self.heard(id)?, plain(&text, MAX_TEXT));
                if let Some(drawing) = drawing.and_then(|d| crate::dessin::checked(&d)) {
                    let photo = photo.and_then(|p| crate::photo::unpack(&p));
                    if self.receive(id, number, text, Some(drawing.into()), photo.as_deref()) {
                        let what = if photo.is_some() { tr!("{0} t'a envoyé une capture", name) } else { tr!("{0} t'a envoyé un dessin", name) };
                        (self.notify)(what, Some((id, Why::Drawing)));
                    }
                } else if !text.is_empty() && self.receive(id, number, text.clone(), None, None) {
                    (self.notify)(format!("{name} : {text}"), Some((id, Why::Message)));
                }
                Some(Msg::Received)
            }
            Msg::Theme { theme } => {
                let name = self.heard(id)?;
                let mut themes = lock(&self.themes);
                // Quelques-uns au plus attendent : un ami bavard ne remplit pas la mémoire.
                if themes.len() < 4 {
                    let mut theme = theme.shared();
                    theme.name = clean(&theme.name, 24);
                    themes.push(theme);
                    drop(themes);
                    (self.notify)(tr!("{0} t'offre un thème", name), None);
                }
                Some(Msg::Received)
            }
            Msg::Trophies { .. } => self.heard(id).map(|_| Msg::Trophies { list: lock(&self.trophies).clone() }),
            Msg::Received | Msg::Visit => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::address_lookup::memory::MemoryLookup;

    struct Peer {
        social: Social,
        ep: Endpoint,
        inbox: Arc<Mutex<Vec<String>>>,
        dir: PathBuf,
        _stop: oneshot::Sender<()>,
    }

    async fn peer(name: &str, book: &MemoryLookup) -> Peer {
        let dir = std::env::temp_dir().join(format!("decompii-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let inbox = Arc::new(Mutex::new(vec![]));
        let sink = inbox.clone();
        let social = Social::new(&dir, name, move |t, _| lock(&sink).push(t)).unwrap();
        // Boucle locale seulement : ni relais, ni DHT, ni mDNS pendant les tests.
        let ep = Endpoint::builder(presets::Minimal)
            .secret_key(social.key.clone())
            .alpns(vec![ALPN.to_vec()])
            .relay_mode(RelayMode::Disabled)
            .address_lookup(book.clone())
            .bind_addr("127.0.0.1:0")
            .unwrap()
            .bind()
            .await
            .unwrap();
        let addr = ep.bound_sockets().into_iter().find(|a| a.is_ipv4()).unwrap();
        book.add_endpoint_info(iroh::EndpointAddr::new(ep.id()).with_ip_addr(addr));
        let (_stop, stop) = oneshot::channel();
        tokio::spawn(run(social.shared.clone(), ep.clone(), stop));
        Peer { social, ep, inbox, dir, _stop }
    }

    impl Peer {
        fn see(&self, other: &Peer) -> Option<Friend> {
            lock(&self.social.shared.friends).get(&other.social.id()).cloned()
        }
        fn got(&self, text: &str) -> bool {
            lock(&self.inbox).iter().any(|t| t.contains(text))
        }
    }

    async fn until(what: &str, peers: &[&Peer], ok: impl Fn() -> bool) {
        for _ in 0..100 {
            if ok() {
                return;
            }
            peers.iter().for_each(|p| p.social.shared.wake.notify_one());
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("jamais arrivé : {what}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn friendship_from_request_to_removal() {
        let book = MemoryLookup::new();
        let (lea, tom, eve) = (peer("Lea", &book).await, peer("Tom", &book).await, peer("Eve", &book).await);

        lea.social.add(&tom.social.code()).unwrap();
        until("demande reçue", &[&lea], || tom.see(&lea).is_some()).await;
        assert_eq!(tom.see(&lea).unwrap().state, State::Incoming);
        assert!(!lea.see(&tom).unwrap().online(), "rien ne fuit avant l'accord");

        tom.social.accept(lea.social.id());
        until("amis et en ligne", &[&lea, &tom], || lea.see(&tom).unwrap().online() && tom.see(&lea).unwrap().online()).await;
        assert_eq!(lea.see(&tom).unwrap().name, "Tom");

        let played = Played { title: "Luigi's Mansion".into(), secs: 7800, done: 12, total: 52 };
        let look = crate::mii::Mii::generic().look();
        // Le pire cas : trente succès aux textes les plus longs, bien au-delà d'un message ordinaire.
        let trophies = vec![Trophy { title: "あ".repeat(60), about: "い".repeat(140), game: "う".repeat(60), badge: "108302".into(), points: 5, at: 1 }; 40];
        tom.social.set_me("Tom", Status { mii: Some(look.clone()), playing: Some("Star Fox 64".into()), games: vec![played; 9], frame: 3, title: 200, hat: 2, badge: 3, color: 9, effect: 2, book: 0, door: 1 }, &trophies);
        until("succès reçus", &[&lea], || lea.see(&tom).unwrap().trophies.len() == profile::MOST).await;
        assert_eq!(lea.see(&tom).unwrap().trophies[0], trophies[0]);
        let seen = || lea.see(&tom).unwrap().status().cloned().unwrap_or_default();
        until("jeu en cours visible", &[&tom], || seen().playing.as_deref() == Some("Star Fox 64")).await;
        assert_eq!(lea.see(&tom).unwrap().mii, Some(look));
        assert_eq!(Status { mii: Some("../x".into()), ..Status::default() }.tidy().mii, None, "jamais une adresse choisie par un autre");
        assert_eq!((seen().games.len(), seen().games[0].secs, seen().games[0].done), (4, 7800, 12));
        lea.social.invite(tom.social.id(), "Mario Kart 64".into(), &tokio::runtime::Handle::current());
        until("invitation", &[], || tom.got("Lea t'invite à jouer à Mario Kart 64") && lea.got("remise à Tom")).await;

        // L'invitation reste dans la conversation, comptée non lue.
        assert_eq!((tom.social.notes(&lea.social.id())[0].text.as_str(), tom.social.unread()[&lea.social.id()]), ("Viens jouer à Mario Kart 64 !", 1));
        tom.social.read(Some(lea.social.id()));
        tom.social.read(None);
        lock(&tom.social.shared.chats).clear();

        // Messages : remis, accusés, comptés non lus, et jamais en double.
        let rt = tokio::runtime::Handle::current();
        let texts = |p: &Peer, from: &Peer| p.social.notes(&from.social.id()).into_iter().map(|n| n.text).collect::<Vec<_>>();
        lea.social.say(tom.social.id(), " Salut\u{202e} Tom\n", &rt);
        lea.social.say(tom.social.id(), "   ", &rt);
        until("message remis", &[], || texts(&tom, &lea) == ["Salut Tom"] && lea.social.notes(&tom.social.id())[0].sent).await;
        assert!(tom.got("Lea : Salut Tom") && tom.social.unread()[&lea.social.id()] == 1);
        let again = Msg::Chat { number: lea.social.notes(&tom.social.id())[0].number, text: "Salut Tom".into(), drawing: None, photo: None };
        let conn = lea.ep.connect(tom.social.id(), ALPN).await.unwrap();
        assert!(matches!(ask(&conn, &again).await, Some(Msg::Received)));
        assert_eq!(texts(&tom, &lea).len(), 1);
        // Sans connexion, les messages attendent puis partent dans l'ordre ; lus, ils ne préviennent pas.
        tom.social.read(Some(lea.social.id()));
        assert!(tom.social.unread().is_empty());
        lock(&lea.social.shared.conns).clear();
        ["un", "deux"].iter().for_each(|t| lea.social.say(tom.social.id(), t, &rt));
        until("messages en attente remis", &[&lea], || texts(&tom, &lea) == ["Salut Tom", "un", "deux"]).await;
        assert!(tom.social.unread().is_empty() && !tom.got("Lea : un"));

        // Un dessin : entier chez qui sait le lire, son texte seul sinon ; plus long qu'un message, et vérifié.
        let sheet = "ab".repeat(7200);
        let photo = crate::photo::small(&crate::photo::tests::noisy(1920, 1080)).unwrap();
        // La conversation fermée, sinon rien n'est annoncé.
        tom.social.read(None);
        lea.social.post(tom.social.id(), "dessin", Some(sheet.clone()), Some(&photo), &rt);
        until("dessin remis", &[], || tom.social.notes(&lea.social.id()).last().unwrap().drawing.as_deref() == Some(&sheet)).await;
        let kept = tom.social.notes(&lea.social.id()).last().unwrap().photo.clone().unwrap();
        assert!(tom.social.photo(&kept).as_deref() == Some(&photo[..]));
        until("capture annoncée", &[], || tom.got("Lea t'a envoyé une capture")).await;
        tom.social.read(Some(lea.social.id()));
        tom.social.post(lea.social.id(), "mets à jour", Some(sheet), None, &rt);
        until("texte seul", &[], || lea.social.notes(&tom.social.id()).last().is_some_and(|n| n.text == "mets à jour" && n.drawing.is_none())).await;
        assert!(matches!(ask(&conn, &Msg::Chat { number: 9, text: String::new(), drawing: Some("a99999".into()), photo: None }).await, Some(Msg::Received)));
        for (a, b) in [(&tom, &lea), (&lea, &tom)] {
            let mut chats = lock(&a.social.shared.chats);
            chats.get_mut(&b.social.id()).unwrap().notes.retain(|n| n.drawing.is_none() && n.text != "mets à jour");
            a.social.shared.save_chats(&chats);
            a.social.shared.sweep(&chats);
        }
        assert!(tom.social.photo(&kept).is_none(), "partie avec son message");
        assert_eq!(texts(&tom, &lea), ["Salut Tom", "un", "deux"]);
        lea.social.read(Some(tom.social.id()));
        lea.social.read(None);

        // Porte fermée, la visite s'annonce ; ouverte, l'accueil arrive avec ses jeux, mais ni leur chemin ni les cachés.
        assert_eq!((lea.social.visit(tom.social.id()).await, seen().door), (Some(vec![]), 1));
        assert!(tom.got("Lea aimerait visiter"));
        tom.social.hang(Some(crate::visite::sample(&tom.dir)));
        let home = lea.dir.join("visite");
        let there = crate::visite::unpack(lea.social.visit(tom.social.id()).await.unwrap(), &home).unwrap();
        assert_eq!(there.games.iter().map(|g| (g.title.as_str(), g.rom.as_os_str().is_empty())).collect::<Vec<_>>(), [("Zelda", true)]);
        assert!(home.join("fonds/img-1").is_file() && tom.got("Lea visite ton accueil"));
        assert!(eve.social.visit(tom.social.id()).await.is_none());

        // Une inconnue qui connaît le code ne reçoit ni présence, ni droit d'inviter ou d'écrire.
        for msg in [eve.social.shared.presence(), Msg::Invite { game: "x".into() }, Msg::Chat { number: 1, text: "x".into(), drawing: None, photo: None }, Msg::Theme { theme: Default::default() }, Msg::Trophies { list: vec![] }, Msg::Visit] {
            let conn = eve.ep.connect(tom.social.id(), ALPN).await.unwrap();
            assert!(ask(&conn, &msg).await.is_none());
        }
        assert!(tom.see(&eve).is_none() && !tom.got("Eve"));

        assert_eq!(load::<Chats>(&tom.dir.join("messages.json"), &|_, _| ()).unwrap()[&lea.social.id()].notes.len(), 3, "gardés sur le disque");
        // Un succès de plus : elle l'apprend, et lui seul.
        assert!(!lea.got("a débloqué"), "la première liste ne s'annonce pas");
        let newer = Trophy { title: "Premier tour".into(), game: "Mario Kart 64".into(), at: 2, ..Trophy::default() };
        tom.social.set_me("Tom", Status::default(), &[newer, trophies[0].clone()]);
        until("succès annoncé", &[&lea], || lea.got("Tom a débloqué Premier tour (Mario Kart 64)")).await;
        let kept = lea.social.notes(&tom.social.id());
        assert!(kept.last().unwrap().trophy.as_ref().is_some_and(|t| t.title == "Premier tour") && lea.social.unread().is_empty(), "gardé dans la conversation");
        // Il coupe le partage : ses succès disparaissent chez elle aussi.
        tom.social.set_me("Tom", Status::default(), &[]);
        until("succès retirés", &[&lea], || lea.see(&tom).unwrap().trophies.is_empty()).await;
        tom.social.remove(lea.social.id());
        assert!(texts(&tom, &lea).is_empty() && load::<Chats>(&tom.dir.join("messages.json"), &|_, _| ()).unwrap().is_empty());
        tokio::time::sleep(Duration::from_millis(300)).await;
        lea.social.shared.wake.notify_one();
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(tom.see(&lea).is_none(), "un ami retiré ne revient pas tout seul");

        // Refusée, Eve redemande à chaque cycle sans que rien ne s'affiche ; ajouter son code lève le refus.
        eve.social.add(&tom.social.code()).unwrap();
        until("demande d'Eve", &[&eve], || tom.see(&eve).is_some()).await;
        tom.social.refuse(eve.social.id());
        lock(&tom.inbox).clear();
        for _ in 0..3 {
            eve.social.shared.wake.notify_one();
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        assert!(tom.social.friends().is_empty() && lock(&tom.inbox).is_empty() && !eve.see(&tom).unwrap().online());
        assert_eq!(load::<Friends>(&tom.dir.join("amis.json"), &|_, _| ()).unwrap()[&eve.social.id()].state, State::Refused, "gardé au redémarrage");
        tom.social.add(&eve.social.code()).unwrap();
        until("refus levé", &[&tom, &eve], || tom.see(&eve).unwrap().online() && eve.see(&tom).unwrap().online()).await;

        // L'identité et la liste survivent au redémarrage.
        let again = Social::new(&lea.dir, "Lea", |_, _| ()).unwrap();
        assert_eq!((again.code(), again.friends().len()), (lea.social.code(), 1));
        for p in [lea, tom, eve] {
            p.ep.close().await;
            let _ = fs::remove_dir_all(p.dir);
        }
    }

    #[test]
    fn floods_are_contained() {
        let dir = std::env::temp_dir().join(format!("decompii-flot-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("amis.json"), "{oups").unwrap();
        let said = Arc::new(Mutex::new(vec![]));
        let sink = said.clone();
        let social = Social::new(&dir, "Tom", move |t, _| lock(&sink).push(t)).unwrap();
        assert!(dir.join("amis.abime").is_file() && lock(&said)[0].contains("amis.json"), "une liste abîmée n'empêche pas de démarrer");
        let sh = &social.shared;
        let key = || SecretKey::generate().public();
        let request = || Msg::Request { name: "x".into() };

        // Des inconnus : cinq d'affilée, puis la machine ne répond plus. Pleine, la liste oublie la plus vieille demande.
        let let_in = (0..20).filter(|_| sh.handle(key(), request()).is_some()).count();
        assert!((5..10).contains(&let_in), "{let_in} : 5, et une de plus par seconde si la machine est lente");
        let first = key();
        lock(&sh.friends).clear();
        for (i, id) in [first].into_iter().chain((1..MAX_INCOMING).map(|_| key())).enumerate() {
            lock(&sh.friends).insert(id, Friend { asked: i as i64, ..Friend::new("x".into(), State::Incoming) });
        }
        *lock(&sh.strangers) = Gate::default();
        let real = key();
        assert!(sh.handle(real, request()).is_some());
        assert!(lock(&sh.friends).len() == MAX_INCOMING && lock(&sh.friends).contains_key(&real) && !lock(&sh.friends).contains_key(&first));

        // Un ami bavard : il finit par attendre, et n'efface pas ce qui n'est pas encore parti.
        social.accept(real);
        lock(&sh.chats).entry(real).or_default().push(Note { number: 1, at: 0, mine: true, sent: false, text: "à toi".into(), trophy: None, drawing: None, photo: None });
        let heard = (0..100).filter(|n| sh.handle(real, Msg::Chat { number: *n, text: "spam".into(), drawing: None, photo: None }).is_some()).count();
        assert!((30..40).contains(&heard), "{heard} : 30, et un de plus toutes les deux secondes si la machine est lente");
        assert!((1000..1300).all(|n| sh.receive(real, n, "spam".into(), None, None)));
        let notes = social.notes(&real);
        assert!(notes.len() == MAX_NOTES && notes[0].text == "à toi");
        // Son nom change à chaque message : cinq écritures, pas cent.
        let names: std::collections::HashSet<String> = (0..100).map(|n| {
            sh.handle(real, Msg::Presence { name: format!("n{n}"), status: Status::default() });
            lock(&sh.friends)[&real].name.clone()
        }).collect();
        assert!((5..15).contains(&names.len()), "{} : 5, et un peu plus si la machine est lente", names.len());

        // Repassé hors ligne pendant la connexion : l'état ne ment pas.
        let (tx, mut stop) = oneshot::channel();
        assert!(sh.settle(&mut stop, Net::Starting));
        drop(tx);
        assert!(!sh.settle(&mut stop, Net::On) && social.net() == Net::Starting);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn hostile_names_are_cleaned() {
        assert_eq!(clean("\u{202e}Léa\n\u{200b}", 24), "Léa");
        assert_eq!(clean(" \n ", 24), "Anonyme");
        assert_eq!(clean(&"x".repeat(99), 24).len(), 24);
    }

    #[test]
    fn damaged_key_is_never_replaced() {
        let path = std::env::temp_dir().join(format!("decompii-key-{}", std::process::id()));
        fs::write(&path, b"court").unwrap();
        assert!(load_key(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"court");
        fs::remove_file(path).unwrap();
    }
}
