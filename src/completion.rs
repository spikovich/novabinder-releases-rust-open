//! Short-lived command-name matching. No chat messages or arguments are retained.
use crate::model::Profile;
use std::collections::BTreeMap;

pub const ROWS: usize = 5;

pub struct Suggestion {
    pub name: String,
    pub hint: String,
    pub syntax: String,
    has_args: bool,
}

#[derive(Default)]
pub struct Completion {
    prefix: String,
    // Keep only a count past the last matching prefix so Backspace can recover.
    unmatched: usize,
    matches: Vec<Suggestion>,
    selected: usize,
    syntax: Option<String>,
}

impl Completion {
    pub fn visible(&self) -> bool {
        !self.prefix.is_empty()
    }

    pub fn syntax(&self) -> Option<&str> {
        self.syntax.as_deref()
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn matches(&self) -> &[Suggestion] {
        &self.matches
    }

    pub fn first(&self) -> usize {
        (self.selected / ROWS) * ROWS
    }

    pub fn step(&mut self, delta: isize) {
        self.selected = (self.selected as isize + delta)
            .rem_euclid(self.matches.len().max(1) as isize) as usize;
    }

    fn filter(&mut self, p: &Profile) {
        self.selected = 0;
        self.matches.clear();
        if self.prefix.is_empty() || self.unmatched != 0 {
            return;
        }
        let mut unique = BTreeMap::new();
        for b in &p.buttons {
            if !matches!(b.kind.as_str(), "command" | "punish")
                || b.text.chars().any(char::is_control)
            {
                continue;
            }
            let Some(name) = b.text.split_whitespace().next() else {
                continue;
            };
            if !(2..=49).contains(&name.len())
                || !name.starts_with('/')
                || !name[1..]
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                continue;
            }
            let lower = name.to_ascii_lowercase();
            if !lower.starts_with(&self.prefix) {
                continue;
            }
            unique.entry(lower).or_insert_with(|| {
                let mut syntax = name.to_owned();
                for param in &b.params {
                    if b.head_keys
                        .as_ref()
                        .is_some_and(|keys| !keys.contains(&param.key))
                    {
                        continue;
                    }
                    syntax.push_str(&format!(" [{}]", param.label));
                }
                Suggestion {
                    name: name.into(),
                    hint: if b.hint.is_empty() {
                        b.title.clone()
                    } else {
                        b.hint.clone()
                    },
                    has_args: syntax != name || b.text.split_whitespace().nth(1).is_some(),
                    syntax,
                }
            });
        }
        self.matches.extend(unique.into_values());
    }

    /// False ends recognition for the rest of this chat line.
    pub fn input(&mut self, ch: char, p: &Profile) -> bool {
        if self.syntax.is_some() {
            return false;
        }
        match ch {
            '\u{8}' => {
                if self.unmatched > 0 {
                    self.unmatched -= 1;
                } else {
                    self.prefix.pop();
                }
            }
            '/' if self.prefix.is_empty() => self.prefix.push('/'),
            ' ' => {
                let Some(exact) = self
                    .matches
                    .iter()
                    .find(|s| s.name.eq_ignore_ascii_case(&self.prefix))
                else {
                    return false;
                };
                self.syntax = Some(exact.syntax.clone());
                self.matches.clear();
                return true;
            }
            c if self.visible() && (c.is_ascii_alphanumeric() || c == '_') => {
                if self.prefix.len() + self.unmatched >= 49 {
                    return false;
                }
                if self.unmatched != 0 {
                    self.unmatched += 1;
                    return true;
                }
                self.prefix.push(c.to_ascii_lowercase());
            }
            _ => return false,
        }
        self.filter(p);
        if self.matches.is_empty() && self.prefix.len() > 1 && self.unmatched == 0 {
            self.prefix.pop();
            self.unmatched = 1;
        }
        true
    }

    /// Only the missing ASCII suffix goes to GTA. Never select, clear or send the line.
    pub fn accept(&mut self, index: usize) -> Option<String> {
        let item = self.matches.get(index)?;
        let mut suffix = item.name[self.prefix.len()..].to_owned();
        if item.has_args {
            suffix.push(' ');
        }
        self.syntax = Some(item.syntax.clone());
        self.matches.clear();
        Some(suffix)
    }
}
