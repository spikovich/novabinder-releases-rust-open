//! Declarative packs only. Imported buttons are inert until explicitly used.
use crate::model::{Button, Profile};
use serde::Deserialize;
#[derive(Deserialize)]
struct Pack {
    format: String,
    name: String,
    buttons: Vec<Button>,
}
pub fn pack(bytes: &[u8]) -> Result<Profile, String> {
    let p: Pack = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    if p.format != "nova-rust-pack-1"
        || p.name.trim().is_empty()
        || p.buttons.is_empty()
        || p.buttons.len() > 200
    {
        return Err("Нужен пакет nova-rust-pack-1 на 1–200 кнопок".into());
    }
    let mut tmp = Profile {
        name: p.name,
        buttons: p.buttons,
        ..Default::default()
    };
    tmp.clean()?;
    for b in &mut tmp.buttons {
        defuse(b, 0)?;
    }
    Ok(tmp)
}
/// Checks a button and every nested `after` button, and clears what could fire on its own:
/// hotkeys and automatic sending. Nested buttons run when the parent is a click or steps,
/// so they must be cleaned too.
fn defuse(b: &mut Button, depth: usize) -> Result<(), String> {
    if depth > 3 {
        return Err("Слишком глубокая вложенность действий".into());
    }
    if !matches!(
        b.kind.as_str(),
        "reply" | "chat" | "command" | "punish" | "steps" | "click"
    ) || (depth == 0 && b.title.trim().is_empty())
    {
        return Err("Проверь вид и название кнопки".into());
    }
    b.hotkey.clear();
    b.send = false;
    for x in &mut b.after {
        defuse(x, depth + 1)?;
    }
    Ok(())
}
pub fn merge(p: &mut Profile, pack: Profile) -> Result<usize, String> {
    let n = pack.buttons.len();
    if n + p.buttons.len() > 3000 {
        return Err("Слишком много кнопок".into());
    }
    if pack.buttons.iter().any(|b| p.get(&b.id).is_some()) {
        return Err("В профиле уже есть ID из этого пакета. Существующие кнопки сохранены.".into());
    }
    for mut b in pack.buttons {
        if b.group.is_empty() {
            b.group = pack.name.clone()
        }
        if matches!(b.kind.as_str(), "command" | "chat" | "punish") {
            p.layout.bar.push(b.id.clone())
        } else {
            p.help_layout.bar.push(b.id.clone())
        }
        p.buttons.push(b)
    }
    Ok(n)
}
