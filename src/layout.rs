//! Geometry of the in-game panel. Nothing is drawn here: the overlay draws the cells and
//! looks clicks up in the same list, so a picture and its hit area cannot diverge.
use crate::model::*;

pub const MIN_W: i32 = 440;
pub const MAX_W: i32 = 900;
pub const MAX_H: i32 = 980;
pub const HEAD: i32 = 40;
const TILES: i32 = 82;
const FOOT: i32 = 33;
const ROW: i32 = 28;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Area {
    pub fn has(&self, x: i32, y: i32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Knob {
    Width,
    Scale,
    Columns,
    Rows,
    Button,
    Text,
    Opacity,
}
pub const KNOBS: [(Knob, &str); 7] = [
    (Knob::Width, "Ширина"),
    (Knob::Scale, "Масштаб"),
    (Knob::Columns, "Колонок"),
    (Knob::Rows, "Рядов"),
    (Knob::Button, "Высота"),
    (Knob::Text, "Текст"),
    (Knob::Opacity, "Видимость"),
];
impl Knob {
    /// Lowest and highest value and the step of the − and + buttons.
    pub fn range(self) -> (i32, i32, i32) {
        match self {
            Knob::Width => (MIN_W, MAX_W, 10),
            Knob::Scale => (80, 160, 5),
            Knob::Columns | Knob::Rows => (1, 8, 1),
            Knob::Button => (28, 56, 2),
            Knob::Text => (80, 150, 5),
            Knob::Opacity => (30, 100, 5),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flag {
    Timer,
    Preview,
    Commands,
    Punish,
}
pub const FLAGS: [(Flag, &str); 4] = [
    (Flag::Timer, "Таймер"),
    (Flag::Preview, "Просмотр"),
    (Flag::Commands, "Команды"),
    (Flag::Punish, "Санкции"),
];
pub const SHOW: [(&str, &str); 4] = [
    ("reports", "В обращениях"),
    ("panel", "С панелью"),
    ("always", "Всегда в игре"),
    ("hotkey", "По клавише"),
];
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Drag,
    Gear,
    Menu,
    Fold,
    Tab(usize),
    Tile(usize),
    Add,
    Preview,
    Prev,
    Next,
    Group,
    Id,
    Timer,
    Find,
    Name(Knob),
    Less(Knob),
    Bar(Knob),
    More(Knob),
    Switch(Flag),
    Show,
    NewGroup,
    AutoSize,
    AutoPlace,
    Done,
    Hint,
    Corner,
}

/// Everything about the panel's appearance that can be changed in the game. The values live
/// in the settings and in the profile, the overlay sends them back as one piece.
#[derive(Clone, Debug)]
pub struct View {
    pub look: Look,
    pub scale: i32,
    pub columns: i32,
    pub opacity: i32,
    pub show: String,
}
impl View {
    pub fn of(s: &Settings, q: &Quick) -> Self {
        let mut v = Self {
            look: s.look.clone(),
            scale: (s.scale * 100.).round() as i32,
            columns: q.columns as i32,
            opacity: q.opacity,
            show: q.show.clone(),
        };
        for (k, _) in KNOBS {
            v.set(k, v.get(k))
        }
        v
    }
    pub fn put(&self, s: &mut Settings, q: &mut Quick) {
        s.look = self.look.clone();
        s.scale = self.scale as f32 / 100.;
        q.columns = self.columns.max(1) as usize;
        q.opacity = self.opacity;
        q.show = self.show.clone();
    }
    pub fn get(&self, k: Knob) -> i32 {
        match k {
            Knob::Width => self.look.width,
            Knob::Scale => self.scale,
            Knob::Columns => self.columns,
            Knob::Rows => self.look.rows,
            Knob::Button => self.look.button,
            Knob::Text => self.look.text,
            Knob::Opacity => self.opacity,
        }
    }
    pub fn set(&mut self, k: Knob, value: i32) {
        let (lo, hi, _) = k.range();
        let value = value.clamp(lo, hi);
        match k {
            Knob::Width => self.look.width = value,
            Knob::Scale => self.scale = value,
            Knob::Columns => self.columns = value,
            Knob::Rows => self.look.rows = value,
            Knob::Button => self.look.button = value,
            Knob::Text => self.look.text = value,
            Knob::Opacity => self.opacity = value,
        }
    }
    /// Value under the cursor on a slider.
    pub fn slide(&mut self, k: Knob, bar: Area, x: i32) {
        let (lo, hi, step) = k.range();
        let part = (x - bar.x).clamp(0, bar.w.max(1)) as f64 / bar.w.max(1) as f64;
        let steps = ((hi - lo) as f64 * part / step as f64).round() as i32;
        self.set(k, lo + steps * step)
    }
    pub fn flag(&self, f: Flag) -> bool {
        match f {
            Flag::Timer => self.look.timer,
            Flag::Preview => self.look.preview,
            Flag::Commands => self.look.commands,
            Flag::Punish => self.look.punish,
        }
    }
    pub fn flip(&mut self, f: Flag) {
        let v = match f {
            Flag::Timer => &mut self.look.timer,
            Flag::Preview => &mut self.look.preview,
            Flag::Commands => &mut self.look.commands,
            Flag::Punish => &mut self.look.punish,
        };
        *v = !*v
    }
    pub fn next_show(&mut self) {
        let i = SHOW.iter().position(|(k, _)| *k == self.show);
        self.show = SHOW[i.map_or(0, |i| (i + 1) % SHOW.len())].0.into()
    }
    pub fn show_name(&self) -> &'static str {
        SHOW.iter()
            .find(|(k, _)| *k == self.show)
            .unwrap_or(&SHOW[0])
            .1
    }
    /// Standard sizes with the scale picked for the height of the game window.
    pub fn auto_size(&mut self, game_h: i32) {
        let sizes = Look::default();
        self.look.width = sizes.width;
        self.look.rows = sizes.rows;
        self.look.button = sizes.button;
        self.look.text = sizes.text;
        self.columns = Quick::default().columns as i32;
        self.set(Knob::Scale, (game_h * 100 / 1080 + 2) / 5 * 5);
    }
    /// Tabs of the panel, by their permanent numbers.
    pub fn tabs(&self) -> Vec<usize> {
        (0..7)
            .filter(|i| match i {
                4 => self.look.commands,
                5 => self.look.punish,
                _ => true,
            })
            .collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Layout {
    pub w: i32,
    pub h: i32,
    pub page: usize,
    pub pages: usize,
    pub cells: Vec<(Area, Part)>,
}
impl Layout {
    pub fn at(&self, x: i32, y: i32) -> Option<(Area, Part)> {
        // Later cells lie on top.
        self.cells.iter().rev().find(|(a, _)| a.has(x, y)).copied()
    }
    pub fn area(&self, part: Part) -> Option<Area> {
        self.cells.iter().find(|(_, p)| *p == part).map(|c| c.0)
    }
}
#[derive(Clone, Copy, Default)]
pub struct Content {
    pub items: usize,
    pub page: usize,
    pub edit: bool,
    /// The open list accepts a new button.
    pub add: bool,
}
/// `limit` is the size of the game window in the panel's own units.
pub fn build(v: &View, c: Content, limit: (i32, i32)) -> Layout {
    let w = v.get(Knob::Width).min(limit.0.max(MIN_W));
    let text = v.get(Knob::Text);
    let mut cells = vec![];
    let mut put = |x, y, w, h, part| cells.push((Area { x, y, w, h }, part));
    put(0, 0, w - 152, HEAD, Part::Drag);
    put(w - 152, 0, 44, HEAD, Part::Gear);
    put(w - 108, 0, 57, HEAD, Part::Menu);
    put(w - 50, 0, 50, HEAD, Part::Fold);
    let tabs = v.tabs();
    let n = tabs.len() as i32;
    for (i, tab) in tabs.into_iter().enumerate() {
        let (l, r) = (i as i32 * w / n, (i as i32 + 1) * w / n);
        put(l, 42, r - l - 2, 32, Part::Tab(tab));
    }

    let step = v.get(Knob::Button) + 5;
    let preview = if v.look.preview {
        24 + 42 * text / 100
    } else {
        0
    };
    let edit = if c.edit { ROW * 4 + 38 * 2 + 24 } else { 0 };
    let rest = TILES + preview + FOOT + 8 + edit;
    let rows = v
        .get(Knob::Rows)
        .min((limit.1.min(MAX_H) - rest) / step)
        .max(1);
    // A narrow panel moves some of the buttons to the next row.
    let columns = v
        .get(Knob::Columns)
        .min((w - 16) / (100 * text / 100))
        .max(1);
    let per = (rows * columns) as usize;
    let count = c.items + usize::from(c.edit && c.add);
    let pages = count.div_ceil(per).max(1);
    let page = c.page.min(pages - 1);
    let cell = (w - 16) / columns;
    for i in 0..per.min(count - (page * per).min(count)) {
        let index = page * per + i;
        let (x, y) = (i as i32 % columns, i as i32 / columns);
        put(
            10 + x * cell,
            TILES + y * step,
            cell - 5,
            step - 5,
            if index < c.items {
                Part::Tile(index)
            } else {
                Part::Add
            },
        );
    }
    let mut y = TILES + rows * step;
    if preview > 0 {
        put(12, y, w - 24, preview - 4, Part::Preview);
        y += preview;
    }
    let mut parts = vec![
        (42, Part::Prev),
        (42, Part::Next),
        (0, Part::Group),
        (78, Part::Id),
    ];
    if v.look.timer {
        parts.push((78, Part::Timer))
    }
    parts.push((63, Part::Find));
    let fixed: i32 = parts.iter().map(|p| p.0 + 3).sum();
    let mut x = 9;
    for (width, part) in parts {
        let width = if width == 0 { w - 17 - fixed } else { width };
        put(x, y, width, FOOT, part);
        x += width + 3;
    }
    y += FOOT + 8;
    if c.edit {
        let half = (w - 30) / 2;
        for (i, (k, _)) in KNOBS.into_iter().enumerate() {
            let (x, y) = (10 + i as i32 % 2 * (half + 10), y + i as i32 / 2 * ROW);
            put(x, y, 72, ROW - 4, Part::Name(k));
            put(x + 72, y, 24, ROW - 4, Part::Less(k));
            put(x + 100, y, half - 128, ROW - 4, Part::Bar(k));
            put(x + half - 24, y, 24, ROW - 4, Part::More(k));
        }
        let (x, last) = (20 + half, y + 3 * ROW);
        put(x, last, half / 2 - 2, ROW - 4, Part::AutoSize);
        put(
            x + half / 2 + 2,
            last,
            half / 2 - 2,
            ROW - 4,
            Part::AutoPlace,
        );
        y += ROW * 4 + 4;
        let quarter = (w - 16) / 4;
        for (i, (f, _)) in FLAGS.into_iter().enumerate() {
            put(10 + i as i32 * quarter, y, quarter - 4, 32, Part::Switch(f));
        }
        y += 38;
        put(10, y, quarter * 2 - 4, 32, Part::Show);
        put(10 + quarter * 2, y, quarter - 4, 32, Part::NewGroup);
        put(10 + quarter * 3, y, quarter - 4, 32, Part::Done);
        y += 34;
        put(12, y, w - 40, 22, Part::Hint);
        y += 24;
        put(w - 18, y - 18, 18, 18, Part::Corner);
    }
    Layout {
        w,
        h: y,
        page,
        pages,
        cells,
    }
}
