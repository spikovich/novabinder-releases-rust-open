//! Changes made to buttons and groups from the in-game panel. The overlay and the settings
//! window apply the same functions to their own copies of the profile.
use crate::{bridge::parse_key, model::*};

/// The list a button is shown in.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Report,
    Chat,
    Group(String),
    /// A list of all buttons of one kind: nothing can be taken off it.
    All,
}
fn list<'a>(p: &'a mut Profile, place: &Place) -> Option<&'a mut Vec<String>> {
    match place {
        Place::Report => Some(&mut p.help_layout.bar),
        Place::Chat => Some(&mut p.layout.bar),
        Place::Group(id) => p
            .quick
            .groups
            .iter_mut()
            .find(|g| g.id == *id)
            .map(|g| &mut g.buttons),
        Place::All => None,
    }
}
fn same(a: &str, b: &[u16]) -> bool {
    parse_key(a).is_some_and(|mut a| {
        let mut b = b.to_vec();
        a.sort_unstable();
        b.sort_unstable();
        a == b
    })
}
pub fn check(p: &Profile, chat_key: &str, b: &Button) -> Result<(), String> {
    let line = |s: &str, limit: usize| {
        !s.trim().is_empty() && s.chars().count() <= limit && !s.chars().any(char::is_control)
    };
    if !line(&b.title, 60) {
        return Err("Нужна подпись до 60 знаков".into());
    }
    match b.kind.as_str() {
        "reply" | "chat" if !line(&b.text, 2000) => {
            return Err("Нужен текст в одну строку, до 2000 знаков".into())
        }
        "command" | "punish" if !line(&b.text, 2000) || !b.text.starts_with('/') => {
            return Err("Команда начинается с / и занимает одну строку".into())
        }
        _ => {}
    }
    if b.hotkey.is_empty() {
        return Ok(());
    }
    let key = parse_key(&b.hotkey).ok_or("Клавиша не распознана. Пример: Shift+1")?;
    let taken = crate::bridge::SERVICE
        .iter()
        .map(|(_, title, k)| (*title, *k))
        .chain([("Чат игры", chat_key), ("Enter", "Enter")])
        .chain(HOT.iter().map(|(id, title, _)| {
            let k = p.hotkeys.get(*id).map(String::as_str).unwrap_or_default();
            (*title, k)
        }))
        .chain(
            p.buttons
                .iter()
                .filter(|x| x.id != b.id)
                .map(|x| (x.title.as_str(), x.hotkey.as_str())),
        )
        .find(|(_, k)| same(k, &key));
    match taken {
        Some((title, _)) => Err(format!("Клавиша занята: {title}")),
        None => Ok(()),
    }
}
/// Saves the edited fields. A new button also gets into the open list.
pub fn save(p: &mut Profile, b: &Button, place: &Place) {
    if let Some(old) = p.buttons.iter_mut().find(|x| x.id == b.id) {
        old.title = b.title.clone();
        old.text = b.text.clone();
        old.hotkey = b.hotkey.clone();
        return;
    }
    p.buttons.push(b.clone());
    if let Some(v) = list(p, place) {
        v.push(b.id.clone())
    }
}
/// Takes the button off one list. The button itself stays in the profile.
pub fn take_off(p: &mut Profile, id: &str, place: &Place) {
    if let Some(v) = list(p, place) {
        v.retain(|x| x != id)
    }
}
pub fn name_group(p: &mut Profile, id: &str, title: &str) {
    if let Some(g) = p.quick.groups.iter_mut().find(|g| g.id == id) {
        g.title = title.into()
    } else {
        p.quick.groups.push(Group {
            id: id.into(),
            title: title.into(),
            ..Default::default()
        })
    }
}
