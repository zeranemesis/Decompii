//! Les mods d'un jeu. Recherche et installation passent par l'outil `mods.py` de chaque moteur : c'est lui qui sait
//! ce que le moteur accepte, et il refuse les exécutables. Ici : ce qui est installé, l'affichage et les aperçus.
use crate::{friends::clean, library::Game, storage};
use serde_json::Value;
use std::{
    fs, io,
    path::PathBuf,
    process::Command,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Mod {
    /// Numéro GameBanana ; vide pour un dossier déposé à la main.
    pub id: String,
    pub name: String,
    pub detail: String,
    /// `None` : sur GameBanana, pas installé.
    pub on: Option<bool>,
    dir: PathBuf,
}

/// Les mods installés et leur taille. Lent pour de gros packs : à appeler en arrière-plan.
pub fn installed(game: &Game) -> Vec<Mod> {
    let mut mods = list(game);
    mods.iter_mut().for_each(|m| m.detail += &format!("  ·  {}", storage::size(storage::weigh(&m.dir))));
    mods
}

pub fn list(game: &Game) -> Vec<Mod> {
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
        return Some(Mod { id: folder, name: text("name"), detail, on: Some(on), dir });
    }
    if !["romfs", "code.ips", "exefs"].iter().any(|n| dir.join(n).exists()) {
        return None; // un téléchargement coupé, ou autre chose qu'un mod
    }
    let (id, name) = folder.split_once(' ').filter(|(id, _)| id.parse::<u64>().is_ok()).unwrap_or(("", &folder));
    let effect = if dir.join("code.ips").is_file() { tr!("change le code du jeu, retraduit au lancement") } else { tr!("remplace des fichiers du jeu") };
    let author = text("auteur");
    let detail = if author.is_empty() { effect.into() } else { format!("{author}  ·  {effect}") };
    Some(Mod { id: id.into(), name: name.into(), detail, on: Some(!dir.join("desactive").exists()), dir })
}

/// Active ou écarte un mod. Le format de dolnative appartient à son outil : on le lui demande.
pub fn set_on(m: &Mod, on: bool, game: &Game, script: Option<Command>) -> Result<(), String> {
    if game.engine.id == "dolnative" {
        return run(script, &[if on { "enable" } else { "disable" }, &game.rom.to_string_lossy(), &m.id]).map(drop);
    }
    let flag = m.dir.join("desactive");
    let done = if on { fs::remove_file(flag) } else { fs::write(flag, "") };
    done.map_err(|e| e.to_string())
}

pub fn remove(m: &Mod) -> io::Result<()> {
    fs::remove_dir_all(&m.dir)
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

/// Une page de GameBanana, les plus téléchargés d'abord, et s'il en reste après elle.
pub fn online(script: Option<Command>, game: &Game, page: u32) -> Result<(Vec<Mod>, bool), String> {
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
        mods.push(Mod { id: f[1].into(), name: name.into(), detail, on: None, dir: PathBuf::new() });
    }
    (mods, more)
}

pub fn install(script: Option<Command>, game: &Game, id: &str) -> Result<(), String> {
    if game.engine.id == "ctrnative" {
        run(script, &["installe", &game.code, id])?;
    } else {
        run(script, &["install", &game.rom.to_string_lossy(), id])?;
    }
    Ok(())
}

/// La description du mod et l'adresse de sa première image.
pub async fn about(http: &reqwest::Client, id: &str) -> Option<(String, Option<String>)> {
    let url = format!("https://gamebanana.com/apiv11/Mod/{}?_csvProperties=_sDescription,_sText,_aPreviewMedia,_bIsNsfw", id.parse::<u64>().ok()?);
    let body = http.get(url).send().await.ok()?.error_for_status().ok()?.bytes().await.ok()?;
    let info: Value = serde_json::from_slice(&body).ok()?;
    // Le sous-titre puis le texte de la page : l'un ou l'autre est souvent vide ou trop court.
    let text: Vec<String> = [&info["_sDescription"], &info["_sText"]].into_iter().filter_map(Value::as_str).map(plain).filter(|t| !t.is_empty()).collect();
    Some((text.join("  ·  "), picture_of(&info)))
}

/// Le texte d'une page HTML, sur une ligne et sans ses balises.
fn plain(html: &str) -> String {
    let mut text = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => (tag, text) = (true, text + " "),
            '>' if tag => tag = false,
            c if !tag => text.push(c),
            _ => {}
        }
    }
    for (code, c) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#039;", "'"), ("&amp;", "&")] {
        text = text.replace(code, c);
    }
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() { text } else { clean(&text, 500) }
}

/// Seulement chez GameBanana, et jamais pour un mod marqué adulte.
fn picture_of(info: &Value) -> Option<String> {
    if info["_bIsNsfw"].as_bool() != Some(false) {
        return None;
    }
    let image = &info["_aPreviewMedia"]["_aImages"][0];
    let file = image["_sFile220"].as_str().or(image["_sFile"].as_str())?;
    let url = format!("{}/{file}", image["_sBaseUrl"].as_str()?);
    url.starts_with("https://images.gamebanana.com/").then_some(url)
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
        assert_eq!(plain("<p>Karts &amp; <b>pistes</b>,<br>d&#39;après Wii</p>"), "Karts & pistes , d'après Wii");
        assert_eq!(plain("<img src=x>"), "");
    }

    #[test]
    fn previews_stay_on_gamebanana() {
        let info = |base: &str, nsfw: bool| json!({"_bIsNsfw": nsfw, "_aPreviewMedia": {"_aImages": [{"_sBaseUrl": base, "_sFile": "a.jpg"}]}});
        assert_eq!(picture_of(&info("https://images.gamebanana.com/img", false)).unwrap(), "https://images.gamebanana.com/img/a.jpg");
        assert!(picture_of(&info("https://images.gamebanana.com.mal.fr", false)).is_none());
        assert!(picture_of(&info("https://images.gamebanana.com/img", true)).is_none());
    }
}
