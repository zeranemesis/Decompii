//! Les notifications du bureau, par D-Bus (org.freedesktop.Notifications). Tous montrent les boutons ; écrire sa réponse dedans
//! ne marche que sur ceux qui l'annoncent, comme KDE : ailleurs, un clic ouvre la conversation.
use super::{Act, answer, choices};
use crate::friends::{Caller, Why};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};
use tokio::runtime::Runtime;
use zbus::{Connection, Proxy, export::ordered_stream::OrderedStreamExt, Variant};

const NAME: &str = "org.freedesktop.Notifications";

pub struct Notices {
    /// zbus lit le bus sur ce fil à lui.
    rt: Runtime,
    bus: Proxy<'static>,
    /// Les boutons et la réponse écrite, si ce bureau les a.
    can: Vec<String>,
    /// Celles à l'écran, et de qui elles parlent.
    shown: Arc<Mutex<HashMap<u32, Caller>>>,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

impl Notices {
    pub fn new(act: Act) -> zbus::Result<Notices> {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build()?;
        let (bus, can, mut signals) = rt.block_on(async {
            let bus = Proxy::new_owned(Connection::session().await?, NAME, "/org/freedesktop/Notifications", NAME).await?;
            let can = bus.call("GetCapabilities", &()).await?;
            let signals = bus.receive_all_signals().await?;
            zbus::Result::Ok((bus, can, signals))
        })?;
        let shown: Arc<Mutex<HashMap<u32, Caller>>> = Arc::default();
        let (on, known) = (rt.handle().clone(), shown.clone());
        // Un fil à part : `show` tient la liste en attendant sa réponse, que le fil de zbus doit pouvoir lire.
        std::thread::spawn(move || {
            while let Some(signal) = on.block_on(signals.next()) {
                let kind = signal.header().member().map(|m| m.to_string()).unwrap_or_default();
                let mut known = known.lock().unwrap();
                if let Ok((id, _)) = signal.body().deserialize::<(u32, u32)>() {
                    if kind == "NotificationClosed" {
                        known.remove(&id);
                    }
                } else if let Ok((id, said)) = signal.body().deserialize::<(u32, String)>()
                    && let Some(&(friend, _)) = known.get(&id)
                {
                    // « inline-reply » est aussi annoncé comme un bouton : la réponse arrive à part.
                    match kind.as_str() {
                        "NotificationReplied" => act(answer(friend, "dire", &said)),
                        "ActionInvoked" if said != "inline-reply" => act(answer(friend, &said, "")),
                        _ => {}
                    }
                }
            }
        });
        Ok(Notices { rt, bus, can, shown })
    }

    pub fn show(&self, text: &str, caller: Caller, face: Option<&Path>) -> zbus::Result<()> {
        let can = |what: &str| self.can.iter().any(|c| c.as_str() == what);
        let why = caller.1;
        let (title, words) = text.split_once(" : ").filter(|_| why == Why::Message).unwrap_or(("Decompii", text));
        let mut actions = vec!["default".to_string(), tr!("Ouvrir Decompii").into()];
        if can("inline-reply") && why != Why::Request {
            actions.extend(["inline-reply".into(), tr!("Répondre").into()]);
        }
        actions.extend(choices(why).into_iter().flat_map(|(does, label)| [does, label.into()]));
        // Muette : Decompii joue déjà son propre son.
        let mut hints: HashMap<&str, Variant> = [("suppress-sound", true.into()), ("desktop-entry", "decompii".into())].into();
        if let Some(face) = face {
            hints.insert("image-path", face.to_string_lossy().into_owned().into());
        }
        let words = if can("body-markup") { escape(words) } else { words.into() };
        // Tenu pendant l'envoi : un clic immédiat attend de savoir de qui il parle.
        let mut shown = self.shown.lock().unwrap();
        let id: u32 = self.rt.block_on(self.bus.call("Notify", &("Decompii", 0u32, "decompii", title, words, actions, hints, -1i32)))?;
        shown.insert(id, caller);
        Ok(())
    }

    /// Retire nos notifications : une réponse écrite une fois Decompii fermé serait perdue.
    pub fn clear(&self) {
        let ids: Vec<u32> = self.shown.lock().unwrap().drain().map(|(id, _)| id).collect();
        for id in ids {
            let _ = self.rt.block_on(self.bus.call::<_, _, ()>("CloseNotification", &(id,)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Event;

    /// Sur un vrai bureau : répondre « salut » à la notification qui s'affiche.
    #[test]
    #[ignore = "demande un bureau, et quelqu'un pour répondre"]
    fn an_answer_comes_back() {
        let (tx, rx) = std::sync::mpsc::channel();
        let notices = Notices::new(Arc::new(move |e| _ = tx.send(e))).unwrap();
        let id = iroh::SecretKey::from_bytes(&[7; 32]).public();
        notices.show("Léa : on joue <ce soir> ?", (id, Why::Message), None).unwrap();
        let said = rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap();
        assert!(matches!(said, Event::Reply(i, w) if i == id && w == "salut"));
        notices.clear();
    }
}
