//! La notification du système à laquelle on répond sans ouvrir Decompii. Chaque système a son fichier.
#[cfg_attr(windows, path = "notice/windows.rs")]
#[cfg_attr(not(windows), path = "notice/linux.rs")]
mod os;

use crate::{Event, chat::{BRAVO, COMING, LATER, WAVE}, friends::{EndpointId, Why}, langue::t};
pub use os::*;
use std::sync::Arc;

pub type Act = Arc<dyn Fn(Event) + Send + Sync>;

/// Les boutons sous l'annonce : ce qu'ils demandent (voir `answer`), et leur nom.
fn choices(why: Why) -> Vec<(String, &'static str)> {
    let say = |words: &'static str| (format!("dit:{}", t(words)), t(words));
    match why {
        Why::Message => vec![say(WAVE)],
        Why::Trophy | Why::Drawing => vec![say(BRAVO)],
        Why::Knock => vec![("porte".into(), tr!("Ouvrir ma porte"))],
        Why::Invite => vec![say(COMING), say(LATER)],
        Why::Request => vec![("oui".into(), tr!("Accepter")), ("non".into(), tr!("Refuser"))],
    }
}

/// Ce que le joueur a fait de la notification. Un envoi sans texte ouvre la conversation.
fn answer(id: EndpointId, does: &str, typed: &str) -> Event {
    match does {
        "porte" => Event::OpenDoor(id),
        "oui" | "non" => Event::Judge(id, does == "oui"),
        "dire" if !typed.trim().is_empty() => Event::Reply(id, typed.into()),
        _ => does.strip_prefix("dit:").map_or(Event::Answer(Some(id)), |words| Event::Reply(id, words.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_go_where_they_should() {
        let id = iroh::SecretKey::from_bytes(&[7; 32]).public();
        assert!(matches!(answer(id, "dire", "salut"), Event::Reply(i, w) if i == id && w == "salut"));
        assert!(matches!(answer(id, "dit:J'arrive !", "oublié"), Event::Reply(_, w) if w == COMING));
        assert!(matches!(answer(id, "oui", ""), Event::Judge(_, true)) && matches!(answer(id, "non", ""), Event::Judge(_, false)));
        assert!(matches!(answer(id, "dire", "  "), Event::Answer(Some(_))) && matches!(answer(id, "ouvrir", "x"), Event::Answer(Some(_))));
    }
}
