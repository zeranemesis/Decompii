//! Les mods d'un jeu. Recherche et installation passent par l'outil `mods.py` de chaque moteur : c'est lui qui sait
//! ce que le moteur accepte, et il refuse les exécutables. Ici : ce qui est installé, l'affichage et les aperçus.
use crate::{cartridge, covers, friends, langue, library::Game, storage};
use serde_json::Value;
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Mod {
    /// Numéro GameBanana ; vide pour un dossier déposé à la main.
    pub id: String,
    pub name: String,
    pub detail: String,
    /// `None` : sur GameBanana, pas installé.
    pub on: Option<bool>,
    /// Sa place sur le disque, une fois pesé.
    pub bytes: u64,
    /// Son dossier, ou son fichier pour un jeu sur cartouche.
    pub dir: PathBuf,
}

impl Mod {
    /// Vient de GameBanana, donc se retélécharge ; sinon le joueur l'a ajouté lui-même.
    pub fn listed(&self) -> bool {
        self.id.parse::<u64>().is_ok()
    }

    /// Ce que « Nettoyer » enlève : écarté, et facile à reprendre.
    pub fn idle(&self) -> bool {
        self.on == Some(false) && self.listed()
    }
}

/// Les mods installés d'un jeu, et le disque qui les porte.
pub struct Shelf {
    pub mods: Vec<Mod>,
    /// Place libre et place totale.
    pub disk: Option<(u64, u64)>,
}

/// Ce que GameBanana dit d'un mod.
#[derive(Clone, Debug, Default)]
pub struct About {
    pub text: String,
    /// Chaque image, en petit puis en grand.
    pub images: Vec<[String; 2]>,
    /// Le plus petit et le plus gros des fichiers proposés : le moteur choisit celui qui va au jeu.
    pub sizes: Option<(u64, u64)>,
}

/// Les mods installés, les plus lourds d'abord. Lent pour de gros packs : à appeler en arrière-plan.
pub fn installed(game: &Game) -> Shelf {
    let mut mods = list(game);
    for m in &mut mods {
        m.bytes = storage::weigh(&m.dir);
        m.detail += &format!("  ·  {}", storage::size(m.bytes));
    }
    mods.sort_by_key(|m| std::cmp::Reverse(m.bytes));
    // Le dossier du jeu n'existe pas avant son premier mod.
    let disk = game.mods_dir().and_then(|d| d.ancestors().find(|d| d.is_dir()).and_then(storage::space));
    Shelf { mods, disk }
}

pub fn list(game: &Game) -> Vec<Mod> {
    if game.engine.is_program() {
        return cartridge::list(game);
    }
    let Some(root) = game.mods_dir() else { return vec![] };
    let dirs = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let mut mods: Vec<Mod> = dirs.filter_map(read_installed).collect();
    mods.sort_by(|a, b| a.dir.cmp(&b.dir));
    mods
}

fn read_installed(dir: PathBuf) -> Option<Mod> {
    let info: Option<Value> = fs::read(dir.join("mod.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let folder = dir.file_name()?.to_string_lossy().into_owned();
    let text = |key: &str| info.as_ref().and_then(|i| i[key].as_str()).unwrap_or_default().to_string();
    // dolnative : <id>/mod.json avec « enabled » ; ctrnative : « <id> <nom>/ », et un fichier « desactive » l'écarte.
    if let Some(on) = info.as_ref().and_then(|i| i["enabled"].as_bool()) {
        let detail = [text("author"), text("note")].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("  ·  ");
        return Some(Mod { id: folder, name: text("name"), detail, on: Some(on), bytes: 0, dir });
    }
    if !["romfs", "code.ips", "exefs"].iter().any(|n| dir.join(n).exists()) {
        return None; // un téléchargement coupé, ou autre chose qu'un mod
    }
    let (id, name) = folder.split_once(' ').filter(|(id, _)| id.parse::<u64>().is_ok()).unwrap_or(("", &folder));
    let effect = if dir.join("code.ips").is_file() { tr!("change le code du jeu, retraduit au lancement") } else { tr!("remplace des fichiers du jeu") };
    let author = text("auteur");
    let detail = if author.is_empty() { effect.into() } else { format!("{author}  ·  {effect}") };
    Some(Mod { id: id.into(), name: name.into(), detail, on: Some(!dir.join("desactive").exists()), bytes: 0, dir })
}

/// Active ou écarte un mod. Le format de dolnative appartient à son outil : on le lui demande.
pub fn set_on(m: &Mod, on: bool, game: &Game, script: Option<Command>) -> Result<(), String> {
    if game.engine.is_program() {
        return cartridge::set_on(m, on, game);
    }
    if game.engine.id == "dolnative" {
        return run(script, &[if on { "enable" } else { "disable" }, &game.rom.to_string_lossy(), &m.id]).map(drop);
    }
    let flag = m.dir.join("desactive");
    let done = if on { fs::remove_file(flag) } else { fs::write(flag, "") };
    done.map_err(|e| e.to_string())
}

pub fn remove(m: &Mod, game: &Game) -> io::Result<()> {
    if game.engine.is_program() { cartridge::remove(m) } else { fs::remove_dir_all(&m.dir) }
}

/// Enlève les mods désactivés de GameBanana. Relit le disque : l'un d'eux a pu être réactivé entre-temps.
pub fn tidy(game: &Game) -> io::Result<()> {
    list(game).iter().filter(|m| m.idle()).try_for_each(|m| remove(m, game))
}

fn run(script: Option<Command>, args: &[&str]) -> Result<Vec<String>, String> {
    let mut cmd = script.ok_or(tr!("Cette version du moteur ne gère pas encore les mods"))?;
    let out = cmd.args(args).output().map_err(|_| tr!("Python 3 est introuvable"))?;
    let lines: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().map(str::to_string).collect();
    if out.status.success() {
        return Ok(lines);
    }
    // Les outils disent pourquoi sur leur dernière ligne : « [mods] refusé : … » ou « erreur⇥… ».
    let stderr = String::from_utf8_lossy(&out.stderr);
    let last = lines.iter().map(String::as_str).chain(stderr.lines()).rfind(|l| !l.trim().is_empty()).unwrap_or(tr!("mods.py s'est arrêté"));
    Err(last.trim_start_matches("[mods] ").trim_start_matches("erreur\t").to_string())
}

/// GameBanana met parfois cinq secondes à répondre : ce qu'il a dit sert toute la journée.
const FRESH: Duration = Duration::from_secs(24 * 3600);

fn fresh(file: &Path) -> Option<Vec<u8>> {
    let age = fs::metadata(file).ok()?.modified().ok()?.elapsed().ok()?;
    if age < FRESH { fs::read(file).ok() } else { None }
}

/// Une page de GameBanana, les plus téléchargés d'abord, et s'il en reste après elle. `cache` : les réponses gardées ;
/// une vieille vaut mieux que rien quand le site ne répond pas.
pub fn online(http: &reqwest::Client, script: Option<Command>, game: &Game, page: u32, cache: &Path) -> Result<(Vec<Mod>, bool), String> {
    let file = place(cache, game, page);
    if let Some(found) = fresh(&file).and_then(|b| unkeep(&b)) {
        return Ok(found);
    }
    match ask(http, script, game, page) {
        Ok(found) => {
            covers::save(cache, &file, &keep(&found));
            Ok(found)
        }
        Err(e) => fs::read(&file).ok().and_then(|b| unkeep(&b)).ok_or(e),
    }
}

fn place(cache: &Path, game: &Game, page: u32) -> PathBuf {
    covers::kept(cache, &format!("mods {} {} {page}", langue::code(), game.key))
}

/// Un mod retiré doit revenir dans la liste, dont certains outils ôtent ceux qui sont installés.
pub fn forget(cache: &Path, game: &Game) {
    let _ = (1..).take_while(|&page| fs::remove_file(place(cache, game, page)).is_ok()).count();
}

fn keep((mods, more): &(Vec<Mod>, bool)) -> Vec<u8> {
    let mods: Vec<_> = mods.iter().map(|m| [&m.id, &m.name, &m.detail]).collect();
    serde_json::to_vec(&(mods, more)).unwrap_or_default()
}

fn unkeep(bytes: &[u8]) -> Option<(Vec<Mod>, bool)> {
    let (mods, more): (Vec<[String; 3]>, bool) = serde_json::from_slice(bytes).ok()?;
    Some((mods.into_iter().map(|[id, name, detail]| Mod { id, name, detail, on: None, bytes: 0, dir: PathBuf::new() }).collect(), more))
}

fn ask(http: &reqwest::Client, script: Option<Command>, game: &Game, page: u32) -> Result<(Vec<Mod>, bool), String> {
    if game.engine.is_program() {
        return tokio::runtime::Handle::current().block_on(cartridge::online(http, game, page));
    }
    let number = page.to_string();
    let lines = if game.engine.id == "ctrnative" {
        run(script, &["liste", &game.code, &game.english, &number])?
    } else {
        run(script, &["list", &game.rom.to_string_lossy(), &number])?
    };
    Ok(parse(&lines, page))
}

fn parse(lines: &[String], page: u32) -> (Vec<Mod>, bool) {
    let mut more = false;
    let mut mods = vec![];
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        let (name, detail) = match f[..] {
            // ctrnative : mod, id, nom, catégorie, j'aime, auteur ; dolnative : mod, id, état, nom, auteur, catégorie, note.
            ["mod", _, name, category, likes, author] => (name, tr!("{0}  ·  {1}  ·  {2} j'aime", author, category, likes)),
            ["mod", _, "-", name, author, category, note] => (name, format!("{author}  ·  {category}  ·  {note}")),
            ["pages", _, total] => {
                more = total.parse().is_ok_and(|t: u32| t > page);
                continue;
            }
            _ => {
                // « [mods] 128 mods pour ce jeu sur GameBanana », 30 par page.
                let count = line.strip_prefix("[mods] ").and_then(|l| l.split(' ').next()).and_then(|n| n.parse::<u32>().ok());
                more |= count.is_some_and(|c| c > page * 30);
                continue;
            }
        };
        mods.push(Mod { id: f[1].into(), name: name.into(), detail, on: None, bytes: 0, dir: PathBuf::new() });
    }
    (mods, more)
}

pub fn install(http: &reqwest::Client, script: Option<Command>, game: &Game, id: &str) -> Result<(), String> {
    if game.engine.is_program() {
        return tokio::runtime::Handle::current().block_on(cartridge::install(http, game, id));
    }
    if game.engine.id == "ctrnative" {
        run(script, &["installe", &game.code, id])?;
    } else {
        run(script, &["install", &game.rom.to_string_lossy(), id])?;
    }
    Ok(())
}

/// La description du mod, ses images et le poids de ses fichiers.
pub async fn about(http: &reqwest::Client, id: &str, cache: &Path, queue: &tokio::sync::Semaphore) -> Option<About> {
    let url = format!("https://gamebanana.com/apiv11/Mod/{}?_csvProperties=_sDescription,_sText,_aPreviewMedia,_bIsNsfw,_aFiles", id.parse::<u64>().ok()?);
    let file = covers::kept(cache, &url);
    let info: Value = match fresh(&file).and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(info) => info,
        None => {
            // Seul le réseau attend son tour.
            let _turn = queue.acquire().await.ok()?;
            let body = crate::engines::body(http.get(url).send().await.ok()?.error_for_status().ok()?, crate::engines::ANSWER).await?;
            let info = serde_json::from_slice(&body).ok()?;
            covers::save(cache, &file, &body);
            info
        }
    };
    // Le sous-titre puis le texte de la page : l'un ou l'autre est souvent vide ou trop court.
    let text: Vec<String> = [&info["_sDescription"], &info["_sText"]].into_iter().filter_map(Value::as_str).map(plain).filter(|t| !t.is_empty()).collect();
    Some(About { text: text.join("\n"), images: pictures(&info), sizes: sizes(&info) })
}

/// Un fichier que les moteurs acceptent : vérifié, sans exécutable, pas archivé.
pub fn fine(f: &Value) -> bool {
    f["_sAnalysisResult"].as_str().is_none_or(|r| r == "ok") && f["_bContainsExe"].as_bool() != Some(true) && f["_bIsArchived"].as_bool() != Some(true)
}

fn sizes(info: &Value) -> Option<(u64, u64)> {
    let sizes = || info["_aFiles"].as_array().into_iter().flatten().filter(|f| fine(f)).filter_map(|f| f["_nFilesize"].as_u64());
    Some((sizes().min()?, sizes().max()?))
}

/// Le texte d'une page HTML sans ses balises, une ligne par paragraphe.
fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut tag: Option<String> = None;
    for c in html.chars() {
        match (&mut tag, c) {
            (None, '<') => tag = Some(String::new()),
            (None, '\n' | '\r') => text.push(' '),
            (None, c) => text.push(c),
            (Some(name), '>') => {
                // Un mot en gras reste dans sa phrase ; tout le reste en commence une autre.
                let name = name.trim_matches('/').split([' ', '\n', '/']).next().unwrap_or_default().to_lowercase();
                if !["a", "b", "i", "u", "s", "em", "strong", "span", "font", "small", "code"].contains(&name.as_str()) {
                    text.push('\n');
                }
                tag = None;
            }
            (Some(name), c) => name.push(c),
        }
    }
    for (code, c) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#039;", "'"), ("&amp;", "&")] {
        text = text.replace(code, c);
    }
    let lines = text.lines().map(|l| friends::plain(&l.split_whitespace().collect::<Vec<_>>().join(" "), 2500)).filter(|l| !l.is_empty());
    lines.collect::<Vec<_>>().join("\n").chars().take(2500).collect()
}

/// Seulement chez GameBanana, et jamais pour un mod marqué adulte.
fn pictures(info: &Value) -> Vec<[String; 2]> {
    if info["_bIsNsfw"].as_bool() != Some(false) {
        return vec![];
    }
    let url = |image: &Value, size: &str| {
        let file = image[size].as_str().or(image["_sFile"].as_str())?;
        let url = format!("{}/{file}", image["_sBaseUrl"].as_str()?);
        url.starts_with("https://images.gamebanana.com/").then_some(url)
    };
    let images = info["_aPreviewMedia"]["_aImages"].as_array().into_iter().flatten();
    images.filter_map(|i| Some([url(i, "_sFile220")?, url(i, "_sFile800")?])).take(6).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_both_tools() {
        let lines = |s: &str| s.lines().map(str::to_string).collect::<Vec<_>>();
        let (mods, more) = parse(&lines("mod\t12\tKarts\tSkins\t7\tAlex\n[mods] 31 mods pour ce jeu sur GameBanana"), 1);
        assert_eq!((mods[0].id.as_str(), mods[0].name.as_str(), more), ("12", "Karts", true));
        assert!(!parse(&lines("[mods] 31 mods pour ce jeu"), 2).1);
        let (mods, more) = parse(&lines("mod\t5\ton\tDéjà là\tA\t\tnote\nmod\t9\t-\tPlage\tB\tMaps\t3 j'aime\npages\t1\t2"), 1);
        assert_eq!((mods.len(), mods[0].name.as_str(), more), (1, "Plage", true), "les installés viennent du disque");
    }

    #[test]
    fn kept_lists_come_back() {
        let list = (parse(&["mod\t12\tKarts\tSkins\t7\tAlex".to_string()], 1).0, true);
        assert_eq!(unkeep(&keep(&list)), Some(list));
        assert_eq!(unkeep(b"{coup"), None);
        let file = std::env::temp_dir().join(format!("decompii-liste-{}", std::process::id()));
        fs::write(&file, "x").unwrap();
        assert!(fresh(&file).is_some());
        fs::File::options().write(true).open(&file).unwrap().set_modified(std::time::SystemTime::now() - FRESH * 2).unwrap();
        assert!(fresh(&file).is_none(), "une vieille réponse est redemandée");
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn installed_mods_of_both_engines() {
        let root = std::env::temp_dir().join(format!("decompii-mods-{}", std::process::id()));
        let (ctr, dol, cut) = (root.join("77 Mon mod"), root.join("88"), root.join("99 coupé"));
        fs::create_dir_all(ctr.join("romfs")).unwrap();
        fs::create_dir_all(&dol).unwrap();
        fs::create_dir_all(&cut).unwrap();
        fs::write(dol.join("mod.json"), r#"{"name":"Plage","author":"B","enabled":false,"note":"3 fichiers"}"#).unwrap();
        let m = read_installed(ctr.clone()).unwrap();
        assert_eq!((m.id.as_str(), m.name.as_str(), m.on), ("77", "Mon mod", Some(true)));
        fs::write(ctr.join("desactive"), "").unwrap();
        assert_eq!(read_installed(ctr).unwrap().on, Some(false));
        let m = read_installed(dol).unwrap();
        assert_eq!((m.id.as_str(), m.name.as_str(), m.on), ("88", "Plage", Some(false)));
        assert!(read_installed(cut).is_none());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn descriptions_lose_their_tags() {
        assert_eq!(plain("<p>Karts &amp; <b>pistes</b>,<br>d&#39;après Wii</p>"), "Karts & pistes,\nd'après Wii");
        assert_eq!(plain("<img src=x>"), "");
    }

    #[test]
    fn previews_stay_on_gamebanana() {
        let info = |base: &str, nsfw: bool| json!({"_bIsNsfw": nsfw, "_aPreviewMedia": {"_aImages": [{"_sBaseUrl": base, "_sFile": "a.jpg"}]}});
        assert_eq!(pictures(&info("https://images.gamebanana.com/img", false)), [["https://images.gamebanana.com/img/a.jpg"; 2]]);
        assert!(pictures(&info("https://images.gamebanana.com.mal.fr", false)).is_empty());
        assert!(pictures(&info("https://images.gamebanana.com/img", true)).is_empty());
    }

    #[test]
    fn sizes_skip_refused_files() {
        let file = |size: u64, ok: &str, exe: bool| json!({"_nFilesize": size, "_sAnalysisResult": ok, "_bContainsExe": exe});
        assert_eq!(sizes(&json!({"_aFiles": [file(9, "ok", false), file(4, "ok", false), file(1, "ok", true), file(99, "warning", false)]})), Some((4, 9)));
        assert_eq!(sizes(&json!({})), None);
    }

    #[test]
    fn only_idle_listed_mods_are_tidied() {
        let m = |id: &str, on| Mod { id: id.into(), name: String::new(), detail: String::new(), on, bytes: 0, dir: PathBuf::new() };
        assert!(m("12", Some(false)).idle());
        // Actif, ajouté à la main, ou pas installé : jamais.
        assert!(![m("12", Some(true)), m("", Some(false)), m("local-plage", Some(false)), m("12", None)].iter().any(Mod::idle));
    }
}
