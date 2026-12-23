//! Notification Windows à laquelle on répond sans ouvrir Decompii.
use crate::{Event, chat::{BRAVO, COMING, LATER, WAVE}, friends::{Caller, EndpointId, Why}, langue::t};
use std::{cell::RefCell, collections::VecDeque, path::Path, sync::Arc};
use windows::{
    Data::Xml::Dom::XmlDocument,
    Foundation::{IPropertyValue, TypedEventHandler},
    UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager},
    core::{HSTRING, IInspectable, Interface, Result},
};

const APP: &str = "zeranemesis.Decompii";

pub type Act = Arc<dyn Fn(Event) + Send + Sync>;

pub struct Notices {
    act: Act,
    /// Gardées en vie : Windows n'appelle plus celles qu'on a lâchées.
    shown: RefCell<VecDeque<ToastNotification>>,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn xml(text: &str, why: Why, face: Option<&Path>) -> String {
    let (title, words) = text.split_once(" : ").filter(|_| why == Why::Message).unwrap_or(("Decompii", text));
    let button = |label: &str, does: &str, more: &str| format!(r#"<action content="{}" arguments="{}"{more}/>"#, escape(label), escape(does));
    let say = |words: &str| button(words, &format!("dit:{words}"), "");
    let field = format!(r#"<input id="mot" type="text" placeHolderContent="{}"/>{}"#, escape(tr!("Répondre")), button(tr!("Envoyer"), "dire", r#" hint-inputId="mot""#));
    let actions = match why {
        Why::Message => field + &say(t(WAVE)),
        Why::Trophy => field + &say(t(BRAVO)),
        Why::Invite => field + &say(t(COMING)) + &say(t(LATER)),
        Why::Request => button(tr!("Accepter"), "oui", "") + &button(tr!("Refuser"), "non", ""),
    };
    let face = face.and_then(|f| reqwest::Url::from_file_path(f).ok()).map_or(String::new(), |f| format!(r#"<image placement="appLogoOverride" hint-crop="circle" src="{}"/>"#, escape(f.as_str())));
    // Muette : Decompii joue déjà son propre son.
    format!(
        r#"<toast launch="ouvrir"><visual><binding template="ToastGeneric"><text>{}</text><text>{}</text>{face}</binding></visual><actions>{actions}</actions><audio silent="true"/></toast>"#,
        escape(title),
        escape(words)
    )
}

/// Ce que le joueur a fait de la notification. Un envoi sans texte ouvre la conversation.
fn answer(id: EndpointId, does: &str, typed: &str) -> Event {
    match does {
        "oui" | "non" => Event::Judge(id, does == "oui"),
        "dire" if !typed.trim().is_empty() => Event::Reply(id, typed.into()),
        _ => does.strip_prefix("dit:").map_or(Event::Answer(Some(id)), |words| Event::Reply(id, words.into())),
    }
}

/// Le nom et l'image que Windows montre ; sans eux il refuse la notification d'un programme non installé.
fn register(dir: &Path) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegSetKeyValueW};
    let icon = dir.join("icone.png");
    let drawn = image::RgbaImage::from_raw(128, 128, crate::tray::logo(128)).is_some_and(|i| i.save(&icon).is_ok());
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let key = wide(&format!("Software\\Classes\\AppUserModelId\\{APP}"));
    for (name, value) in [("DisplayName", "Decompii".into()), ("IconUri", icon.to_string_lossy())].iter().take(1 + usize::from(drawn)) {
        let (name, value) = (wide(name), wide(value));
        // SAFETY: textes terminés par zéro, vivants pendant l'appel, et la taille est en octets.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), value.len() as u32 * 2) };
    }
}

impl Notices {
    pub fn new(dir: &Path, act: Act) -> Notices {
        register(dir);
        clear(); // d'un arrêt brutal : plus personne n'écouterait leur réponse
        Notices { act, shown: RefCell::default() }
    }

    pub fn show(&self, text: &str, (id, why): Caller, face: Option<&Path>) -> Result<()> {
        let doc = XmlDocument::new()?;
        doc.LoadXml(&HSTRING::from(xml(text, why, face)))?;
        let toast = ToastNotification::CreateToastNotification(&doc)?;
        let act = self.act.clone();
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
            if let Some(args) = args.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()) {
                let typed = args.UserInput().and_then(|v| v.Lookup(&HSTRING::from("mot"))?.cast::<IPropertyValue>()?.GetString());
                act(answer(id, &args.Arguments()?.to_string(), &typed.unwrap_or_default().to_string()));
            }
            Ok(())
        }))?;
        let (act, words) = (self.act.clone(), text.to_string());
        toast.Failed(&TypedEventHandler::new(move |_, _| {
            act(Event::Unshown(words.clone(), id));
            Ok(())
        }))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(APP))?.Show(&toast)?;
        let mut shown = self.shown.borrow_mut();
        shown.push_back(toast);
        if shown.len() > 20 {
            shown.pop_front();
        }
        Ok(())
    }
}

/// Retire nos notifications : une réponse écrite une fois Decompii fermé serait perdue.
pub fn clear() {
    let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&HSTRING::from(APP)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_reads_our_notifications() {
        let nasty = "Tom <&\"'> : </text><action content=\"piège\"/> 👋";
        for (why, actions) in [(Why::Message, 2), (Why::Invite, 3), (Why::Request, 2), (Why::Trophy, 2)] {
            let doc = XmlDocument::new().unwrap();
            doc.LoadXml(&HSTRING::from(xml(nasty, why, Some(Path::new(r"C:\a & b\visage.png"))))).unwrap();
            assert_eq!(doc.GetElementsByTagName(&HSTRING::from("action")).unwrap().Length().unwrap(), actions);
        }
    }

    #[test]
    fn answers_go_where_they_should() {
        let id = iroh::SecretKey::from_bytes(&[7; 32]).public();
        assert!(matches!(answer(id, "dire", "salut"), Event::Reply(i, w) if i == id && w == "salut"));
        assert!(matches!(answer(id, "dit:J'arrive !", "oublié"), Event::Reply(_, w) if w == COMING));
        assert!(matches!(answer(id, "oui", ""), Event::Judge(_, true)) && matches!(answer(id, "non", ""), Event::Judge(_, false)));
        assert!(matches!(answer(id, "dire", "  "), Event::Answer(Some(_))) && matches!(answer(id, "ouvrir", "x"), Event::Answer(Some(_))));
    }
}
