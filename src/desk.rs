use crate::{
    bridge::*,
    edit, engine,
    kit::{self, card, icon, pick, primary, text, titled},
    layout::{self, Knob, View},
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
const ICONS: [&str; 15] = [
    icon::HOME,
    icon::REPLY,
    icon::ACTION,
    icon::COMMAND,
    icon::PUNISH,
    icon::PANEL,
    icon::POINT,
    icon::WORK,
    icon::LOOK,
    icon::NOTE,
    icon::QUEUE,
    icon::LOGIN,
    icon::STATS,
    icon::LOG,
    icon::USER,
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
                    ui.add(e::TextEdit::singleline(&mut x.key).margin(e::Margin::symmetric(10, 7)));
                }
                if matches!(x.r#type.as_str(), "wait" | "pixel") {
                    ui.add(e::DragValue::new(&mut x.ms).range(0..=60000).suffix(" мс"));
                }
                if matches!(x.r#type.as_str(), "paste" | "type" | "pixel") {
                    ui.add(
                        e::TextEdit::singleline(&mut x.text)
                            .margin(e::Margin::symmetric(10, 7))
                            .hint_text("Текст или #RRGGBB"),
                    );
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
    /// The profile could have been switched since the panel made the change.
    fn profile_edit(&mut self, id: &str, f: impl FnOnce(&mut Profile)) {
        let current = self.d.current;
        let i = if self.d.p().id == id {
            Some(current)
        } else {
            self.d.profiles.iter().position(|p| p.id == id)
        };
        if let Some(i) = i {
            f(&mut self.d.profiles[i]);
            self.notice = "Изменено на панели".into();
            self.mark();
            self.sync()
        }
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
                Event::Look(v) => {
                    let quick = &mut self.d.profiles[self.d.current].quick;
                    v.put(&mut self.d.settings, quick);
                    self.mark();
                    self.sync()
                }
                Event::SaveButton(id, b, place) => {
                    self.profile_edit(&id, |p| edit::save(p, &b, &place))
                }
                Event::TakeOff(id, button, place) => {
                    self.profile_edit(&id, |p| edit::take_off(p, &button, &place))
                }
                Event::NameGroup(id, group, title) => {
                    self.profile_edit(&id, |p| edit::name_group(p, &group, &title))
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
        kit::install(ctx, std::path::Path::new(r"C:\Windows\Fonts"));
        kit::style(ctx, ac);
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
            .exact_width(212.)
            .resizable(false)
            .show_separator_line(false)
            .frame(e::Frame::new().fill(kit::SIDE).inner_margin(12))
            .show(ctx, |ui| {
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    ui.add_space(8.);
                    ui.label(kit::strong(ui, "Nova", 20.).color(ac));
                    ui.label(
                        R::new(env!("CARGO_PKG_VERSION"))
                            .color(kit::MUTED)
                            .size(12.),
                    );
                });
                ui.add_space(6.);
                if kit::item(ui, false, icon::SEARCH, "Поиск", "Ctrl + K").clicked() {
                    self.find = true;
                }
                e::ScrollArea::vertical().id_salt("navlist").show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.;
                    for (i, t) in PAGES.iter().enumerate() {
                        if let Some(group) = match i {
                            1 => Some("Кнопки"),
                            5 => Some("Настройка"),
                            9 => Some("Инструменты"),
                            12 => Some("Данные"),
                            _ => None,
                        } {
                            ui.add_space(8.);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().interact_size.y = 18.;
                                ui.add_space(10.);
                                ui.label(R::new(group).color(kit::MUTED).size(12.));
                            });
                        }
                        if kit::item(ui, self.page == i, ICONS[i], t, "").clicked() {
                            self.goto(i)
                        }
                    }
                });
            });
        e::TopBottomPanel::bottom("status")
            .show_separator_line(false)
            .frame(
                e::Frame::new()
                    .fill(kit::SIDE)
                    .inner_margin(e::Margin::symmetric(24, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 22.;
                    if self.dirty {
                        ui.label(R::new("Изменено").color(ac).size(13.));
                    }
                    ui.add(
                        e::Label::new(R::new(&self.notice).color(kit::MUTED).size(13.)).truncate(),
                    );
                });
            });
        e::TopBottomPanel::top("head")
            .show_separator_line(false)
            .frame(e::Frame::new().fill(kit::BG).inner_margin(e::Margin {
                left: 24,
                right: 24,
                top: 16,
                bottom: 8,
            }))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(kit::strong(ui, PAGES[self.page], 24.));
                    ui.with_layout(e::Layout::right_to_left(e::Align::Center), |ui| {
                        if ui.button("Сохранить").on_hover_text("Ctrl + S").clicked() {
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
                        let name = format!("{}  {}", icon::USER, self.d.p().name);
                        if ui.button(name).on_hover_text("Профили").clicked() {
                            self.goto(14)
                        }
                    });
                });
            });
        e::CentralPanel::default()
            .frame(
                e::Frame::new()
                    .inner_margin(e::Margin {
                        left: 24,
                        right: 10,
                        top: 8,
                        bottom: 8,
                    })
                    .fill(kit::BG),
            )
            .show(ctx, |ui| {
                e::ScrollArea::vertical().id_salt(self.page).show(ui, |ui| {
                    // На широком окне строки не растягиваются до нечитаемой длины.
                    ui.set_width((ui.available_width() - 14.).min(1040.));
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
        let goal = self.d.settings.goal;
        card(ui, |ui| {
            let note = if self.d.settings.enabled {
                st.as_str()
            } else {
                "Панель и действия отключены"
            };
            if kit::switch(ui, &mut self.d.settings.enabled, "Биндер включён", note).changed()
            {
                self.sync();
            }
            if !id.is_empty() {
                kit::hint(ui, format!("ID из заголовка   {id}"));
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled_ui(self.d.settings.enabled, |ui| {
                        primary(ui, "Показать панель в игре")
                    })
                    .inner
                {
                    self.req(Request::ResetPos);
                    self.notice =
                        "Переключись в игру. Панель появится в левом верхнем углу.".into();
                }
                if ui.button("Настроить панель").clicked() {
                    self.goto(5)
                }
                if ui.button("Координаты").clicked() {
                    self.goto(6)
                }
            });
        });
        ui.columns(4, |c| {
            for (i, (name, n)) in [
                ("Ответов за смену", day.replies.to_string()),
                ("Действий", day.actions.to_string()),
                ("В игре", format!("{} мин", day.seconds / 60)),
                ("Ошибок", day.errors.to_string()),
            ]
            .iter()
            .enumerate()
            {
                kit::tile(&mut c[i], "", n, name, false);
            }
        });
        ui.add_space(6.);
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Дневная цель");
                ui.with_layout(e::Layout::right_to_left(e::Align::Center), |ui| {
                    ui.label(format!("{} из {goal}", day.replies));
                });
            });
            kit::progress(ui, day.replies as f32 / goal.max(1) as f32);
        });
        titled(ui, "Отправка", |ui| {
            let s = &mut self.d.settings;
            kit::switch(
                ui,
                &mut s.send,
                "Нажимать Enter после вставки",
                "Сначала проверь координаты и шаблоны. Клики и шаги макроса выполняются и без Enter.",
            );
            kit::switch(
                ui,
                &mut s.auto_click,
                "Ставить курсор в поле ответа",
                "Клик по точке со страницы «Координаты»",
            );
        });
        ui.columns(4, |c| {
            for i in 0..4 {
                let n = counts[i].to_string();
                if kit::tile(&mut c[i], ICONS[i + 1], &n, PAGES[i + 1], true) {
                    self.goto(i + 1)
                }
            }
        });
        ui.add_space(6.);
        titled(ui, "Как подключить", |ui| {
            kit::hint(ui, "Игра должна идти в оконном режиме без рамки.");
            kit::keys(ui, &["F7"], "Открыть панель, даже если репорта нет");
            kit::keys(ui, &["Ctrl", "F7"], "Вернуться в настройки");
            kit::keys(
                ui,
                &["Ctrl", "Alt", "F8"],
                "Запомнить репорт. Наведи курсор на жёлтую часть кнопки «Закрыть обращение», не кликая",
            );
        });
        card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading(if timer.is_empty() {
                    "Таймер".into()
                } else {
                    timer
                });
                ui.with_layout(e::Layout::right_to_left(e::Align::Center), |ui| {
                    if ui.button("Настроить").clicked() {
                        self.goto(8)
                    }
                    if ui.button("Сброс").clicked() {
                        self.req(Request::Reset)
                    }
                    if ui.button("Старт / пауза").clicked() {
                        self.sync();
                        self.req(Request::Timer)
                    }
                });
            });
        });
        titled(ui, "Последние события", |ui| {
            if self.d.log.is_empty() {
                kit::hint(
                    ui,
                    "Пока пусто. Здесь появятся выполненные действия и ошибки.",
                );
            }
            for x in self.d.log.iter().take(5) {
                ui.label(x);
            }
        });
    }
    fn library(&mut self, ui: &mut Ui) {
        let page = self.page;
        ui.horizontal_wrapped(|ui| {
            kit::search(ui, &mut self.filter, 330., "Название, текст или клавиша");
            if ui.button(format!("{}  Создать", icon::PLUS)).clicked() {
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
            kit::hint(ui, "Нет совпадений. Создай кнопку или очисти фильтр.");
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
        ui.add_space(4.);
        let height = (ui.ctx().screen_rect().height() - 200.).max(300.);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(
                e::vec2(236., height),
                e::Layout::top_down(e::Align::Min),
                |ui| {
                    ui.set_width(236.);
                    e::ScrollArea::vertical()
                        .id_salt("lib")
                        .max_height(height)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.;
                            for i in ids {
                                let b = &self.d.p().buttons[i];
                                let mut r = kit::item(ui, i == self.sel, "", &b.title, &b.hotkey);
                                let tip = format!("{}   {}", b.group, b.hint);
                                if !tip.trim().is_empty() {
                                    r = r.on_hover_text(tip);
                                }
                                if r.clicked() {
                                    self.sel = i;
                                    self.preview.clear();
                                    self.confirm.clear();
                                }
                            }
                        });
                },
            );
            ui.add_space(4.);
            ui.vertical(|ui| {
                card(ui, |ui| {
                    let index = self.sel;
                    let p = self.d.pm();
                    let b = &mut p.buttons[index];
                    let bid = b.id.clone();
                    text(ui, "Название", &mut b.title);
                    text(ui, "Группа", &mut b.group);
                    text(ui, "Клавиши", &mut b.hotkey);
                    if !b.hotkey.is_empty() && parse_key(&b.hotkey).is_none() {
                        kit::warn(ui, "Неверная комбинация");
                    }
                    text(ui, "Сокращение", &mut b.abbr);
                    text(ui, "Цвет #RRGGBB", &mut b.color);
                    text(ui, "Подсказка", &mut b.hint);
                    if page == 2 {
                        ui.horizontal(|ui| {
                            kit::caption(ui, "Тип");
                            pick(
                                ui,
                                &mut b.kind,
                                &[
                                    ("click", "Клик"),
                                    ("steps", "Последовательность"),
                                    ("chat", "Текст в чат"),
                                ],
                            );
                        });
                    }
                    if b.kind == "click" {
                        ui.horizontal(|ui| {
                            kit::caption(ui, "Точка");
                            point(ui, &mut b.point, &points)
                        });
                    } else if b.kind == "steps" {
                        steps(ui, &mut b.steps, &points)
                    } else {
                        ui.add_space(4.);
                        kit::hint(
                            ui,
                            if page >= 3 {
                                "Команда"
                            } else {
                                "Текст. Подстановки: {админ}  {время}  {дата}  {id}"
                            },
                        );
                        ui.add(
                            e::TextEdit::multiline(&mut b.text)
                                .margin(e::Margin::symmetric(10, 8))
                                .desired_rows(if page >= 3 { 1 } else { 3 })
                                .desired_width(f32::INFINITY),
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(&mut b.send, "Нажать Enter");
                            if page == 1 {
                                ui.checkbox(&mut b.count, "Считать в статистике");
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
                        ui.add_space(4.);
                        ui.heading("Параметры");
                        let mut del = None;
                        for (i, par) in b.params.iter_mut().enumerate() {
                            ui.push_id(i, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(
                                        e::TextEdit::singleline(&mut par.label)
                                            .margin(e::Margin::symmetric(10, 7))
                                            .desired_width(115.),
                                    );
                                    pick(
                                        ui,
                                        &mut par.kind,
                                        &[("id", "ID"), ("number", "Число"), ("text", "Текст")],
                                    );
                                    ui.add(
                                        e::TextEdit::singleline(&mut par.value)
                                            .margin(e::Margin::symmetric(10, 7))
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
                                        ui.add(
                                            e::TextEdit::singleline(&mut x.text)
                                                .margin(e::Margin::symmetric(10, 7)),
                                        );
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
                        kit::caption(ui, "Где показывать");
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
                        if primary(ui, "Проверить") {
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
                })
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
        titled(ui, "Размер и вид", |ui| {
            let mut v = View::of(&self.d.settings, &self.d.p().quick);
            for (k, name) in layout::KNOBS {
                let (lo, hi, step) = k.range();
                let unit = match k {
                    Knob::Scale | Knob::Text | Knob::Opacity => " %",
                    _ => "",
                };
                let name = match k {
                    Knob::Width => "Ширина панели",
                    Knob::Button => "Высота кнопок",
                    Knob::Text => "Размер текста",
                    Knob::Opacity => "Непрозрачность",
                    _ => name,
                };
                let mut n = v.get(k);
                kit::slide(ui, name, unit, &mut n, lo..=hi);
                if n != v.get(k) {
                    v.set(k, lo + (n - lo + step / 2) / step * step)
                }
            }
            kit::switch(ui, &mut v.look.timer, "Таймер в шапке", "");
            kit::switch(
                ui,
                &mut v.look.preview,
                "Предпросмотр при наведении",
                "Текст, режим отправки и связанные действия",
            );
            kit::switch(ui, &mut v.look.commands, "Вкладка «Команды»", "");
            kit::switch(ui, &mut v.look.punish, "Вкладка «Санкции»", "");
            let quick = &mut self.d.profiles[self.d.current].quick;
            v.put(&mut self.d.settings, quick);
            if primary(ui, "Править в игре") {
                self.sync();
                self.req(Request::Arrange);
                self.notice = "Переключись в GTA V: панель открыта для правки".into()
            }
        });
        let auto = &mut self.d.settings.auto_report;
        card(ui, |ui| {
            kit::switch(
                ui,
                auto,
                "Искать репорт автоматически",
                "Опытная функция. Ищет жёлтую кнопку «Закрыть обращение» без Ctrl+Alt+F8",
            );
        });
        let p = self.d.pm();
        card(ui, |ui| {
            kit::choice(
                ui,
                "Когда показывать",
                "",
                &mut p.quick.show,
                &[
                    ("reports", "В обращениях"),
                    ("always", "Всегда в игре"),
                    ("hotkey", "По клавише"),
                    ("panel", "С панелью"),
                ],
            );
        });
        let modes = ["Репорт", "Игровой чат", "Кольцо", "Группы"];
        kit::tabs(ui, &mut self.mode, &modes);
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
        let mut edit = None;
        titled(ui, "На панели", |ui| {
            if v.is_empty() {
                kit::hint(ui, "Пусто. Добавь кнопки из списка ниже.");
            }
            ui.horizontal_wrapped(|ui| {
                for (i, id) in v.iter().enumerate() {
                    if let Some(b) = p.buttons.iter().find(|x| &x.id == id) {
                        if let Some(x) = kit::chip(ui, &b.title, i == 0) {
                            edit = Some((i, x))
                        }
                    }
                }
            });
        });
        match edit {
            Some((i, kit::Chip::Remove)) => {
                v.remove(i);
            }
            Some((i, kit::Chip::Left)) if i > 0 => v.swap(i - 1, i),
            _ => {}
        }
        if self.mode == 2 && v.len() > 8 {
            kit::warn(ui, "В кольце видны первые 8 кнопок.");
        }
        titled(ui, "Добавить", |ui| {
            kit::search(ui, &mut self.filter, 330., "Название, текст или клавиша");
            for (k, title) in PAGES.iter().enumerate().take(5).skip(1) {
                let list: Vec<_> = p
                    .buttons
                    .iter()
                    .filter(|b| section(b) == k && !v.contains(&b.id) && search(b, &self.filter))
                    .collect();
                if list.is_empty() {
                    continue;
                }
                kit::hint(ui, *title);
                ui.horizontal_wrapped(|ui| {
                    for b in list {
                        let mut r = ui.button(&b.title);
                        if !b.hint.is_empty() {
                            r = r.on_hover_text(&b.hint);
                        }
                        if r.clicked() {
                            v.push(b.id.clone())
                        }
                    }
                });
            }
        });
    }
    fn coords(&mut self, ui: &mut Ui) {
        kit::hint(ui, "Выбери «Снять», вернись в игру, наведи курсор и нажми F8. Координаты хранятся относительно окна. Центр заголовка нужен для OCR.");
        let mut arm = None;
        card(ui, |ui| {
            e::Grid::new("points")
                .num_columns(5)
                .spacing([20., 8.])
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
        });
        if let Some(k) = arm {
            self.sync();
            self.req(Request::Pick(k));
            self.notice = "Наведи мышь в игре и нажми F8".into()
        }
        let mut add = false;
        ui.horizontal(|ui| {
            kit::caption(ui, "Своя точка");
            ui.add(
                e::TextEdit::singleline(&mut self.point)
                    .margin(e::Margin::symmetric(10, 7))
                    .desired_width(280.),
            );
            add = ui.button("Создать точку").clicked();
        });
        if add && !self.point.trim().is_empty() {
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
        let header = engine::header_ready(self.d.p());
        let s = &mut self.d.settings;
        titled(ui, "Отправка", |ui| {
            kit::switch(ui, &mut s.enabled, "Биндер включён", "");
            kit::switch(
                ui,
                &mut s.send,
                "Нажимать Enter",
                "После перезапуска программы выключается",
            );
            kit::switch(ui, &mut s.auto_click, "Кликать в поле ответа", "");
            kit::switch(
                ui,
                &mut s.keep_draft,
                "Не трогать набранный текст",
                "Если в поле ответа уже есть текст, вставка отменяется",
            );
            kit::switch(
                ui,
                &mut s.check_id,
                "Сверять ID игрока перед Enter",
                "Если открыт другой игрок, ответ не отправляется",
            );
            if s.send && s.check_id && !header {
                kit::warn(
                    ui,
                    "ID не сверяется: сними точку «Заголовок с ID» на странице «Координаты».",
                );
            }
            kit::switch(ui, &mut s.confirm, "Подтверждать команды", "");
            kit::slide(ui, "Удержание панели", " мс", &mut s.hold, 0..=1800);
        });
        titled(ui, "Игровой чат", |ui| {
            kit::field(ui, "Клавиша чата", "", &mut s.chat_key);
            kit::slide(ui, "Открытие чата", " мс", &mut s.chat_ms, 50..=1200);
            kit::switch(
                ui,
                &mut s.autocomplete,
                "Подсказывать команды после /",
                "Выбор стрелками или колесом. Tab или ЛКМ дописывают команду без отправки.",
            );
        });
        let p = self.d.pm();
        titled(ui, "Ответы", |ui| {
            let b = &mut p.behavior;
            kit::field(
                ui,
                "Имя администратора",
                "Подставляется вместо {админ}",
                &mut b.admin_name,
            );
            kit::field(ui, "Префикс", "", &mut b.reply_prefix);
            kit::switch(
                ui,
                &mut b.prefix_all,
                "Добавлять префикс ко всем ответам",
                "",
            );
            kit::switch(
                ui,
                &mut b.clear_field,
                "Очищать поле после клика",
                "Для ответов действует, если набранный текст не защищён",
            );
            kit::switch(ui, &mut b.return_cursor, "Возвращать курсор", "");
            kit::switch(
                ui,
                &mut b.report_id,
                "Распознавать ID при открытии репорта",
                "Нужен компонент Windows OCR",
            );
            kit::choice(
                ui,
                "Способ ввода",
                "",
                &mut b.paste_method,
                &[("clipboard", "Буфер обмена"), ("typing", "Ввод по буквам")],
            );
        });
        titled(ui, "Задержки", |ui| {
            let t = &mut p.timing;
            for (k, v) in [
                ("До клика", &mut t.pre_click_ms),
                ("Удержание клика", &mut t.hold_ms),
                ("После клика", &mut t.after_click_ms),
                ("После вставки", &mut t.after_paste_ms),
                ("До Enter", &mut t.before_send_ms),
                ("На букву", &mut t.type_delay_ms),
            ] {
                kit::slide(ui, k, " мс", v, 0..=1200);
            }
        });
        titled(ui, "Горячие клавиши", |ui| {
            for (k, name, _) in HOT {
                kit::field(ui, name, "", p.hotkeys.entry(k.into()).or_default())
            }
            ui.add_space(4.);
            kit::hint(ui, "Эти сочетания не меняются");
            for (k, note) in [
                ("F8", "Метка репорта"),
                ("F6", "Привязать активное окно вручную"),
                ("F5", "Снять жёлтую вкладку"),
                ("I", "Обновить ID"),
                ("M", "Меню по цифрам под курсором"),
                ("Q", "Поиск"),
            ] {
                kit::keys(ui, &["Ctrl", "Alt", k], note);
            }
        });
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
                    kit::warn(ui, format!("{v} занята дважды • {k} и {other}"));
                }
            } else {
                kit::warn(ui, format!("Проверь сочетание {v}"));
            }
        }
    }
    fn look(&mut self, ui: &mut Ui) {
        let s = &mut self.d.settings;
        titled(ui, "Оформление", |ui| {
            ui.horizontal_wrapped(|ui| {
                kit::caption(ui, "Цвет");
                for (i, k) in ["Мята", "Океан", "Янтарь", "Лаванда", "Коралл", "Лайм"]
                    .iter()
                    .enumerate()
                {
                    let name = R::new(*k).color(accent(i));
                    if ui.selectable_label(s.theme % 6 == i, name).clicked() {
                        s.theme = i
                    }
                }
            });
            kit::switch(ui, &mut s.hud, "Счётчик и таймер поверх игры", "");
            kit::slide(ui, "Дневная цель", "", &mut s.goal, 1..=1000);
        });
        titled(ui, "Таймер смены", |ui| {
            kit::field(ui, "Подпись", "", &mut s.label);
            kit::switch(
                ui,
                &mut s.stopwatch,
                "Секундомер",
                "Считает время вместо обратного отсчёта",
            );
            if !s.stopwatch {
                kit::slide(ui, "Длительность", " мин", &mut s.minutes, 1..=240);
                kit::switch(ui, &mut s.repeat, "Повторять", "");
                kit::switch(ui, &mut s.sound, "Звуковой сигнал", "");
            }
        });
        ui.horizontal(|ui| {
            if primary(ui, "Старт / пауза") {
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
            if primary(ui, "+ Заметка") {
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
            kit::hint(ui, "Можно перетащить TXT, HTML или MD.");
        });
        kit::search(ui, &mut self.filter, 330., "Поиск по заметкам");
        let q = self.filter.to_lowercase();
        let found: Vec<usize> = (0..self.d.notes.len())
            .filter(|&i| {
                let n = &self.d.notes[i];
                q.is_empty()
                    || n.title.to_lowercase().contains(&q)
                    || n.body.to_lowercase().contains(&q)
            })
            .collect();
        if !found.is_empty() {
            card(ui, |ui| {
                e::ScrollArea::vertical()
                    .id_salt("notelist")
                    .max_height(200.)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        for i in found {
                            let title = &self.d.notes[i].title;
                            if kit::item(ui, i == self.note, "", title, "").clicked() {
                                self.note = i
                            }
                        }
                    });
            });
        }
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
                .margin(e::Margin::symmetric(10, 8))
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
        kit::hint(ui, "По одной команде на строку. Повторы и строки без / пропускаются. Проверь каждую строку до запуска. Ctrl + F10 ставит на паузу.");
        ui.add(
            e::TextEdit::multiline(&mut self.d.queue)
                .margin(e::Margin::symmetric(10, 8))
                .desired_rows(10)
                .desired_width(f32::INFINITY)
                .code_editor(),
        );
        let q = engine::queue(&self.d.queue);
        ui.label(format!("Готово к обработке   {}", q.len()));
        kit::slide(
            ui,
            "Интервал",
            " мс",
            &mut self.d.settings.issue_ms,
            600..=10000,
        );
        if !self.d.settings.send {
            kit::warn(ui, "Для выдачи включи отправку Enter на странице «Работа».");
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
        kit::hint(ui, "Сценарий входа в админ-панель. Пароль введи сам в игре. Не заноси его в шаги, они сохраняются открытым текстом. Запускать после привязки окна.");
        let pts = self.points();
        steps(ui, &mut self.d.settings.login, &pts);
        ui.label("Команды после входа");
        ui.add(
            e::TextEdit::multiline(&mut self.d.settings.after_login)
                .margin(e::Margin::symmetric(10, 8))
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
                let name = ["Сегодня", "За 7 дней", "За 30 дней"][i];
                kit::tile(&mut c[i], "", &count.to_string(), name, false);
            }
        });
        kit::hint(ui, "Счётчик учитывает выполненные последовательности ввода с Enter. Доставка сервером не проверяется.");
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
                ui.horizontal(|ui| {
                    ui.heading(k);
                    ui.with_layout(e::Layout::right_to_left(e::Align::Center), |ui| {
                        ui.label(format!("{} ответов", d.replies));
                    });
                });
                kit::progress(ui, d.replies as f32 / max as f32);
                kit::hint(
                    ui,
                    format!(
                        "{} действий   •   {} ошибок   •   {} мин в игре",
                        d.actions,
                        d.errors,
                        d.seconds / 60
                    ),
                );
            });
        }
    }
    fn journal(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            kit::search(ui, &mut self.filter, 330., "Поиск по журналу");
            if ui.button("Скопировать журнал").clicked() {
                copy(ui, &self.d.log.join("\n"))
            }
        });
        if self.d.log.is_empty() {
            kit::hint(ui, "Записей пока нет.");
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
        kit::hint(ui, "Перетащи .nbp, пакет действий .nrp, .nbbackup или ZIP этой программы. Импорт добавляет профили. Полное восстановление заменяет данные после резервного копирования.");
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
                .margin(e::Margin::symmetric(10, 8))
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
                    let resp = kit::search(ui, &mut self.query, 480., "Раздел, кнопка или заметка");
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
 accept=primary(ui,"Применить");cancel=ui.button("Отмена").clicked();});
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
                            if primary(ui, "Выполнить в игре") {
                                run = Some(ops)
                            }
                        }
                        Err(x) => {
                            kit::warn(ui, x);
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
