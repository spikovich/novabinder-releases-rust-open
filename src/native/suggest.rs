use super::*;
use crate::completion::{Completion, ROWS};

const HEADER: i32 = 34;
const ROW: i32 = 32;
const FOOTER: i32 = 38;

pub(super) struct ChatKeys {
    pub model: Completion,
    previous: [bool; 256],
    expires: u64,
}

fn editing_keys() -> impl Iterator<Item = u16> {
    [VK_BACK, VK_TAB, VK_SPACE, VK_INSERT, VK_DELETE, VK_OEM_102]
        .into_iter()
        .chain(VK_PRIOR..=VK_DOWN)
        .chain(VK_0..=VK_9)
        .chain(VK_A..=VK_Z)
        .chain(VK_NUMPAD0..=VK_DIVIDE)
        .chain(VK_OEM_1..=VK_OEM_3)
        .chain(VK_OEM_4..=VK_OEM_8)
}

// Use the game's keyboard layout and leave its dead-key state unchanged.
unsafe fn character(window: HWND, vk: u16) -> Option<char> {
    if vk == VK_BACK {
        return Some('\u{8}');
    }
    if vk == VK_DIVIDE {
        return Some('/');
    }
    if (VK_NUMPAD0..=VK_NUMPAD9).contains(&vk) {
        return char::from_digit((vk - VK_NUMPAD0) as u32, 10);
    }
    let layout = GetKeyboardLayout(GetWindowThreadProcessId(window, null_mut()));
    let mut state = [0u8; 256];
    if down(VK_SHIFT) {
        state[VK_SHIFT as usize] = 0x80;
    }
    let mut buf = [0u16; 4];
    let scan = MapVirtualKeyExW(vk as _, MAPVK_VK_TO_VSC, layout);
    let n = ToUnicodeEx(
        vk as _,
        scan,
        state.as_ptr(),
        buf.as_mut_ptr(),
        4,
        4,
        layout,
    );
    (n == 1).then(|| char::from_u32(buf[0] as u32)).flatten()
}

impl Panel {
    pub(super) unsafe fn begin_completion(&mut self) {
        if !self.s.autocomplete || self.ring || !self.items.is_empty() {
            return;
        }
        // Ignore the key that opened chat and movement keys already held.
        let mut previous = [false; 256];
        for vk in editing_keys() {
            previous[vk as usize] = down(vk);
        }
        self.completion = Some(ChatKeys {
            previous,
            model: Completion::default(),
            expires: self.now() + 15_000,
        });
        SetTimer(self.h, 1, 10, None);
    }

    pub(super) fn end_completion(&mut self) {
        if self.completion.take().is_some() {
            unsafe {
                SetTimer(self.h, 1, 25, None);
            }
            self.dirty = true;
        }
    }

    pub(super) unsafe fn poll_completion(&mut self, now: u64) {
        let Some(keys) = &mut self.completion else {
            return;
        };
        let Some(game) = self.target.as_ref().filter(|t| t.active()) else {
            self.end_completion();
            return;
        };
        if !self.s.enabled
            || !self.s.autocomplete
            || !self.chat
            || self.task.is_some()
            || self.prompt.is_some()
            || !self.items.is_empty()
            || self.ring
            || now >= keys.expires
            || down(VK_ESCAPE)
            || down(VK_RETURN)
        {
            self.end_completion();
            return;
        }
        if keys.model.syntax().is_some() {
            return; // the player is entering parameters; only show usage
        }
        let vk = match keys.stroke(|k| down(k)) {
            Ok(Some(vk)) => vk,
            Ok(None) => return,
            Err(()) => {
                self.end_completion();
                return;
            }
        };
        self.dirty = true;
        keys.expires = now + 15_000;
        match vk {
            VK_UP | VK_DOWN if keys.model.visible() => {
                keys.model.step(if vk == VK_UP { -1 } else { 1 });
            }
            VK_TAB if !keys.model.matches().is_empty() && !down(VK_SHIFT) => {
                let index = keys.model.selected();
                self.complete(index);
            }
            _ => {
                if !character(game.window, vk).is_some_and(|c| keys.model.input(c, &self.p)) {
                    self.end_completion();
                } else if keys.model.syntax().is_some() {
                    SetTimer(self.h, 1, 25, None);
                }
            }
        }
    }

    unsafe fn complete(&mut self, index: usize) {
        let Some(game) = self.target.as_ref().filter(|t| t.active()) else {
            return;
        };
        if !self.s.enabled
            || !self.chat
            || self.task.is_some()
            || self.prompt.is_some()
            || !self.items.is_empty()
            || [
                VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, VK_RETURN, VK_ESCAPE,
            ]
            .into_iter()
            .any(|k| down(k))
        {
            return;
        }
        let now = self.now();
        let Some(keys) = &mut self.completion else {
            return;
        };
        let Some(suffix) = keys.model.accept(index) else {
            return;
        };
        keys.expires = now + 15_000;
        SetTimer(self.h, 1, 25, None);
        self.dirty = true;
        // Deliberately skip command plans: no T, Ctrl+A, Enter or follow-ups.
        let ok = if suffix.is_empty() {
            true
        } else if self.p.behavior.paste_method == "typing" {
            suffix
                .encode_utf16()
                .all(|ch| game.active() && key(ch, false, true) && key(ch, true, true))
        } else {
            clipboard(self.h, &suffix) && GetClipboardOwner() == self.h && game.active() && paste()
        };
        if !ok {
            self.end_completion();
            self.flash("Проверь строку чата: ввод не завершён");
        }
    }

    pub(super) unsafe fn click_suggestion(&mut self, x: i32, y: i32) {
        let Some(keys) = &self.completion else { return };
        if (8..PANEL_W - 8).contains(&x) && (HEADER..HEADER + ROW * ROWS as i32).contains(&y) {
            let index = keys.model.first() + ((y - HEADER) / ROW) as usize;
            self.complete(index);
        }
    }
}

impl ChatKeys {
    // Modifiers alone (Alt+Shift, Ctrl+Shift) and Win+Space change layouts
    // without editing the chat line. Shortcuts like Ctrl+V invalidate the prefix.
    fn stroke(&mut self, held: impl Fn(u16) -> bool) -> Result<Option<u16>, ()> {
        let mut stroke = None;
        for vk in editing_keys() {
            let pressed = held(vk);
            let was = std::mem::replace(&mut self.previous[vk as usize], pressed);
            if pressed && !was && stroke.replace(vk).is_some() {
                return Err(()); // Multiple new keys: their order is unknown.
            }
        }
        let Some(vk) = stroke else { return Ok(None) };
        if held(VK_CONTROL) || held(VK_MENU) {
            return Err(());
        }
        if held(VK_LWIN) || held(VK_RWIN) {
            return if vk == VK_SPACE { Ok(None) } else { Err(()) };
        }
        Ok(Some(vk))
    }

    pub(super) unsafe fn draw(&self, dc: HDC, ac: u32) -> i32 {
        let model = &self.model;
        if let Some(syntax) = model.syntax() {
            label(dc, 13, 0, 485, FOOTER, syntax, ac, 15, true, LEFT);
            return FOOTER;
        }
        let list = model.matches();
        if list.is_empty() {
            label(
                dc,
                13,
                0,
                485,
                FOOTER,
                "Нет совпадений  •  Backspace — исправить",
                GRAY,
                15,
                false,
                LEFT,
            );
            return FOOTER;
        }
        let title = format!("Команды   {} / {}", model.selected() + 1, list.len());
        label(dc, 13, 0, 180, HEADER, &title, ac, 15, true, LEFT);
        label(
            dc,
            196,
            0,
            305,
            HEADER,
            "↑ ↓  выбрать    Tab / ЛКМ  дописать",
            GRAY,
            14,
            false,
            MID,
        );
        let mut y = HEADER;
        for (index, item) in list.iter().enumerate().skip(model.first()).take(ROWS) {
            let selected = model.selected() == index;
            fill(
                dc,
                8,
                y,
                PANEL_W - 16,
                ROW - 2,
                if selected { 0x30475a } else { 0x1e2b3c },
            );
            label(
                dc,
                15,
                y,
                168,
                ROW - 2,
                &item.name,
                if selected { ac } else { WHITE },
                16,
                true,
                LEFT,
            );
            label(dc, 185, y, 306, ROW - 2, &item.hint, GRAY, 14, false, LEFT);
            y += ROW;
        }
        label(
            dc,
            13,
            y,
            485,
            FOOTER,
            &list[model.selected()].syntax,
            ac,
            14,
            false,
            LEFT,
        );
        y + FOOTER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_switch_preserves_completion_but_paste_cancels_it() {
        let mut keys = ChatKeys {
            model: Completion::default(),
            previous: [false; 256],
            expires: 0,
        };
        let mut poll = |held: &[u16]| keys.stroke(|vk| held.contains(&vk));
        assert_eq!(poll(&[VK_MENU, VK_SHIFT]), Ok(None));
        assert_eq!(poll(&[VK_CONTROL, VK_SHIFT]), Ok(None));
        assert_eq!(poll(&[VK_LWIN, VK_SPACE]), Ok(None));
        assert_eq!(poll(&[VK_SPACE]), Ok(None));
        assert_eq!(poll(&[VK_OEM_2]), Ok(Some(VK_OEM_2)));
        assert_eq!(poll(&[VK_OEM_2]), Ok(None));
        assert_eq!(poll(&[VK_G]), Ok(Some(VK_G)));
        assert_eq!(poll(&[VK_CONTROL, VK_V]), Err(()));
        assert_eq!(poll(&[VK_O, VK_TAB]), Err(()));
    }

    #[test]
    fn suggestions_render_without_a_foreground_window() {
        let mut keys = ChatKeys {
            model: Completion::default(),
            previous: [false; 256],
            expires: 0,
        };
        let p = Profile::standard();
        unsafe {
            let board = Surface::new(PANEL_W, PANEL_H).unwrap();
            let accent = 0x63dbbf;
            keys.model.input('/', &p);
            assert_eq!(
                keys.draw(board.dc, accent),
                HEADER + ROW * ROWS as i32 + FOOTER
            );
            keys.model.input('g', &p);
            keys.model.input('o', &p);
            assert_eq!(keys.draw(board.dc, accent), HEADER + ROW * 2 + FOOTER);
            keys.model.accept(0);
            assert_eq!(keys.draw(board.dc, accent), FOOTER);
        }
    }
}
