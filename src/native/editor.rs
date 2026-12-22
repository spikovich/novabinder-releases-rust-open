//! A small window over the game for editing a button or a group name. Unlike the panel it
//! takes the keyboard, so text is typed here and does not reach the game.
use super::*;
use crate::edit::{self, Place};
use std::cell::Cell;

const SAVE: usize = 1; // IDOK, also sent by Enter
const CANCEL: usize = 2; // IDCANCEL, also sent by Escape
const REMOVE: usize = 3;
const EM_LIMITTEXT: u32 = 0xc5;
const W: i32 = 470;
thread_local! {
    static CHOICE: Cell<usize> = const { Cell::new(0) };
}

#[derive(Clone)]
pub(super) enum Subject {
    Button(Box<Button>, Place),
    Group(String, String),
}
pub(super) struct Editor {
    pub window: HWND,
    title: HWND,
    text: HWND,
    hotkey: HWND,
    note: HWND,
    font: HGDIOBJ,
    subject: Subject,
}
impl Drop for Editor {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.window);
            DeleteObject(self.font);
        }
    }
}
unsafe extern "system" fn editor_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // The high word is zero for button clicks, Enter and Escape; edit fields send others.
        WM_COMMAND => {
            if wp >> 16 == 0 && (SAVE..=REMOVE).contains(&wp) {
                CHOICE.set(wp)
            }
            0
        }
        WM_CLOSE => {
            CHOICE.set(CANCEL);
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
unsafe fn read(h: HWND) -> String {
    if h.is_null() {
        return String::new();
    }
    let mut v = vec![0u16; GetWindowTextLengthW(h).max(0) as usize + 1];
    let n = GetWindowTextW(h, v.as_mut_ptr(), v.len() as _).max(0) as usize;
    // Text pasted from several lines becomes one line, as in the game's reply field.
    String::from_utf16_lossy(&v[..n])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
impl Editor {
    pub unsafe fn register() -> bool {
        let name = wide("NovaRustEditor05");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(editor_proc);
        wc.hInstance = GetModuleHandleW(null());
        wc.lpszClassName = name.as_ptr();
        wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
        wc.hbrBackground = (COLOR_BTNFACE + 1) as usize as HBRUSH;
        RegisterClassW(&wc) != 0
    }
    pub unsafe fn open(subject: Subject, game: &Target, scale: f32) -> Option<Self> {
        let z = |v: i32| (v as f32 * scale) as i32;
        let (caption, title, text, hotkey, removable) = match &subject {
            Subject::Button(b, place) => (
                "Кнопка на панели",
                b.title.as_str(),
                (!matches!(b.kind.as_str(), "click" | "steps")).then_some(b.text.as_str()),
                Some(b.hotkey.as_str()),
                *place != Place::All,
            ),
            Subject::Group(_, title) => ("Группа", title.as_str(), None, None, false),
        };
        let height =
            100 + if text.is_some() { 122 } else { 0 } + if hotkey.is_some() { 32 } else { 0 };
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut r = RECT {
            left: 0,
            top: 0,
            right: z(W),
            bottom: z(height),
        };
        AdjustWindowRectEx(&mut r, style, 0, WS_EX_TOPMOST | WS_EX_TOOLWINDOW);
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let corner = absolute(game.window, (game.w - w) / 2, (game.h - h) / 2);
        let inst = GetModuleHandleW(null());
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            wide("NovaRustEditor05").as_ptr(),
            wide(caption).as_ptr(),
            style,
            corner.x,
            corner.y,
            w,
            h,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if window.is_null() {
            return None;
        }
        let face = wide("Segoe UI");
        let font = CreateFontW(-z(15), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let add = |class: &str, s: &str, style: u32, id: usize, x, y, w, h| {
            let border = if class == "EDIT" { WS_EX_CLIENTEDGE } else { 0 };
            let c = CreateWindowExW(
                border,
                wide(class).as_ptr(),
                wide(s).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                z(x),
                z(y),
                z(w),
                z(h),
                window,
                id as HMENU,
                inst,
                null(),
            );
            SendMessageW(c, WM_SETFONT, font as _, 1);
            c
        };
        let line = WS_TABSTOP | ES_AUTOHSCROLL as u32;
        add("STATIC", "Подпись", 0, 0, 12, 14, 80, 22);
        let title = add("EDIT", title, line, 10, 95, 10, W - 107, 26);
        SendMessageW(title, EM_LIMITTEXT, 60, 0);
        let mut y = 42;
        let text = text.map_or(null_mut(), |s| {
            add("STATIC", "Текст", 0, 0, 12, y + 4, 80, 22);
            let style = WS_TABSTOP | WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL) as u32;
            let c = add("EDIT", s, style, 11, 95, y, W - 107, 116);
            SendMessageW(c, EM_LIMITTEXT, 2000, 0);
            y += 122;
            c
        });
        let hotkey = hotkey.map_or(null_mut(), |s| {
            add("STATIC", "Клавиша", 0, 0, 12, y + 4, 80, 22);
            let c = add("EDIT", s, line, 12, 95, y, 150, 26);
            add("STATIC", "например Shift+1", 0, 0, 255, y + 4, 200, 22);
            y += 32;
            c
        });
        let note = add("STATIC", "", 0, 0, 12, y, W - 24, 22);
        y += 24;
        let button = |s, id, x, w, main| {
            let style = if main {
                BS_DEFPUSHBUTTON
            } else {
                BS_PUSHBUTTON
            };
            add("BUTTON", s, WS_TABSTOP | style as u32, id, x, y, w, 28)
        };
        button("Сохранить", SAVE, W - 122, 110, true);
        button("Отмена", CANCEL, W - 222, 94, false);
        if removable {
            button("Убрать отсюда", REMOVE, 12, 130, false);
        }
        CHOICE.set(0);
        let editor = Self {
            window,
            title,
            text,
            hotkey,
            note,
            font,
            subject,
        };
        ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        SetFocus(if text.is_null() { title } else { text });
        Some(editor)
    }
    /// Keyboard navigation, Enter and Escape. False if the message is not for this window.
    pub unsafe fn message(&self, m: &MSG) -> bool {
        if m.hwnd != self.window && IsChild(self.window, m.hwnd) == 0 {
            return false;
        }
        if IsDialogMessageW(self.window, m) == 0 {
            TranslateMessage(m);
            DispatchMessageW(m);
        }
        true
    }
}

impl Panel {
    pub(super) unsafe fn open_editor(&mut self, subject: Subject) {
        if let Some(e) = &self.editor {
            SetForegroundWindow(e.window);
            return;
        }
        if self.task.is_some() || !self.items.is_empty() {
            self.flash("Сначала дождись конца действия");
            return;
        }
        let Some(t) = self.target.filter(|t| t.active()) else {
            return;
        };
        self.editor = Editor::open(subject, &t, self.scale.max(1.));
        if self.editor.is_none() {
            self.flash("Не удалось открыть правку");
        }
    }
    /// The panel stays on screen while its editor has the keyboard.
    pub(super) unsafe fn editing_text(&self) -> bool {
        let front = GetForegroundWindow();
        self.editor.as_ref().is_some_and(|e| e.window == front)
    }
    pub(super) unsafe fn poll_editor(&mut self) {
        if self.editor.is_none() {
            return;
        }
        let choice = if self.target.is_none() || !self.s.enabled {
            CANCEL
        } else {
            CHOICE.replace(0)
        };
        if choice == 0 {
            return;
        }
        let e = self.editor.as_ref().unwrap();
        let mut subject = e.subject.clone();
        let profile = self.p.id.clone();
        match (&mut subject, choice) {
            (Subject::Button(b, place), SAVE) => {
                b.title = read(e.title);
                b.hotkey = read(e.hotkey);
                if !e.text.is_null() {
                    b.text = read(e.text)
                }
                if let Err(x) = edit::check(&self.p, &self.s.chat_key, b) {
                    SetWindowTextW(e.note, wide(&x).as_ptr());
                    MessageBeepLocal(0x30);
                    return;
                }
                edit::save(Arc::make_mut(&mut self.p), b, place);
                let event = Event::SaveButton(profile, b.clone(), place.clone());
                emit(&self.bus, event);
            }
            (Subject::Button(b, place), REMOVE) => {
                edit::take_off(Arc::make_mut(&mut self.p), &b.id, place);
                let event = Event::TakeOff(profile, b.id.clone(), place.clone());
                emit(&self.bus, event);
            }
            (Subject::Group(id, title), SAVE) => {
                *title = read(e.title);
                if title.is_empty() {
                    SetWindowTextW(e.note, wide("Нужно название группы").as_ptr());
                    return;
                }
                edit::name_group(Arc::make_mut(&mut self.p), id, title);
                self.group = self
                    .p
                    .quick
                    .groups
                    .iter()
                    .position(|g| g.id == *id)
                    .unwrap_or(0);
                self.tab = 6;
                let event = Event::NameGroup(profile, id.clone(), title.clone());
                emit(&self.bus, event);
            }
            _ => {}
        }
        self.close_editor();
        self.ctx.request_repaint();
    }
    pub(super) unsafe fn close_editor(&mut self) {
        let Some(e) = self.editor.take() else { return };
        let front = GetForegroundWindow() == e.window;
        // Give the game its focus back before the window disappears.
        if let Some(t) = self.target.filter(|_| front) {
            SetForegroundWindow(t.window);
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_reads_its_fields_back() {
        // The window is created but never shown, so nothing appears on the desktop.
        unsafe {
            let h = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                wide("Первая\r\n  вторая ").as_ptr(),
                WS_POPUP | ES_MULTILINE as u32,
                0,
                0,
                100,
                40,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!h.is_null());
            assert_eq!(read(h), "Первая вторая");
            DestroyWindow(h);
            assert_eq!(read(null_mut()), "");
        }
    }
}
