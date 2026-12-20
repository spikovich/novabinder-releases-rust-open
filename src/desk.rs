use crate::{
    bridge::*,
    engine,
    model::*,
    storage::{self, Import},
};
use egui::{self as e, Color32 as Col, RichText as R, Ui};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
pub const PAGES: [&str; 15] = [
    "Главная",
    "Ответы",
    "Действия",
    "Команды",
    "Наказания",
    "Панель",
    "Координаты",
    "Работа",
    "Вид",
    "Заметки",
    "Автовыдача",
    "Вход",
    "Статистика",
    "Журнал",
    "Профили",
];
/// Hash of the serialized state, streamed straight into the hasher: detects edits made on
/// any page without allocating a JSON copy of profiles, notes and the log on every input.
fn fingerprint(d: &Data) -> Option<u64> {
    use std::hash::Hasher;
    struct H(std::collections::hash_map::DefaultHasher);
    impl std::io::Write for H {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.write(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let mut h = H(Default::default());
    serde_json::to_writer(&mut h, d).ok()?;
    Some(h.0.finish())
}
pub struct Desk {
    already_open: bool,
    numbers: bool,
    pub browser: Option<String>,
    pub browser_rect: Option<e::Rect>,
    pub d: Data,
    pub bus: Link,
    pub page: usize,
    sel: usize,
    pub query: String,
    filter: String,
    notice: String,
    prompt: Option<Button>,
    id: String,
    point: String,
    group: usize,
    note: usize,
    path: String,
    code: String,
    confirm: String,
    dirty: bool,
    changed: Instant,
    dir: PathBuf,
    web_wait: bool,
    loaded: Option<Import>,
    preview: String,
    mode: usize,
    find: bool,
}
fn copy(ui: &Ui, s: &str) {
    ui.ctx().copy_text(s.to_string())
}
fn text(ui: &mut Ui, label: &str, s: &mut String) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(e::TextEdit::singleline(s).desired_width(295.));
    });
}
fn pick(ui: &mut Ui, key: &mut String, items: &[(&str, &str)]) {
    e::ComboBox::from_id_salt(ui.next_auto_id())
        .selected_text(
            items
                .iter()
                .find(|i| i.0 == key)
                .map(|i| i.1)
                .unwrap_or(key),
        )
        .show_ui(ui, |ui| {
            for (k, v) in items {
                ui.selectable_value(key, k.to_string(), *v);
            }
        });
}
fn checkbtn(ui: &mut Ui, label: &str) -> bool {
    ui.add(
        e::Button::new(R::new(label).strong().color(Col::from_rgb(10, 24, 30)))
            .fill(ui.visuals().selection.bg_fill)
            .min_size(e::vec2(88., 30.)),
    )
    .clicked()
}
fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    e::Frame::group(ui.style())
        .fill(Col::from_rgb(26, 33, 48))
        .inner_margin(14)
        .corner_radius(10)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        });
    ui.add_space(10.);
}
fn steps(ui: &mut Ui, v: &mut Vec<Step>, points: &[(String, String)]) {
    let mut remove = None;
    let mut up = None;
    for (i, x) in v.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label((i + 1).to_string());
                pick(
                    ui,
                    &mut x.r#type,
                    &[
                        ("click", "Клик"),
                        ("move", "Курсор"),
                        ("wait", "Задержка"),
                        ("key", "Клавиша"),
                        ("paste", "Вставка"),
                        ("type", "Печать"),
                        ("pixel", "Ждать цвет"),
                    ],
                );
                if matches!(x.r#type.as_str(), "click" | "move" | "pixel") {
                    point(ui, &mut x.point, points)
                }
                if x.r#type == "key" {
                    ui.text_edit_singleline(&mut x.key);
                }
                if matches!(x.r#type.as_str(), "wait" | "pixel") {
                    ui.add(e::DragValue::new(&mut x.ms).range(0..=60000).suffix(" мс"));
                }
                if matches!(x.r#type.as_str(), "paste" | "type" | "pixel") {
                    ui.add(e::TextEdit::singleline(&mut x.text).hint_text("Текст или #RRGGBB"));
                }
                if i > 0 && ui.button("Выше").clicked() {
                    up = Some(i)
                }
                if ui.button("×").clicked() {
                    remove = Some(i)
                }
            });
        });
    }
    if let Some(i) = remove {
        v.remove(i);
    }
    if let Some(i) = up {
        v.swap(i, i - 1)
    }
    if ui.button("+ Шаг").clicked() {
        v.push(Default::default())
    }
}
fn point(ui: &mut Ui, key: &mut String, items: &[(String, String)]) {
    let refs: Vec<_> = items
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    pick(ui, key, &refs)
}
fn section(b: &Button) -> usize {
    match b.kind.as_str() {
        "reply" => 1,
        "command" => 3,
        "punish" => 4,
        _ => 2,
    }
}
fn search(b: &Button, q: &str) -> bool {
    q.is_empty()
        || [&b.title, &b.text, &b.group, &b.abbr, &b.hint, &b.hotkey]
            .iter()
            .any(|x| x.to_lowercase().contains(&q.to_lowercase()))
}
fn accent(n: usize) -> Col {
    let [r, g, b] = [
        [99, 219, 191],
        [139, 182, 255],
        [246, 187, 94],
        [199, 160, 255],
        [249, 148, 167],
        [181, 224, 112],
    ][n % 6];
    Col::from_rgb(r, g, b)
}
impl Desk {
    pub fn new(mut d: Data, dir: PathBuf) -> Self {
        d.settings.send = false;
        let bus = Bus::start(&d);
        Self {
            already_open: false,
            numbers: false,
            browser: None,
            browser_rect: None,
            d,
            bus,
            page: 0,
            sel: 0,
            query: String::new(),
            filter: String::new(),
            notice: "Готово. Для поиска нажми Ctrl + K".into(),
            prompt: None,
            id: String::new(),
            point: String::new(),
            group: 0,
            note: 0,
            path: String::new(),
            code: String::new(),
            confirm: String::new(),
            dirty: false,
            changed: Instant::now(),
            dir,
            web_wait: false,
            loaded: None,
            preview: String::new(),
            mode: 0,
            find: false,
        }
    }
    pub fn save(&mut self) {
        match storage::save(&self.dir, &self.d) {
            Ok(_) => {
                self.sync();
                self.dirty = false;
                self.notice = "Сохранено".into()
            }
            Err(x) => self.notice = format!("Ошибка сохранения • {x}"),
        }
    }
    fn sync(&self) {
        self.bus.lock().unwrap().update(&self.d)
    }
    fn mark(&mut self) {
        self.dirty = true;
        self.changed = Instant::now();
    }
    fn req(&self, r: Request) {
        self.bus.lock().unwrap().req.push(r)
    }
    fn goto(&mut self, i: usize) {
        self.browser = None;
        self.page = i;
        self.filter.clear();
        self.confirm.clear();
        self.sel = 0;
        self.preview.clear()
    }
    fn stage(&mut self, r: Result<Import, String>) {
        match r {
            Ok(x) => self.loaded = Some(x),
            Err(x) => self.notice = x,
        }
    }
    pub fn events(&mut self, ctx: &e::Context) {
        let events = std::mem::take(&mut self.bus.lock().unwrap().events);
        for ev in events {
            match ev {
                Event::Dock(x, y) => {
                    self.d.settings.panel_x = x;
                    self.d.settings.panel_y = y;
                    self.mark()
                }
                Event::Number(n) => {
                    self.id = n;
                    self.numbers = true;
                    ctx.send_viewport_cmd(e::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(e::ViewportCommand::Focus);
                }
                Event::Enabled(v) => {
                    self.d.settings.enabled = v;
                    self.mark()
                }
                Event::Show(i) => {
                    if i == 99 {
                        self.find = true;
                        self.query.clear()
                    } else {
                        self.goto(i)
                    }
                    ctx.send_viewport_cmd(e::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(e::ViewportCommand::Focus);
                }
                Event::Edit(id, num, chat_open) => {
                    self.prompt = self
                        .d
                        .p()
                        .get(&id)
                        .cloned()
                        .map(|b| crate::prompt::Prompt::new(b, &num, chat_open).button);
                    self.id = num;
                    self.already_open = chat_open;
                    self.preview.clear();
                    ctx.send_viewport_cmd(e::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(e::ViewportCommand::Focus);
                }
                Event::Log(t) => {
                    self.notice = t.clone();
                    self.d.record(&t);
                    self.mark()
                }
                Event::Point(key, p) => {
                    self.d.pm().points.insert(key, p);
                    self.notice = "Координата записана".into();
                    self.mark();
                    self.sync()
                }
                Event::Active(s) => {
                    self.d.day().seconds += s;
                    self.mark()
                }
                Event::Count(n) => {
                    let day = self.d.day();
                    day.replies = (day.replies + n).max(0);
                    self.mark();
                    self.sync()
                }
                Event::Done(t, ok, count) => {
                    let day = self.d.day();
                    if ok {
                        day.actions += 1;
                        if count {
                            day.replies += 1
                        }
                    } else {
                        day.errors += 1
                    }
                    self.d.record(&t);
                    self.notice = t;
                    self.mark();
                    self.bus.lock().unwrap().count = self.d.day().replies;
                }
                Event::Sent(line) => {
                    let mut removed = false;
                    self.d.queue = engine::queue(&self.d.queue)
                        .into_iter()
                        .filter(|l| {
                            if !removed && l.trim() == line {
                                removed = true;
                                false
                            } else {
                                true
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("\n");
                    self.mark();
                    self.sync();
                }
                Event::ReplyMode(b) => {
                    self.d.settings.send = b;
                    self.mark()
                }
                Event::Web(url, t) => {
                    self.web_wait = false;
                    match t {
                        Ok(body) => {
                            self.d.notes.push(Note {
                                title: format!("Страница {}", self.d.notes.len() + 1),
                                url,
                                body,
                                ..Default::default()
                            });
                            self.note = self.d.notes.len() - 1;
                            self.mark()
                        }
                        Err(x) => self.notice = x,
                    }
                }
            }
        }
    }
    pub fn frame(&mut self, ctx: &e::Context) {
        self.events(ctx);
        self.browser_rect = None;
        ctx.request_repaint_after(Duration::from_millis(300));
        let ac = accent(self.d.settings.theme);
        let mut v = e::Visuals::dark();
        v.panel_fill = Col::from_rgb(17, 23, 35);
        v.window_fill = Col::from_rgb(23, 31, 45);
        v.selection.bg_fill = ac;
        v.selection.stroke = e::Stroke::new(1.0_f32, Col::from_rgb(8, 22, 32));
        v.hyperlink_color = ac;
        v.widgets.inactive.bg_fill = Col::from_rgb(42, 53, 73);
        v.widgets.inactive.weak_bg_fill = Col::from_rgb(38, 51, 70);
        v.widgets.hovered.weak_bg_fill = Col::from_rgb(52, 71, 91);
        v.widgets.hovered.bg_fill = Col::from_rgb(57, 75, 97);
        v.override_text_color = Some(Col::from_rgb(222, 231, 247));
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.button_padding = e::vec2(10., 6.);
            s.spacing.item_spacing = e::vec2(8., 7.);
            s.spacing.interact_size.y = 26.;
        });
        if ctx.input_mut(|i| i.consume_key(e::Modifiers::CTRL, e::Key::K)) {
            self.find = true;
            self.query.clear()
        }
        if ctx.input_mut(|i| i.consume_key(e::Modifiers::CTRL, e::Key::S)) {
            self.save()
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.stage(storage::import(&path));
        }
        let changed = self.dirty;
        let prev = if ctx.input(|i| {
            i.events
                .iter()
                .any(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_)))
                || i.pointer.any_down()
        }) {
            fingerprint(&self.d)
        } else {
            None
        };
        e::SidePanel::left("nav")
            .exact_width(197.)
            .resizable(false)
            .frame(
                e::Frame::new()
                    .fill(Col::from_rgb(12, 17, 26))
                    .inner_margin(12),
            )
            .show(ctx, |ui| {
                ui.add_space(6.);
                ui.label(R::new("NOVA   /   RUST").color(ac).strong().size(21.));
                ui.small("ДЛЯ АДМИНИСТРАТОРОВ    0.5");
                ui.add_space(12.);
                if ui
                    .add_sized([169., 30.], e::Button::new("Поиск         Ctrl + K"))
                    .clicked()
                {
                    self.find = true;
                }
                e::ScrollArea::vertical().id_salt("navlist").show(ui, |ui| {
                    for (i, t) in PAGES.iter().enumerate() {
                        if [1, 5, 9, 12].contains(&i) {
                            ui.separator();
                        }
                        let active = self.page == i;
                        let b =
                            e::Button::new(R::new(format!("{:02}    {t}", i + 1)).size(15.).color(
                                if active {
                                    ac
                                } else {
                                    Col::from_rgb(184, 197, 219)
                                },
                            ))
                            .fill(if active {
                                Col::from_rgb(34, 52, 66)
                            } else {
                                Col::TRANSPARENT
                            })
                            .corner_radius(6.);
                        if ui.add_sized([169., 29.], b).clicked() {
                            self.goto(i)
                        }
                    }
                });
            });
        e::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(
                    ac,
                    if self.dirty {
                        "• Изменено"
                    } else {
                        "• Nova Rust"
                    },
                );
                ui.label(&self.notice);
            });
        });
        e::TopBottomPanel::top("head")
            .frame(
                e::Frame::new()
                    .inner_margin(14)
                    .fill(Col::from_rgb(19, 26, 40)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.heading(R::new(PAGES[self.page]).size(25.));
                    ui.with_layout(e::Layout::right_to_left(e::Align::Center), |ui| {
                        if checkbtn(ui, "Сохранить") {
                            self.save()
                        }
                        if ui.button("Отменить правки").clicked() {
                            if let Ok(mut d) = storage::load(&self.dir) {
                                d.settings.send = false;
                                self.d = d;
                                self.dirty = false;
                                self.sync();
                                self.goto(0);
                            }
                        }
                        if ui.button(&self.d.p().name).clicked() {
                            self.goto(14)
                        }
                    });
                });
            });
        e::CentralPanel::default()
            .frame(
                e::Frame::new()
                    .inner_margin(20)
                    .fill(Col::from_rgb(17, 23, 35)),
            )
            .show(ctx, |ui| {
                e::ScrollArea::vertical().id_salt(self.page).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match self.page {
                        0 => self.dashboard(ui),
                        1..=4 => self.library(ui),
                        5 => self.layout(ui),
                        6 => self.coords(ui),
                        7 => self.work(ui),
                        8 => self.look(ui),
                        9 => self.notes(ui),
                        10 => self.issues(ui),
                        11 => self.login(ui),
                        12 => self.stats(ui),
                        13 => self.journal(ui),
                        _ => self.profile(ui),
                    }
                });
            });
        self.modals(ctx);
        if prev.is_some_and(|p| fingerprint(&self.d) != Some(p)) {
            self.mark()
        }
        if changed && self.dirty && self.changed.elapsed() > Duration::from_millis(1100) {
            self.save();
            self.changed = Instant::now();
        }
    }
    fn dashboard(&mut self, ui: &mut Ui) {
        let day = self.d.day().clone();
        let counts: Vec<usize> = (1..5)
            .map(|k| {
                self.d
                    .p()
                    .buttons
                    .iter()
                    .filter(|x| section(x) == k)
                    .count()
            })
            .collect();
        let bus = self.bus.lock().unwrap();
        let st = bus.status.clone();
        let timer = bus.timer.clone();
        let id = bus.id.clone();
        drop(bus);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Текущая смена");
                ui.label(chrono::Local::now().format("%d.%m.%Y").to_string());
            });
            ui.columns(4, |c| {
                for (i, (name, n)) in [
                    ("Ответов", day.replies.to_string()),
                    ("Действий", day.actions.to_string()),
                    ("В игре", format!("{} мин", day.seconds / 60)),
                    ("Ошибок", day.errors.to_string()),
                ]
                .iter()
                .enumerate()
                {
                    c[i].label(R::new(n).size(28.).color(accent(self.d.settings.theme)));
                    c[i].small(*name);
                }
            });
            ui.label(format!(
                "Дневная цель   {} / {}",
                day.replies, self.d.settings.goal
            ));
            ui.add(
                e::ProgressBar::new(day.replies as f32 / self.d.settings.goal.max(1) as f32)
                    .desired_width(ui.available_width())
                    .desired_height(7.),
            );
        });
        card(ui, |ui| {
            ui.heading("Связь с игрой");
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut self.d.settings.enabled, "Биндер включён")
                    .changed()
                {
                    self.sync();
                }
                if self.d.settings.enabled {
                    ui.colored_label(accent(self.d.settings.theme), &st);
                } else {
                    ui.colored_label(Col::YELLOW, "Панель и действия отключены");
                }
            });
            if !id.is_empty() {
                ui.label(format!("ID из заголовка   {id}"));
            }
            ui.label("Переключись в GTA V в оконном режиме без рамки. F7 открывает панель даже без репорта. Ctrl + F7 возвращает настройки.");
            ui.label("Для распознавания репорта наведи курсор на жёлтую часть кнопки «Закрыть обращение» и нажми Ctrl + Alt + F8 без клика.");
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled_ui(self.d.settings.enabled, |ui| {
                        checkbtn(ui, "Показать панель в игре")
                    })
                    .inner
                {
                    self.req(Request::ResetPos);
                    self.notice =
                        "Переключись в игру. Панель появится в левом верхнем углу.".into();
                }
                if ui.button("Координаты").clicked() {
                    self.goto(6)
                }
                if ui.button("Настроить панель").clicked() {
                    self.goto(5)
                }
            });
            ui.checkbox(
                &mut self.d.settings.send,
                "Отправлять текст через Enter после вставки",
            );
            ui.checkbox(
                &mut self.d.settings.auto_click,
                "Ставить курсор в поле ответа по координатам",
            );
            if self.d.settings.send && !self.d.settings.auto_click {
                ui.colored_label(
                    Col::YELLOW,
                    "Без клика в поле проверка вставки выключена: Enter уйдёт без проверки, что текст попал в поле ответа.",
                );
            }
            ui.small("До включения отправки проверь координаты и шаблоны. Явные клики и шаги макроса выполняются независимо от Enter.");
        });
        ui.columns(4, |c| {
            for i in 0..4 {
                if c[i]
                    .add_sized(
                        [c[i].available_width(), 50.],
                        e::Button::new(format!("{}    {}", PAGES[i + 1], counts[i])),
                    )
                    .clicked()
                {
                    self.goto(i + 1)
                }
            }
        });
        ui.add_space(12.);
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.heading(if timer.is_empty() {
                    "Таймер".into()
                } else {
                    timer
                });
                if ui.button("Старт / пауза").clicked() {
                    self.sync();
                    self.req(Request::Timer)
                }
                if ui.button("Сброс").clicked() {
                    self.req(Request::Reset)
                }
                if ui.button("Настроить").clicked() {
                    self.goto(8)
                }
            });
        });
        ui.heading("Последние события");
        for x in self.d.log.iter().take(5) {
            ui.label(x);
        }
    }
    fn library(&mut self, ui: &mut Ui) {
        let page = self.page;
        ui.horizontal_wrapped(|ui| {
            ui.add(
                e::TextEdit::singleline(&mut self.filter)
                    .hint_text("Фильтр по названию, тексту или клавише")
                    .desired_width(330.),
            );
            if checkbtn(ui, "+ Создать") {
                let kind = ["", "reply", "steps", "command", "punish"][page];
                let b = Button {
                    kind: kind.into(),
                    ..Default::default()
                };
                self.d.pm().buttons.insert(0, b);
                self.filter.clear();
                self.sel = 0;
            }
            if ui.button("Копия").clicked() {
                if let Some(mut b) = self
                    .d
                    .p()
                    .buttons
                    .get(self.sel)
                    .filter(|b| section(b) == page)
                    .cloned()
                {
                    b.id = uid();
                    b.title.push_str(" · копия");
                    b.hotkey.clear();
                    self.d.pm().buttons.insert(0, b);
                    self.sel = 0;
                    self.filter.clear();
                }
            }
        });
        let ids: Vec<usize> = self
            .d
            .p()
            .buttons
            .iter()
            .enumerate()
            .filter(|(_, b)| section(b) == page && search(b, &self.filter))
            .map(|(i, _)| i)
            .collect();
        if ids.is_empty() {
            ui.label("Нет совпадений. Создай кнопку или очисти фильтр.");
            return;
        }
        if !ids.contains(&self.sel) {
            self.sel = ids[0]
        }
        let points = self.points();
        let actions: Vec<Button> = self
            .d
            .p()
            .buttons
            .iter()
            .filter(|b| b.kind == "click")
            .cloned()
            .collect();
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                e::vec2(217., 530.),
                e::Layout::top_down(e::Align::Min),
                |ui| {
                    ui.set_width(217.);
                    ui.label(format!("В списке   {}", ids.len()));
                    e::ScrollArea::vertical()
                        .id_salt("lib")
                        .max_height(535.)
                        .show(ui, |ui| {
                            for i in ids {
                                let b = &self.d.p().buttons[i];
                                let title = if b.hotkey.is_empty() {
                                    b.title.clone()
                                } else {
                                    format!("{}  ·  {}", b.title, b.hotkey)
                                };
                                if ui
                                    .add_sized(
                                        [205., 32.],
                                        e::Button::new(R::new(title).color(if i == self.sel {
                                            accent(self.d.settings.theme)
                                        } else {
                                            Col::LIGHT_GRAY
                                        }))
                                        .fill(
                                            if i == self.sel {
                                                Col::from_rgb(44, 61, 83)
                                            } else {
                                                Col::TRANSPARENT
                                            },
                                        ),
                                    )
                                    .on_hover_text(format!("{}   {}", b.group, b.hint))
                                    .clicked()
                                {
                                    self.sel = i;
                                    self.preview.clear();
                                    self.confirm.clear();
                                }
                            }
                        });
                },
            );
            ui.separator();
            ui.vertical(|ui| {
                let index = self.sel;
                let p = self.d.pm();
                let b = &mut p.buttons[index];
                let bid = b.id.clone();
                text(ui, "Название", &mut b.title);
                text(ui, "Группа", &mut b.group);
                text(ui, "Клавиши", &mut b.hotkey);
                if !b.hotkey.is_empty() && parse_key(&b.hotkey).is_none() {
                    ui.colored_label(Col::YELLOW, "Неверная комбинация");
                }
                text(ui, "Сокращение", &mut b.abbr);
                text(ui, "Цвет #RRGGBB", &mut b.color);
                text(ui, "Подсказка", &mut b.hint);
                if page == 2 {
                    pick(
                        ui,
                        &mut b.kind,
                        &[
                            ("click", "Клик"),
                            ("steps", "Последовательность"),
                            ("chat", "Текст в чат"),
                        ],
                    );
                }
                if b.kind == "click" {
                    point(ui, &mut b.point, &points)
                } else if b.kind == "steps" {
                    steps(ui, &mut b.steps, &points)
                } else {
                    ui.label(if page >= 3 {
                        "Команда"
                    } else {
                        "Текст • {админ}  {время}  {дата}  {id}"
                    });
                    ui.add(
                        e::TextEdit::multiline(&mut b.text)
                            .desired_rows(if page >= 3 { 1 } else { 3 })
                            .desired_width(f32::INFINITY),
                    );
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut b.send, "Enter");
                        if page == 1 {
                            ui.checkbox(&mut b.count, "В статистику");
                        }
                    });
                }
                if page >= 3 {
                    if page == 4 {
                        ui.horizontal_wrapped(|ui| {
                            for t in ["jail", "mute", "rmute", "kick", "warn"] {
                                if ui.button(t).clicked() {
                                    let z = Profile::standard();
                                    if let Some(tmp) = z.get(&format!("p_{t}")) {
                                        b.text = tmp.text.clone();
                                        b.params = tmp.params.clone();
                                    }
                                }
                            }
                        });
                    }
                    ui.strong("Параметры");
                    let mut del = None;
                    for (i, par) in b.params.iter_mut().enumerate() {
                        ui.push_id(i, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.add(e::TextEdit::singleline(&mut par.label).desired_width(115.));
                                pick(
                                    ui,
                                    &mut par.kind,
                                    &[("id", "ID"), ("number", "Число"), ("text", "Текст")],
                                );
                                ui.add(
                                    e::TextEdit::singleline(&mut par.value)
                                        .desired_width(110.)
                                        .hint_text("Значение"),
                                );
                                ui.checkbox(&mut par.ask, "Спросить");
                                if ui.button("×").clicked() {
                                    del = Some(i)
                                }
                            });
                        });
                    }
                    if let Some(i) = del {
                        b.params.remove(i);
                    }
                    if ui.button("+ Параметр").clicked() {
                        let k = (0..100)
                            .find(|j| !b.params.iter().any(|a| a.key == format!("p{j}")))
                            .unwrap_or(100);
                        b.params.push(Param {
                            key: format!("p{k}"),
                            ..Default::default()
                        })
                    }
                    ui.collapsing("Цепочка команд", |ui| {
                        ui.add(
                            e::DragValue::new(&mut b.chain_ms)
                                .suffix(" мс между командами")
                                .range(100..=60000),
                        );
                        let mut del = None;
                        for (i, x) in b.chain.iter_mut().enumerate() {
                            ui.push_id(("chain", i), |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.text_edit_singleline(&mut x.text);
                                    if ui.button("×").clicked() {
                                        del = Some(i)
                                    }
                                });
                                for a in &b.params {
                                    let mut sel = x.keys.contains(&a.key);
                                    if ui.checkbox(&mut sel, &a.label).changed() {
                                        toggle(&mut x.keys, &a.key)
                                    }
                                }
                            });
                        }
                        if let Some(i) = del {
                            b.chain.remove(i);
                        }
                        if ui.button("+ Команда").clicked() {
                            b.chain.push(Default::default())
                        }
                    });
                    if let Ok(lines) = engine::compose(b, true) {
                        ui.monospace(lines.join("\n"));
                    }
                }
                ui.collapsing(
                    format!("После действия   {}", b.after.len()),
                    |ui| {
                        ui.add(
                            e::DragValue::new(&mut b.after_ms)
                                .range(0..=60000)
                                .suffix(" мс"),
                        );
                        let mut del = None;
                        for (i, x) in b.after.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(&x.title);
                                if ui.button("Убрать").clicked() {
                                    del = Some(i)
                                }
                            });
                        }
                        if let Some(i) = del {
                            b.after.remove(i);
                        }
                        ui.horizontal_wrapped(|ui| {
                            for x in &actions {
                                if ui.button(format!("+ {}", x.title)).clicked() {
                                    let mut x = x.clone();
                                    x.after.clear();
                                    b.after.push(x)
                                }
                            }
                        });
                    },
                );
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    for (name, v) in [
                        ("У репорта", &mut p.help_layout.bar),
                        ("У чата", &mut p.layout.bar),
                        ("Кольцо", &mut p.ring.buttons),
                    ] {
                        let mut on = v.contains(&bid);
                        if ui.checkbox(&mut on, name).changed() {
                            toggle(v, &bid)
                        }
                    }
                });
                let b = p.buttons[index].clone();
                ui.horizontal_wrapped(|ui| {
                    if checkbtn(ui, "Проверить") {
                        self.id = self.bus.lock().unwrap().id.clone();
                        self.preview.clear();
                        self.prompt = Some(b.clone())
                    }
                    if ui.button("Копировать текст").clicked() {
                        copy(ui, &engine::render(&b.text, self.d.p(), &self.id))
                    }
                    if ui
                        .button(if self.confirm == bid {
                            "Удалить точно?"
                        } else {
                            "Удалить"
                        })
                        .clicked()
                    {
                        if self.confirm == bid {
                            self.d.pm().remove(&bid);
                            self.confirm.clear()
                        } else {
                            self.confirm = bid
                        }
                    }
                });
            });
        });
    }
    fn points(&self) -> Vec<(String, String)> {
        self.d
            .p()
            .points
            .iter()
            .map(|(k, v)| (k.clone(), v.name.clone()))
            .collect()
    }
    fn layout(&mut self, ui: &mut Ui) {
        let p = self.d.pm();
        card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Показывать");
                pick(
                    ui,
                    &mut p.quick.show,
                    &[
                        ("reports", "В обращениях"),
                        ("always", "Всегда в игре"),
                        ("hotkey", "По клавише"),
                        ("panel", "С панелью"),
                    ],
                );
                ui.add(e::Slider::new(&mut p.quick.columns, 1..=4).text("колонок"));
            });
            ui.add(e::Slider::new(&mut p.quick.opacity, 30..=100).text("Непрозрачность, %"));
        });
        ui.horizontal_wrapped(|ui| {
            for (i, t) in ["Репорт", "Игровой чат", "Кольцо", "Группы"]
                .iter()
                .enumerate()
            {
                ui.selectable_value(&mut self.mode, i, *t);
            }
        });
        if self.mode == 3 {
            ui.horizontal_wrapped(|ui| {
                for (i, g) in p.quick.groups.iter().enumerate() {
                    ui.selectable_value(&mut self.group, i, &g.title);
                }
                if ui.button("+ Группа").clicked() {
                    self.group = p.quick.groups.len();
                    p.quick.groups.push(Default::default());
                }
            });
            if p.quick.groups.is_empty() {
                return;
            }
            self.group = self.group.min(p.quick.groups.len() - 1);
            let g = &mut p.quick.groups[self.group];
            text(ui, "Название", &mut g.title);
            if ui.button("Удалить группу").clicked() {
                p.quick.groups.remove(self.group);
                return;
            }
        }
        let v = match self.mode {
            0 => &mut p.help_layout.bar,
            1 => &mut p.layout.bar,
            2 => &mut p.ring.buttons,
            _ => &mut p.quick.groups[self.group].buttons,
        };
        ui.label("Клик по кнопке ниже убирает её с доски. Кнопка < сдвигает элемент влево.");
        let mut take = None;
        let mut shift = None;
        ui.horizontal_wrapped(|ui| {
            for (i, id) in v.iter().enumerate() {
                if let Some(b) = p.buttons.iter().find(|x| &x.id == id) {
                    if ui.button(&b.title).clicked() {
                        take = Some(i)
                    }
                    if i > 0
                        && ui
                            .small_button("<")
                            .on_hover_text("Сдвинуть предыдущую кнопку влево")
                            .clicked()
                    {
                        shift = Some(i)
                    }
                }
            }
        });
        if let Some(i) = take {
            v.remove(i);
        }
        if let Some(i) = shift {
            v.swap(i - 1, i)
        }
        if self.mode == 2 && v.len() > 8 {
            ui.label("В кольце видны первые 8 кнопок.");
        }
        ui.separator();
        text(ui, "Добавить", &mut self.filter);
        ui.horizontal_wrapped(|ui| {
            for b in &p.buttons {
                if !v.contains(&b.id)
                    && search(b, &self.filter)
                    && ui.button(&b.title).on_hover_text(&b.hint).clicked()
                {
                    v.push(b.id.clone())
                }
            }
        });
    }
    fn coords(&mut self, ui: &mut Ui) {
        ui.label("Выбери «Снять», вернись в игру, наведи курсор и нажми F8. Координаты хранятся относительно окна. Центр заголовка нужен для OCR.");
        let mut arm = None;
        e::Grid::new("points")
            .striped(true)
            .num_columns(5)
            .show(ui, |ui| {
                for (k, p) in &mut self.d.pm().points {
                    ui.label(&p.name);
                    let cx = ui.add(e::DragValue::new(&mut p.x).speed(0.001).range(0.0..=1.0));
                    let cy = ui.add(e::DragValue::new(&mut p.y).speed(0.001).range(0.0..=1.0));
                    if cx.changed() || cy.changed() {
                        p.source = "manual".into();
                        p.ready = true
                    }
                    ui.checkbox(&mut p.ready, "Готово");
                    if ui.button("Снять").clicked() {
                        arm = Some(k.clone())
                    }
                    ui.end_row();
                }
            });
        if let Some(k) = arm {
            self.sync();
            self.req(Request::Pick(k));
            self.notice = "Наведи мышь в игре и нажми F8".into()
        }
        text(ui, "Своя точка", &mut self.point);
        if ui.button("+ Создать точку").clicked() && !self.point.trim().is_empty() {
            self.d.pm().points.insert(
                uid(),
                Point {
                    name: std::mem::take(&mut self.point),
                    ..Default::default()
                },
            );
        }
        ui.checkbox(
            &mut self.d.pm().behavior.auto_points,
            "Пересчитывать автоматические точки по размеру окна",
        );
        if ui.button("Вернуть стандартные координаты").clicked() {
            self.d.pm().points.extend(positions(1920, 1080))
        }
    }
    fn work(&mut self, ui: &mut Ui) {
        let s = &mut self.d.settings;
        card(ui, |ui| {
            ui.checkbox(&mut s.enabled, "Биндер включён");
            ui.checkbox(
                &mut s.send,
                "Отправлять Enter • после перезапуска выключено",
            );
            ui.checkbox(&mut s.auto_click, "Кликать в поле ответа");
            if s.send && !s.auto_click {
                ui.colored_label(
                    Col::YELLOW,
                    "Без клика в поле проверка вставки выключена: Enter уйдёт без проверки, что текст попал в поле ответа.",
                );
            }
            ui.checkbox(&mut s.confirm, "Запрашивать подтверждение команд");
            text(ui, "Клавиша чата", &mut s.chat_key);
            ui.checkbox(
                &mut s.autocomplete,
                "Подсказывать команды после / в игровом чате",
            );
            if s.autocomplete {
                ui.small("Выбор — стрелками вверх и вниз или колесом. Tab или ЛКМ — дописать без отправки.");
            }
            ui.add(e::Slider::new(&mut s.chat_ms, 50..=1200).text("Открытие чата, мс"));
            ui.add(e::Slider::new(&mut s.hold, 0..=1800).text("Удержание панели, мс"));
        });
        let p = self.d.pm();
        card(ui, |ui| {
            text(ui, "Админ", &mut p.behavior.admin_name);
            text(ui, "Префикс", &mut p.behavior.reply_prefix);
            ui.checkbox(&mut p.behavior.prefix_all, "Добавлять ко всем ответам");
            ui.checkbox(
                &mut p.behavior.clear_field,
                "Очищать поле ответа после клика",
            );
            ui.checkbox(&mut p.behavior.return_cursor, "Возвращать курсор");
            ui.checkbox(
                &mut p.behavior.report_id,
                "Распознавать ID при открытии репорта (Windows OCR)",
            );
            pick(
                ui,
                &mut p.behavior.paste_method,
                &[("clipboard", "Буфер обмена"), ("typing", "Ввод по буквам")],
            );
            let t = &mut p.timing;
            for (k, v) in [
                ("До клика", &mut t.pre_click_ms),
                ("Удержание", &mut t.hold_ms),
                ("После клика", &mut t.after_click_ms),
                ("После вставки", &mut t.after_paste_ms),
                ("До Enter", &mut t.before_send_ms),
                ("На букву", &mut t.type_delay_ms),
            ] {
                ui.add(e::Slider::new(v, 0..=1200).text(format!("{k}, мс")));
            }
        });
        ui.heading("Горячие клавиши");
        ui.label("Ctrl + Alt + F8 — метка репорта. Ctrl + Alt + F6 — привязать активное окно вручную. Ctrl + Alt + F5 — снять жёлтую вкладку. Ctrl + Alt + I — обновить ID. Ctrl + Alt + M — меню по цифрам под курсором. Ctrl + Alt + Q — поиск.");
        for (k, name, _) in HOT {
            text(ui, name, p.hotkeys.entry(k.into()).or_default())
        }
        let mut used = std::collections::BTreeMap::new();
        for (k, v) in p
            .hotkeys
            .iter()
            .chain(p.buttons.iter().map(|b| (&b.title, &b.hotkey)))
        {
            if v.is_empty() {
                continue;
            }
            if let Some(mut key) = parse_key(v) {
                key.sort();
                if let Some(other) = used.insert(key, k) {
                    ui.colored_label(Col::YELLOW, format!("{v} занята дважды • {k} и {other}"));
                }
            } else {
                ui.colored_label(Col::YELLOW, format!("Проверь сочетание {v}"));
            }
        }
    }
    fn look(&mut self, ui: &mut Ui) {
        let s = &mut self.d.settings;
        ui.heading("Оформление");
        ui.horizontal_wrapped(|ui| {
            for (i, k) in ["Мята", "Океан", "Янтарь", "Лаванда", "Коралл", "Лайм"]
                .iter()
                .enumerate()
            {
                if ui.button(R::new(*k).color(accent(i))).clicked() {
                    s.theme = i
                }
            }
        });
        ui.add(e::Slider::new(&mut s.scale, 0.8..=1.6).text("Масштаб панели"));
        ui.checkbox(&mut s.hud, "Счётчик и таймер поверх игры");
        ui.add(e::Slider::new(&mut s.goal, 1..=1000).text("Дневная цель"));
        card(ui, |ui| {
            ui.heading("Таймер смены");
            text(ui, "Подпись", &mut s.label);
            ui.checkbox(&mut s.stopwatch, "Секундомер");
            if !s.stopwatch {
                ui.add(e::Slider::new(&mut s.minutes, 1..=240).text("Минут"));
                ui.checkbox(&mut s.repeat, "Повторять");
                ui.checkbox(&mut s.sound, "Звуковой сигнал");
            }
        });
        ui.horizontal(|ui| {
            if checkbtn(ui, "Старт / пауза") {
                self.sync();
                self.req(Request::Timer)
            }
            if ui.button("Сброс").clicked() {
                self.req(Request::Reset)
            }
            ui.label(self.bus.lock().unwrap().timer.clone());
        });
    }
    fn notes(&mut self, ui: &mut Ui) {
        if let Some(url) = self.browser.clone() {
            ui.horizontal_wrapped(|ui| {
                if ui.button("К заметкам").clicked() {
                    self.browser = None
                }
                ui.hyperlink_to("В браузере", &url);
                ui.small(&url);
            });
            let mut r = ui.available_rect_before_wrap();
            r.max.y = ui.ctx().screen_rect().bottom() - 55.;
            if self.browser.is_some()
                && !self.find
                && self.loaded.is_none()
                && self.prompt.is_none()
            {
                self.browser_rect = Some(r)
            }
            return;
        }
        if ui.button("+ 39 тем форума NOVA").clicked() {
            let rules: Vec<Note> =
                serde_json::from_str(include_str!("../assets/rules.json")).unwrap();
            for r in rules {
                if !self.d.notes.iter().any(|x| x.url == r.url) {
                    self.d.notes.push(r)
                }
            }
        }

        ui.horizontal_wrapped(|ui| {
            if checkbtn(ui, "+ Заметка") {
                self.note = self.d.notes.len();
                self.d.notes.push(Note::default())
            }
            if ui.button("Админ-панель").clicked() {
                self.note = self.d.notes.len();
                self.d.notes.push(Note {
                    title: "Админ-панель".into(),
                    url: "https://ap.grandroleplay.ru/".into(),
                    ..Default::default()
                })
            }
            if ui.button("Форум NOVA").clicked() {
                self.note = self.d.notes.len();
                self.d.notes.push(Note {
                    title: "Правила проекта".into(),
                    url: "https://forum.nova-rp.com/forums/893/".into(),
                    ..Default::default()
                })
            }
            ui.label("Можно перетащить TXT, HTML или MD.");
        });
        text(ui, "Поиск", &mut self.filter);
        let q = self.filter.to_lowercase();
        ui.horizontal_wrapped(|ui| {
            for (i, n) in self.d.notes.iter().enumerate() {
                if q.is_empty()
                    || n.title.to_lowercase().contains(&q)
                    || n.body.to_lowercase().contains(&q)
                {
                    ui.selectable_value(&mut self.note, i, &n.title);
                }
            }
        });
        if self.d.notes.is_empty() {
            return;
        }
        self.note = self.note.min(self.d.notes.len() - 1);
        let n = &mut self.d.notes[self.note];
        text(ui, "Название", &mut n.title);
        text(ui, "Ссылка", &mut n.url);
        if n.url.starts_with("https://") {
            ui.horizontal(|ui| {
                if ui.button("Открыть здесь").clicked() {
                    self.browser = Some(n.url.clone());
                }
                ui.hyperlink_to("Во внешнем браузере", &n.url);
                if ui
                    .add_enabled(
                        !self.web_wait,
                        e::Button::new("Загрузить текст в новую заметку"),
                    )
                    .clicked()
                {
                    #[cfg(windows)]
                    {
                        let link = self.bus.clone();
                        let url = n.url.clone();
                        self.web_wait = true;
                        std::thread::spawn(move || {
                            let r = storage::web(&url);
                            emit(&link, Event::Web(url, r))
                        });
                    }
                }
            });
        }
        if !q.is_empty() {
            for line in n
                .body
                .lines()
                .filter(|l| l.to_lowercase().contains(&q))
                .take(8)
            {
                ui.horizontal_wrapped(|ui| {
                    if ui.small_button("Копия").clicked() {
                        copy(ui, line)
                    }
                    ui.label(line.chars().take(350).collect::<String>());
                });
            }
        }
        ui.add(
            e::TextEdit::multiline(&mut n.body)
                .desired_rows(19)
                .desired_width(f32::INFINITY),
        );
        if ui
            .button(if self.confirm == "note" {
                "Подтвердить удаление"
            } else {
                "Удалить заметку"
            })
            .clicked()
        {
            if self.confirm == "note" {
                self.d.notes.remove(self.note);
                self.confirm.clear()
            } else {
                self.confirm = "note".into()
            }
        }
    }
    fn issues(&mut self, ui: &mut Ui) {
        ui.label("По одной команде на строку. Повторы и строки без / пропускаются. Проверь каждую строку до запуска. Ctrl + F10 ставит на паузу.");
        ui.add(
            e::TextEdit::multiline(&mut self.d.queue)
                .desired_rows(10)
                .desired_width(f32::INFINITY)
                .code_editor(),
        );
        let q = engine::queue(&self.d.queue);
        ui.label(format!("Готово к обработке   {}", q.len()));
        ui.add(e::Slider::new(&mut self.d.settings.issue_ms, 600..=10000).text("Интервал, мс"));
        if !self.d.settings.send {
            ui.colored_label(
                Col::YELLOW,
                "Для выдачи включи отправку Enter на странице «Работа».",
            );
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button("Очистить повторы").clicked() {
                self.d.queue = q.join("\n")
            }
            if ui
                .add_enabled(
                    !q.is_empty() && self.d.settings.send,
                    e::Button::new(if self.confirm == "queue" {
                        "Подтвердить запуск"
                    } else {
                        "Запустить очередь"
                    }),
                )
                .clicked()
            {
                if self.confirm == "queue" {
                    self.d.queue = q.join("\n");
                    self.sync();
                    self.req(Request::Queue(q.clone()));
                    self.confirm.clear()
                } else {
                    self.confirm = "queue".into()
                }
            }
            if ui.button("Пауза / продолжить").clicked() {
                self.req(Request::Pause)
            }
            if ui.button("Стоп").clicked() {
                self.req(Request::Stop)
            }
        });
        for x in q {
            ui.monospace(x);
        }
    }
    fn login(&mut self, ui: &mut Ui) {
        ui.label("Сценарий входа в админ-панель. Пароль введи сам в игре. Не заноси его в шаги, они сохраняются открытым текстом. Запускать после привязки окна.");
        let pts = self.points();
        steps(ui, &mut self.d.settings.login, &pts);
        ui.label("Команды после входа");
        ui.add(
            e::TextEdit::multiline(&mut self.d.settings.after_login)
                .desired_rows(5)
                .desired_width(f32::INFINITY),
        );
        if ui
            .button(if self.confirm == "login" {
                "Подтвердить выполнение"
            } else {
                "Проверить сценарий"
            })
            .clicked()
        {
            match engine::steps(&self.d.settings.login, self.d.p(), &self.id) {
                Ok(mut ops) => {
                    for x in engine::queue(&self.d.settings.after_login) {
                        ops.extend(engine::chat(&x, &self.d.settings, self.d.p(), true));
                        ops.push(engine::Op::Wait(600))
                    }
                    if self.confirm == "login" {
                        self.sync();
                        self.req(Request::Run("Вход".into(), ops, false));
                        self.confirm.clear();
                    } else {
                        self.preview = format!("{ops:?}");
                        self.confirm = "login".into();
                    }
                }
                Err(e) => self.notice = e,
            }
        }
        ui.monospace(&self.preview);
    }
    fn stats(&mut self, ui: &mut Ui) {
        let now = chrono::Local::now().date_naive();
        ui.columns(3, |c| {
            for (i, days) in [1, 7, 30].iter().enumerate() {
                let limit = (now - chrono::Duration::days(days - 1)).to_string();
                let count: i64 = self
                    .d
                    .days
                    .range(limit..=now.to_string())
                    .map(|(_, d)| d.replies)
                    .sum();
                card(&mut c[i], |ui| {
                    ui.small(["Сегодня", "За 7 дней", "За 30 дней"][i]);
                    ui.heading(count.to_string());
                });
            }
        });
        ui.label("Счётчик учитывает выполненные последовательности ввода с Enter. Доставка сервером не проверяется.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("− 1").clicked() {
                let d = self.d.day();
                d.replies = (d.replies - 1).max(0)
            }
            if ui.button("+ 1").clicked() {
                self.d.day().replies += 1
            }
            if ui.button("Экспорт CSV").clicked() {
                let mut t = String::from("\u{feff}Дата;Ответы;Действия;Ошибки;Секунды\n");
                for (k, d) in &self.d.days {
                    t.push_str(&format!(
                        "{k};{};{};{};{}\n",
                        d.replies, d.actions, d.errors, d.seconds
                    ));
                }
                self.notice = match std::fs::write(self.dir.join("stats.csv"), t) {
                    Ok(_) => self.dir.join("stats.csv").display().to_string(),
                    Err(e) => e.to_string(),
                };
            }
        });
        let max = self
            .d
            .days
            .values()
            .map(|d| d.replies)
            .max()
            .unwrap_or(1)
            .max(1);
        for (k, d) in self.d.days.iter().rev() {
            card(ui, |ui| {
                ui.strong(k);
                ui.add(
                    e::ProgressBar::new(d.replies as f32 / max as f32)
                        .text(format!("{} ответов", d.replies)),
                );
                ui.label(format!(
                    "{} действий   •   {} ошибок   •   {} мин в игре",
                    d.actions,
                    d.errors,
                    d.seconds / 60
                ));
            });
        }
    }
    fn journal(&mut self, ui: &mut Ui) {
        text(ui, "Поиск", &mut self.filter);
        if ui.button("Скопировать журнал").clicked() {
            copy(ui, &self.d.log.join("\n"))
        }
        for x in &self.d.log {
            if x.to_lowercase().contains(&self.filter.to_lowercase()) {
                ui.label(x);
                ui.separator();
            }
        }
    }
    fn profile(&mut self, ui: &mut Ui) {
        let mut switch = None;
        ui.horizontal_wrapped(|ui| {
            for (i, p) in self.d.profiles.iter().enumerate() {
                if ui.selectable_label(i == self.d.current, &p.name).clicked() {
                    switch = Some(i)
                }
            }
        });
        text(ui, "Имя", &mut self.d.pm().name);
        ui.horizontal_wrapped(|ui| {
            for (i, t) in ["Стандартный", "Пустой", "Дублировать"].iter().enumerate()
            {
                if ui.button(*t).clicked() {
                    let mut p = match i {
                        0 => Profile::standard(),
                        1 => Profile {
                            points: positions(1920, 1080),
                            name: "Новый".into(),
                            ..Default::default()
                        },
                        _ => self.d.p().clone(),
                    };
                    p.id = uid();
                    if i == 2 {
                        p.name.push_str(" · копия")
                    }
                    switch = Some(self.d.profiles.len());
                    self.d.profiles.push(p)
                }
            }
            if self.d.profiles.len() > 1
                && ui
                    .button(if self.confirm == "del" {
                        "Удалить точно?"
                    } else {
                        "Удалить профиль"
                    })
                    .clicked()
            {
                if self.confirm == "del" {
                    self.d.profiles.remove(self.d.current);
                    switch = Some(0)
                } else {
                    self.confirm = "del".into()
                }
            }
        });
        if let Some(i) = switch {
            self.d.current = i;
            self.d.settings.send = false;
            self.confirm.clear();
            self.sync()
        }
        ui.separator();
        ui.label("Перетащи .nbp, пакет действий .nrp, .nbbackup или ZIP этой программы. Импорт добавляет профили. Полное восстановление заменяет данные после резервного копирования.");
        text(ui, "Путь к файлу", &mut self.path);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Загрузить").clicked() {
                self.stage(storage::import(std::path::Path::new(
                    self.path.trim().trim_matches('"'),
                )))
            }
            if ui.button("Экспорт .nbp").clicked() {
                self.notice = storage::export(&self.dir, self.d.p()).unwrap_or_else(|x| x)
            }
            if ui.button("Резервная копия").clicked() {
                self.notice = storage::backup(&self.dir, &self.d)
                    .map(|p| p.display().to_string())
                    .unwrap_or_else(|x| x)
            }
            if ui.button("Открыть папку").clicked() {
                #[cfg(windows)]
                {
                    let _ = std::process::Command::new("explorer.exe")
                        .arg(&self.dir)
                        .spawn();
                }
            }
        });
        ui.monospace(self.dir.display().to_string());
        ui.separator();
        ui.label("Код профиля NB1");
        ui.add(
            e::TextEdit::multiline(&mut self.code)
                .desired_width(f32::INFINITY)
                .desired_rows(3),
        );
        ui.horizontal_wrapped(|ui| {
            if ui.button("Скопировать код").clicked() {
                if let Ok(c) = storage::code(self.d.p()) {
                    copy(ui, &c);
                    self.notice = "Код NB1 скопирован".into()
                }
            }
            if ui.button("Импорт кода").clicked() {
                self.stage(
                    storage::parse(self.code.trim().as_bytes()).map(|p| Import::Profiles(vec![p])),
                )
            }
        });
    }
    fn modals(&mut self, ctx: &e::Context) {
        if self.numbers {
            let mut open = true;
            let mut pick = None;
            e::Window::new("Действия по ID")
                .open(&mut open)
                .show(ctx, |ui| {
                    text(ui, "Проверь ID", &mut self.id);
                    ui.horizontal_wrapped(|ui| {
                        for b in &self.d.p().buttons {
                            if matches!(b.kind.as_str(), "command" | "punish")
                                && b.params
                                    .first()
                                    .is_some_and(|p| p.kind == "id" && p.label.contains("игрок"))
                                && ui.button(&b.title).clicked()
                            {
                                let mut x = b.clone();
                                x.params[0].value = self.id.clone();
                                pick = Some(x)
                            }
                        }
                    });
                });
            if let Some(b) = pick {
                self.prompt = Some(b);
                open = false
            }
            self.numbers = open;
        }

        if self.find {
            let mut open = true;
            let mut go = None;
            let mut select = None;
            let mut fire = None;
            e::Window::new("Поиск по программе")
                .open(&mut open)
                .default_width(505.)
                .show(ctx, |ui| {
                    let resp = ui.text_edit_singleline(&mut self.query);
                    if resp.gained_focus() || !ctx.wants_keyboard_input() {
                        resp.request_focus();
                    }
                    let q = self.query.to_lowercase();
                    e::ScrollArea::vertical().max_height(380.).show(ui, |ui| {
                        for (i, k) in PAGES.iter().enumerate() {
                            if k.to_lowercase().contains(&q) && ui.button(*k).clicked() {
                                go = Some(i)
                            }
                        }
                        for (i, b) in self.d.p().buttons.iter().enumerate() {
                            if search(b, &q) {
                                ui.horizontal_wrapped(|ui| {
                                    if ui
                                        .button(format!("{}   /   {}", PAGES[section(b)], b.title))
                                        .clicked()
                                    {
                                        go = Some(section(b));
                                        select = Some(i)
                                    }
                                    if ui.button("Выполнить…").clicked() {
                                        fire = Some(b.clone())
                                    }
                                });
                            }
                        }
                        for (i, n) in self.d.notes.iter().enumerate() {
                            if format!("{} {}", n.title, n.body)
                                .to_lowercase()
                                .contains(&q)
                                && ui.button(&n.title).clicked()
                            {
                                go = Some(9);
                                self.note = i
                            }
                        }
                    });
                });
            if let Some(b) = fire {
                self.prompt = Some(b);
                open = false
            }
            if let Some(i) = go {
                self.goto(i);
                if let Some(j) = select {
                    self.sel = j
                }
                open = false
            }
            self.find = open && !ctx.input(|i| i.key_pressed(e::Key::Escape));
        }
        if let Some(imp) = &self.loaded {
            let mut accept = false;
            let mut cancel = false;
            e::Window::new("Подтверждение импорта").collapsible(false).show(ctx,|ui|{ui.label(match imp{Import::Pack(p)=>format!("Добавить пакет «{}» в текущий профиль? Кнопок {}. Перед использованием проверь шаги.",p.name,p.buttons.len()),Import::Whole(_)=>"Заменить текущие данные полной копией?".into(),Import::Profiles(v)=>format!("Добавить профили • {} шт.? Проверь шаги перед выполнением.",v.len()),Import::Text(t)=>format!("Добавить заметку «{}»?",t.title)});
 accept=checkbtn(ui,"Применить");cancel=ui.button("Отмена").clicked();});
            if accept {
                let mut next = self.d.clone();
                match self.loaded.take().unwrap() {
                    Import::Pack(p) => {
                        if let Err(x) = crate::extensions::merge(next.pm(), p) {
                            self.notice = x;
                            return;
                        }
                    }
                    Import::Whole(d) => next = *d,
                    Import::Profiles(pp) => {
                        next.current = next.profiles.len();
                        for mut p in pp {
                            p.id = uid();
                            next.profiles.push(p)
                        }
                    }
                    Import::Text(n) => {
                        self.note = next.notes.len();
                        next.notes.push(n);
                        self.goto(9)
                    }
                }
                next.settings.send = false;
                next.settings.auto_click = false;
                match next
                    .validate()
                    .and_then(|_| storage::backup(&self.dir, &self.d))
                    .and_then(|_| storage::save(&self.dir, &next))
                {
                    Ok(_) => {
                        self.d = next;
                        self.sync();
                        self.notice = "Импорт завершён. Проверь настройки.".into()
                    }
                    Err(x) => self.notice = x,
                }
            } else if cancel {
                self.loaded = None
            }
        }
        if let Some(mut b) = self.prompt.take() {
            let mut open = true;
            let mut cancel = false;
            let mut run = None;
            e::Window::new("Выполнение")
                .open(&mut open)
                .default_width(490.)
                .show(ctx, |ui| {
                    ui.heading(&b.title);
                    ui.label(&b.hint);
                    text(ui, "ID для {id}", &mut self.id);
                    for a in &mut b.params {
                        text(ui, &a.label, &mut a.value);
                    }
                    if let Ok(lines) = engine::compose(&b, true) {
                        ui.monospace(lines.join("\n"));
                    }
                    if matches!(b.kind.as_str(), "command" | "punish" | "chat") {
                        ui.checkbox(
                            &mut self.already_open,
                            "Чат уже открыт. Не нажимать клавишу чата.",
                        );
                    }
                    match engine::planned(
                        &b,
                        self.d.p(),
                        &self.d.settings,
                        &self.id,
                        self.already_open,
                    ) {
                        Ok(ops) => {
                            ui.collapsing("Последовательность ввода", |ui| {
                                for x in &ops {
                                    ui.monospace(format!("{x:?}"));
                                }
                            });
                            if let Some(x) = ops.iter().find_map(|op| {
                                if let engine::Op::Text(s, _) = op {
                                    Some(s)
                                } else {
                                    None
                                }
                            }) {
                                ui.label(x);
                                if ui.button("Скопировать").clicked() {
                                    copy(ui, x)
                                }
                            }
                            if checkbtn(ui, "Выполнить в игре") {
                                run = Some(ops)
                            }
                        }
                        Err(x) => {
                            ui.colored_label(Col::YELLOW, x);
                        }
                    }
                    cancel = ui.button("Отмена").clicked();
                });
            if let Some(ops) = run {
                self.already_open = false;
                self.sync();
                let count = b.kind == "reply" && b.count && b.send && self.d.settings.send;
                self.req(Request::Run(b.title, ops, count));
            } else if open && !cancel && !ctx.input(|i| i.key_pressed(e::Key::Escape)) {
                self.prompt = Some(b)
            } else {
                self.already_open = false;
            }
        }
    }
}
fn toggle(v: &mut Vec<String>, id: &str) {
    if v.iter().any(|k| k == id) {
        v.retain(|x| x != id)
    } else {
        v.push(id.into())
    }
}
