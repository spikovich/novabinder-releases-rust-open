use super::*;

// Keep the panel WS_EX_NOACTIVATE. Only explicit mouse clicks edit a parameter;
// ordinary keyboard input still belongs to the game.
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Select(isize),
    Add(char),
    Backspace,
    Clear,
    Paste,
    Chat,
    Draft,
    Run,
    Cancel,
}

const HEIGHT: i32 = 34;
struct Control {
    x: i32,
    y: i32,
    w: i32,
    text: &'static str,
    action: Action,
}

fn controls(f: &Prompt, run: Option<&'static str>, draft: bool) -> Vec<Control> {
    use Action::*;
    let mut list = Vec::new();
    let mut add = |x, y, w, text, action| {
        list.push(Control {
            x,
            y,
            w,
            text,
            action,
        })
    };
    if f.fields() > 0 {
        add(12, 88, 38, "‹", Select(-1));
        add(460, 88, 38, "›", Select(1));
        for (i, digit) in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"]
            .iter()
            .enumerate()
        {
            add(
                12 + i as i32 * 49,
                130,
                45,
                digit,
                Add(digit.as_bytes()[0] as char),
            );
        }
        add(12, 170, 45, "−", Add('-'));
        add(61, 170, 45, ".", Add('.'));
        add(110, 170, 100, "Стереть", Backspace);
        add(215, 170, 110, "Очистить", Clear);
        add(330, 170, 168, "Из буфера", Paste);
    }
    if f.is_chat() {
        add(
            12,
            214,
            486,
            if f.chat_open {
                "Чат уже открыт: да"
            } else {
                "Чат уже открыт: нет"
            },
            Chat,
        );
    }
    add(12, 304, 125, "Отмена", Cancel);
    if let Some(text) = run {
        add(145, 304, 353, text, Run);
    } else if draft {
        add(145, 304, 353, "Дописать в чате  •  без Enter", Draft);
    }
    list
}

unsafe fn clipboard_line(hwnd: HWND) -> Option<String> {
    if OpenClipboard(hwnd) == 0 {
        return None;
    }
    let h = GetClipboardData(13); // CF_UNICODETEXT
    let mut line = None;
    if !h.is_null() {
        let len = (GlobalSize(h) / 2).min(8193);
        let data = GlobalLock(h).cast::<u16>();
        if !data.is_null() {
            let words = std::slice::from_raw_parts(data, len);
            if let Some(end) = words.iter().position(|&w| w == 0) {
                line = String::from_utf16(&words[..end]).ok();
            }
            GlobalUnlock(h);
        }
    }
    CloseClipboard();
    line.filter(|s| !s.trim().is_empty() && !s.chars().any(char::is_control) && s.len() <= 8192)
}

impl Panel {
    fn form_controls(&self, f: &Prompt) -> Vec<Control> {
        let run = f.plan(&self.p, &self.s).ok().map(|ops| {
            if !f.is_chat() {
                "Выполнить"
            } else if ops.contains(&Op::Enter) {
                "Отправить  •  Enter"
            } else {
                "Вставить  •  без Enter"
            }
        });
        controls(f, run, run.is_none() && f.draft(&self.p, &self.s).is_some())
    }

    pub(super) unsafe fn prompt_click(&mut self, x: i32, y: i32) {
        let Some(mut f) = self.prompt.take() else {
            return;
        };
        if !self.target.as_ref().is_some_and(|t| t.active()) || !self.s.enabled {
            return;
        }
        let hit = self
            .form_controls(&f)
            .into_iter()
            .find(|c| (c.x..c.x + c.w).contains(&x) && (c.y..c.y + HEIGHT).contains(&y));
        self.until = 0;
        if let Some(c) = hit {
            match c.action {
                Action::Select(step) => f.select(step),
                Action::Add(ch) => {
                    if f.value().len() < 8192 {
                        f.value().push(ch);
                    }
                }
                Action::Backspace => {
                    f.value().pop();
                }
                Action::Clear => f.value().clear(),
                Action::Paste => match clipboard_line(self.h) {
                    Some(line) => *f.value() = line,
                    None => self.flash("В буфере нужна одна строка текста"),
                },
                Action::Chat => f.chat_open = !f.chat_open,
                Action::Cancel => return,
                Action::Run | Action::Draft => {
                    let plan = if c.action == Action::Draft {
                        f.draft(&self.p, &self.s)
                    } else {
                        f.plan(&self.p, &self.s).ok()
                    };
                    if let Some(ops) = plan {
                        self.start_button(f.button, ops);
                        return;
                    }
                }
            }
        }
        self.prompt = Some(f);
    }

    pub(super) unsafe fn draw_prompt(&self, f: &Prompt, ac: u32) {
        let dc = self.board.dc;
        fill(dc, 4, 0, PANEL_W - 4, PANEL_H, DARK);
        let title = if f.button.hint.is_empty() {
            f.button.title.clone()
        } else {
            format!("{}   •   {}", f.button.title, f.button.hint)
        };
        label(dc, 12, 0, 486, 36, &title, ac, 17, true, LEFT);
        label(
            dc,
            12,
            39,
            486,
            45,
            &f.preview(&self.p),
            WHITE,
            16,
            false,
            DT_WORDBREAK,
        );
        if f.fields() != 0 {
            let field = f.current();
            let name = format!("{}/{}  {}", f.field + 1, f.fields(), field.label);
            label(dc, 57, 88, 200, HEIGHT, &name, GRAY, 15, false, LEFT);
            fill(dc, 260, 88, 194, HEIGHT, 0x0d131e);
            label(
                dc,
                268,
                88,
                178,
                HEIGHT,
                &field.value,
                WHITE,
                16,
                true,
                LEFT,
            );
        } else {
            label(
                dc,
                12,
                102,
                486,
                42,
                "Подтвердить выполнение?",
                WHITE,
                19,
                true,
                MID,
            );
        }
        for c in self.form_controls(f) {
            let main = matches!(c.action, Action::Run | Action::Draft);
            fill(dc, c.x, c.y, c.w, HEIGHT, if main { ac } else { 0x26374a });
            label(
                dc,
                c.x,
                c.y,
                c.w,
                HEIGHT,
                c.text,
                if main { DARK } else { WHITE },
                15,
                true,
                MID,
            );
        }
        let problem = f.plan(&self.p, &self.s).err();
        let hint = if self.until > 0 {
            &self.notice
        } else {
            problem
                .as_deref()
                .unwrap_or("Проверь данные перед выполнением. Esc — отмена.")
        };
        label(
            dc,
            12,
            252,
            486,
            44,
            hint,
            if problem.is_some() { 0xffc575 } else { GRAY },
            15,
            false,
            LEFT,
        );
    }
}
