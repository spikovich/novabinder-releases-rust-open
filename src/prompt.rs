//! A temporary copy of a button for the non-activating game panel.
use crate::{engine::*, model::*};

pub struct Prompt {
    pub button: Button,
    pub chat_open: bool,
    pub field: usize,
    id: Param,
}

fn uses_id(b: &Button) -> bool {
    b.text.contains("{id}") || b.text.contains("{ID}")
}

impl Prompt {
    pub fn needed(b: &Button, settings: &Settings, id: &str) -> bool {
        (settings.confirm && matches!(b.kind.as_str(), "punish" | "command" | "steps"))
            || b.params.iter().any(|a| a.ask || a.value.trim().is_empty())
            || (uses_id(b) && id.is_empty())
    }

    pub fn new(mut button: Button, id: &str, chat_open: bool) -> Self {
        // A report identifies a player, not a vehicle, job or organisation.
        if let Some(player) = button
            .params
            .iter_mut()
            .find(|p| p.kind == "id" && p.label == "ID игрока" && p.value.is_empty())
        {
            player.value = id.to_owned();
        }
        let field = button
            .params
            .iter()
            .position(|p| p.value.is_empty())
            .unwrap_or(0);
        Self {
            button,
            chat_open,
            field,
            id: Param {
                value: id.into(),
                ..Default::default()
            },
        }
    }

    pub fn fields(&self) -> usize {
        self.button.params.len() + usize::from(uses_id(&self.button))
    }

    pub fn current(&self) -> &Param {
        self.button.params.get(self.field).unwrap_or(&self.id)
    }

    pub fn select(&mut self, step: isize) {
        self.field =
            (self.field as isize + step).rem_euclid(self.fields().max(1) as isize) as usize;
    }

    pub fn value(&mut self) -> &mut String {
        &mut self
            .button
            .params
            .get_mut(self.field)
            .unwrap_or(&mut self.id)
            .value
    }

    pub fn is_chat(&self) -> bool {
        matches!(self.button.kind.as_str(), "command" | "punish" | "chat")
    }

    pub fn preview(&self, p: &Profile) -> String {
        let b = &self.button;
        let text = match b.kind.as_str() {
            "command" | "punish" => compose(b, true)
                .map(|v| v.join("  →  "))
                .unwrap_or_else(|e| e),
            "steps" => format!(
                "Шагов: {}. Проверь сценарий правой кнопкой мыши перед запуском.",
                b.steps.len()
            ),
            "click" => format!("Клик: {}", b.point),
            _ => b.text.clone(),
        };
        render(&text, p, &self.id.value)
    }

    pub fn plan(&self, p: &Profile, s: &Settings) -> Result<Vec<Op>, String> {
        if uses_id(&self.button) {
            check(&self.id)?;
        }
        planned(&self.button, p, s, &self.id.value, self.chat_open)
    }

    /// Only a single command with a contiguous unfinished suffix can be
    /// completed in GTA. Do not execute follow-ups or send a partial command.
    pub fn draft(&self, p: &Profile, s: &Settings) -> Option<Vec<Op>> {
        let b = &self.button;
        if !matches!(b.kind.as_str(), "command" | "punish")
            || !b.chain.is_empty()
            || b.head_keys.is_some()
            || uses_id(b)
        {
            return None;
        }
        let first = b.params.iter().position(|a| a.value.trim().is_empty())?;
        if b.params[first..].iter().any(|a| !a.value.trim().is_empty()) {
            return None;
        }
        let mut prefix = b.clone();
        prefix.params.truncate(first);
        prefix.send = false;
        let mut ops = planned(&prefix, p, s, &self.id.value, self.chat_open).ok()?;
        for op in &mut ops {
            match op {
                Op::Text(text, _) => text.push(' '),
                Op::Key(key) if crate::bridge::parse_key(key)?.contains(&13) => return None,
                _ => {}
            }
        }
        Some(ops)
    }
}
