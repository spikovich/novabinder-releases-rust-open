//! Оформление окна настроек: шрифты, палитра и общие элементы.
//! Страницы в desk.rs не задают цвета и отступы сами, всё берётся отсюда.
use egui::{
    self as e, vec2, Align, Align2, Color32 as Col, CornerRadius, FontFamily, FontId, Layout,
    Margin, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use std::{ops::RangeInclusive, path::Path, sync::Arc};

pub const BG: Col = Col::from_rgb(20, 21, 25);
pub const SIDE: Col = Col::from_rgb(15, 16, 19);
pub const CARD: Col = Col::from_rgb(27, 29, 34);
pub const FIELD: Col = Col::from_rgb(18, 19, 23);
pub const LINE: Col = Col::from_rgb(43, 46, 54);
pub const CTRL: Col = Col::from_rgb(40, 43, 51);
pub const HOVER: Col = Col::from_rgb(51, 55, 65);
pub const TEXT: Col = Col::from_rgb(230, 232, 236);
pub const MUTED: Col = Col::from_rgb(146, 153, 166);
pub const WARN: Col = Col::from_rgb(246, 196, 94);
/// Высота однострочного элемента: кнопки, поля и списки стоят на одной линии.
pub const H: f32 = 32.;
/// Ширина колонки с подписями в формах.
const LABEL: f32 = 130.;
/// Ширина правой колонки в строках настроек.
const CONTROL: f32 = 300.;

/// Значки из assets/icons.ttf (подмножество Phosphor Icons, MIT).
pub mod icon {
    pub const HOME: &str = "\u{E2C2}";
    pub const REPLY: &str = "\u{E17A}";
    pub const ACTION: &str = "\u{E7C8}";
    pub const COMMAND: &str = "\u{EAE8}";
    pub const PUNISH: &str = "\u{E3DE}";
    pub const PANEL: &str = "\u{E464}";
    pub const POINT: &str = "\u{E1D6}";
    pub const WORK: &str = "\u{E434}";
    pub const LOOK: &str = "\u{E6C8}";
    pub const NOTE: &str = "\u{E348}";
    pub const QUEUE: &str = "\u{EADC}";
    pub const LOGIN: &str = "\u{E428}";
    pub const STATS: &str = "\u{E150}";
    pub const LOG: &str = "\u{E2F2}";
    pub const USER: &str = "\u{E4C4}";
    pub const SEARCH: &str = "\u{E30C}";
    pub const WARN: &str = "\u{E4E0}";
    pub const PLUS: &str = "\u{E3D4}";
    pub const CLOSE: &str = "\u{E4F6}";
    pub const LEFT: &str = "\u{E138}";
}

const BOLD: &str = "bold";

/// Системный Segoe UI читается с диска, поэтому EXE от него не растёт.
/// Если файла нет, остаётся встроенный шрифт egui.
pub fn install(ctx: &e::Context, dir: &Path) {
    let done = e::Id::new("kit-fonts");
    if ctx.data_mut(|d| std::mem::replace(d.get_temp_mut_or_default::<bool>(done), true)) {
        return;
    }
    let mut f = e::FontDefinitions::default();
    let mut add = |name: &str, data: e::FontData| {
        f.font_data.insert(name.into(), Arc::new(data));
    };
    let mut regular = Vec::new();
    let mut bold = Vec::new();
    if let Ok(x) = std::fs::read(dir.join("segoeui.ttf")) {
        add("segoe", e::FontData::from_owned(x));
        regular.push("segoe".to_owned());
    }
    if let Ok(x) = std::fs::read(dir.join("seguisb.ttf")) {
        add("segoe-bold", e::FontData::from_owned(x));
        bold.push("segoe-bold".to_owned());
    }
    add(
        "icons",
        e::FontData::from_static(include_bytes!("../assets/icons.ttf")).tweak(e::FontTweak {
            scale: 1.15,
            y_offset_factor: 0.09,
            ..Default::default()
        }),
    );
    // Значки идут раньше запасных шрифтов: у тех заняты те же коды.
    regular.push("icons".into());
    let main = f.families.entry(FontFamily::Proportional).or_default();
    main.splice(0..0, regular);
    bold.extend(main.iter().cloned());
    f.families.insert(FontFamily::Name(BOLD.into()), bold);
    ctx.set_fonts(f);
}

/// До первого кадра с новыми шрифтами семейства bold ещё нет, а egui на
/// неизвестное семейство паникует. Поэтому проверяем.
fn bold(ctx: &e::Context, size: f32) -> FontId {
    let family = FontFamily::Name(BOLD.into());
    if ctx.fonts(|f| f.lock().fonts.definitions().families.contains_key(&family)) {
        FontId::new(size, family)
    } else {
        FontId::proportional(size)
    }
}

pub fn style(ctx: &e::Context, ac: Col) {
    let head = bold(ctx, 17.);
    let mut v = e::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1_f32, LINE);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = FIELD;
    v.faint_bg_color = Col::from_rgb(24, 26, 31);
    v.hyperlink_color = ac;
    // Выделение — слабая заливка и цветной текст: контраст не зависит от темы.
    v.selection.bg_fill = mix(CARD, ac, 0.20);
    v.selection.stroke = Stroke::new(1_f32, ac);
    v.slider_trailing_fill = true;
    v.handle_shape = e::style::HandleShape::Circle;
    let w = &mut v.widgets;
    for (state, fill, line, text) in [
        (&mut w.noninteractive, CARD, LINE, TEXT),
        (&mut w.inactive, CTRL, Col::from_rgb(60, 64, 75), TEXT),
        (&mut w.hovered, HOVER, Col::from_rgb(72, 77, 90), Col::WHITE),
        (&mut w.active, mix(CTRL, ac, 0.25), ac, Col::WHITE),
        (&mut w.open, HOVER, LINE, Col::WHITE),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1_f32, line);
        state.fg_stroke = Stroke::new(1_f32, text);
        state.corner_radius = CornerRadius::same(7);
        state.expansion = 0.;
    }
    ctx.style_mut(|s| {
        s.visuals = v;
        s.spacing.button_padding = vec2(12., 6.);
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.interact_size.y = H;
        s.spacing.window_margin = Margin::same(16);
        s.spacing.slider_width = 190.;
        s.spacing.slider_rail_height = 5.;
        s.spacing.icon_width = 18.;
        s.spacing.icon_width_inner = 11.;
        s.spacing.icon_spacing = 8.;
        s.spacing.scroll = e::style::ScrollStyle::thin();
        for (k, size) in [
            (e::TextStyle::Body, 14.),
            (e::TextStyle::Button, 14.),
            (e::TextStyle::Small, 12.),
        ] {
            s.text_styles.insert(k, FontId::proportional(size));
        }
        s.text_styles.insert(e::TextStyle::Heading, head);
        s.text_styles
            .insert(e::TextStyle::Monospace, FontId::monospace(13.));
    });
}

pub fn mix(a: Col, b: Col, t: f32) -> Col {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Col::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
fn accent(ui: &Ui) -> Col {
    ui.visuals().hyperlink_color
}
pub fn strong(ui: &Ui, s: impl Into<String>, size: f32) -> RichText {
    RichText::new(s).font(bold(ui.ctx(), size))
}
pub fn hint(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(MUTED).size(13.));
}

/// Главная кнопка. На экране она должна быть одна.
pub fn primary(ui: &mut Ui, label: &str) -> bool {
    let ac = accent(ui);
    let text = strong(ui, label, 14.).color(Col::from_rgb(12, 18, 20));
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        w.inactive.weak_bg_fill = ac;
        w.hovered.weak_bg_fill = mix(ac, Col::WHITE, 0.2);
        w.active.weak_bg_fill = mix(ac, Col::BLACK, 0.15);
        for s in [&mut w.inactive, &mut w.hovered, &mut w.active] {
            s.bg_stroke = Stroke::NONE;
        }
        ui.add(e::Button::new(text).min_size(vec2(96., H)))
    })
    .inner
    .clicked()
}

pub fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    e::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1_f32, LINE))
        .inner_margin(Margin::symmetric(18, 14))
        .corner_radius(12)
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        });
    ui.add_space(6.);
}
pub fn titled(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    card(ui, |ui| {
        ui.heading(title);
        ui.add_space(2.);
        body(ui)
    })
}

/// Предупреждение на подложке вместо жёлтой строки среди текста.
pub fn warn(ui: &mut Ui, s: impl Into<String>) {
    e::Frame::new()
        .fill(mix(CARD, WARN, 0.10))
        .stroke(Stroke::new(1_f32, mix(CARD, WARN, 0.35)))
        .inner_margin(Margin::symmetric(12, 8))
        .corner_radius(8)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icon::WARN).color(WARN).size(16.));
                ui.add(e::Label::new(RichText::new(s).color(WARN)).wrap());
            });
        });
}

fn line_edit(ui: &mut Ui, s: &mut String, width: f32, hint: &str) -> Response {
    ui.add(
        e::TextEdit::singleline(s)
            .hint_text(hint)
            .margin(Margin::symmetric(10, 7))
            .desired_width((width - 20.).max(40.)),
    )
}
/// Поле с подписью. Подписи стоят колонкой, поэтому поля выровнены по левому краю.
pub fn text(ui: &mut Ui, label: &str, s: &mut String) {
    ui.horizontal(|ui| {
        caption(ui, label);
        let w = ui.available_width().min(420.);
        line_edit(ui, s, w, "");
    });
}
pub fn caption(ui: &mut Ui, label: &str) {
    ui.allocate_ui_with_layout(vec2(LABEL, H), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_width(LABEL);
        ui.add(e::Label::new(RichText::new(label).color(MUTED)).wrap());
    });
}
pub fn search(ui: &mut Ui, s: &mut String, width: f32, hint: &str) -> Response {
    line_edit(ui, s, width, &format!("{}  {hint}", icon::SEARCH))
}

/// Строка настройки: название и пояснение слева, элемент управления справа.
fn row<T>(ui: &mut Ui, label: &str, note: &str, body: impl FnOnce(&mut Ui) -> T) -> T {
    ui.horizontal(|ui| {
        let full = ui.available_width();
        let right = CONTROL.min(full * 0.55);
        let left = full - right - ui.spacing().item_spacing.x;
        ui.allocate_ui_with_layout(vec2(left, H), Layout::top_down(Align::Min), |ui| {
            ui.set_min_width(left);
            ui.spacing_mut().item_spacing.y = 1.;
            if note.is_empty() {
                ui.add_space(6.);
            }
            ui.label(label);
            if !note.is_empty() {
                ui.label(RichText::new(note).color(MUTED).size(12.5));
            }
        });
        ui.allocate_ui_with_layout(vec2(right, H), Layout::right_to_left(Align::Center), body)
            .inner
    })
    .inner
}
pub fn field(ui: &mut Ui, label: &str, note: &str, s: &mut String) {
    row(ui, label, note, |ui| {
        let w = ui.available_width();
        line_edit(ui, s, w, "");
    })
}
pub fn choice(ui: &mut Ui, label: &str, note: &str, key: &mut String, items: &[(&str, &str)]) {
    row(ui, label, note, |ui| pick(ui, key, items))
}
pub fn slide<N: e::emath::Numeric>(
    ui: &mut Ui,
    label: &str,
    suffix: &str,
    v: &mut N,
    range: RangeInclusive<N>,
) {
    row(ui, label, "", |ui| {
        // Число прижато к правому краю, дорожки начинаются на одной вертикали.
        ui.add_sized(
            [84., H],
            e::DragValue::new(v)
                .range(range.clone())
                .suffix(suffix.to_owned()),
        );
        ui.spacing_mut().interact_size.y = 22.;
        ui.add(e::Slider::new(v, range).show_value(false));
    });
}
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str, note: &str) -> Response {
    row(ui, label, note, |ui| toggle(ui, on, label))
}
fn toggle(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(40., 22.), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| e::WidgetInfo::selected(e::WidgetType::Checkbox, ui.is_enabled(), *on, label));
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(r.id, *on);
        let off = if r.hovered() { HOVER } else { CTRL };
        let ring = if r.has_focus() { accent(ui) } else { LINE };
        ui.painter().rect(
            rect,
            CornerRadius::same(11),
            mix(off, accent(ui), t),
            Stroke::new(1. - t, ring),
            StrokeKind::Inside,
        );
        let x = e::lerp(rect.left() + 11.0..=rect.right() - 11., t);
        ui.painter().circle_filled(
            e::pos2(x, rect.center().y),
            7.5,
            mix(MUTED, Col::from_rgb(12, 18, 20), t),
        );
    }
    r.on_hover_cursor(e::CursorIcon::PointingHand)
}

pub fn pick(ui: &mut Ui, key: &mut String, items: &[(&str, &str)]) {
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

/// Строка меню или списка: значок, название слева, мелкая подпись справа.
pub fn item(ui: &mut Ui, on: bool, icon: &str, label: &str, side: &str) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), H), Sense::click());
    r.widget_info(|| {
        e::WidgetInfo::selected(e::WidgetType::SelectableLabel, ui.is_enabled(), on, label)
    });
    if ui.is_rect_visible(rect) {
        let ac = accent(ui);
        if on || r.hovered() || r.has_focus() {
            let fill = if on {
                ui.visuals().selection.bg_fill
            } else {
                CTRL
            };
            ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
        }
        let color = if on { ac } else { TEXT };
        let mut x = rect.left() + 10.;
        if !icon.is_empty() {
            ui.painter().text(
                e::pos2(x, rect.center().y),
                Align2::LEFT_CENTER,
                icon,
                FontId::proportional(16.),
                if on { ac } else { MUTED },
            );
            x += 28.;
        }
        let mut end = rect.right() - 10.;
        if !side.is_empty() {
            let g = line(ui, side, FontId::proportional(12.), MUTED, 90.);
            end -= g.size().x;
            let y = rect.center().y - g.size().y / 2.;
            ui.painter().galley(e::pos2(end, y), g, MUTED);
            end -= 8.;
        }
        let font = if on {
            bold(ui.ctx(), 14.)
        } else {
            FontId::proportional(14.)
        };
        let g = line(ui, label, font, color, end - x);
        let y = rect.center().y - g.size().y / 2.;
        ui.painter().galley(e::pos2(x, y), g, color);
    }
    r.on_hover_cursor(e::CursorIcon::PointingHand)
}
/// Одна строка с многоточием, если текст не помещается.
fn line(ui: &Ui, s: &str, font: FontId, color: Col, width: f32) -> Arc<e::Galley> {
    let mut job = e::text::LayoutJob::simple_singleline(s.into(), font, color);
    job.wrap = e::text::TextWrapping::truncate_at_width(width.max(10.));
    ui.fonts(|f| f.layout_job(job))
}

pub fn tabs(ui: &mut Ui, now: &mut usize, names: &[&str]) {
    e::Frame::new()
        .fill(FIELD)
        .stroke(Stroke::new(1_f32, LINE))
        .inner_margin(3)
        .corner_radius(9)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                for (i, t) in names.iter().enumerate() {
                    ui.selectable_value(now, i, *t);
                }
            });
        });
}

pub enum Chip {
    Left,
    Remove,
}
/// Кнопка на доске: «сдвинуть», название и «убрать» одним элементом.
pub fn chip(ui: &mut Ui, label: &str, first: bool) -> Option<Chip> {
    let font = FontId::proportional(14.);
    let g = line(ui, label, font, TEXT, 260.);
    let side = 26.;
    let left = if first { 10. } else { side };
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + left + side + 2., H), Sense::hover());
    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        CTRL,
        Stroke::new(1_f32, LINE),
        StrokeKind::Inside,
    );
    let y = rect.center().y - g.size().y / 2.;
    ui.painter().galley(e::pos2(rect.left() + left, y), g, TEXT);
    let mut out = None;
    let key = |ui: &mut Ui, name: &str, zone: Rect, icon: &str, tip: &str| {
        let z = ui
            .interact(zone, r.id.with(name), Sense::click())
            .on_hover_text(tip)
            .on_hover_cursor(e::CursorIcon::PointingHand);
        z.widget_info(|| {
            let name = format!("{tip}: {label}");
            e::WidgetInfo::labeled(e::WidgetType::Button, ui.is_enabled(), name)
        });
        ui.painter().text(
            zone.center(),
            Align2::CENTER_CENTER,
            icon,
            FontId::proportional(12.),
            if z.hovered() { accent(ui) } else { MUTED },
        );
        z.clicked()
    };
    let size = Vec2::new(side, H);
    if !first
        && key(
            ui,
            "l",
            Rect::from_min_size(rect.min, size),
            icon::LEFT,
            "Сдвинуть влево",
        )
    {
        out = Some(Chip::Left);
    }
    let zone = Rect::from_min_size(rect.right_top() - vec2(side, 0.), size);
    if key(ui, "x", zone, icon::CLOSE, "Убрать") {
        out = Some(Chip::Remove);
    }
    out
}

/// Плитка с крупным числом. Нажимается, если clickable.
pub fn tile(ui: &mut Ui, icon: &str, value: &str, label: &str, clickable: bool) -> bool {
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 72.), sense);
    r.widget_info(|| {
        let name = format!("{label}: {value}");
        e::WidgetInfo::labeled(e::WidgetType::Button, ui.is_enabled(), name)
    });
    let hot = clickable && (r.hovered() || r.has_focus());
    ui.painter().rect(
        rect,
        CornerRadius::same(10),
        if hot { CTRL } else { CARD },
        Stroke::new(1_f32, LINE),
        StrokeKind::Inside,
    );
    let x = rect.left() + 16.;
    ui.painter().text(
        e::pos2(x, rect.top() + 26.),
        Align2::LEFT_CENTER,
        value,
        bold(ui.ctx(), 22.),
        TEXT,
    );
    ui.painter().text(
        e::pos2(x, rect.top() + 51.),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.),
        MUTED,
    );
    if !icon.is_empty() {
        ui.painter().text(
            e::pos2(rect.right() - 16., rect.top() + 26.),
            Align2::RIGHT_CENTER,
            icon,
            FontId::proportional(20.),
            if hot { accent(ui) } else { MUTED },
        );
    }
    r.clicked()
}
pub fn progress(ui: &mut Ui, part: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 6.), Sense::hover());
    let part = if part.is_finite() {
        part.clamp(0., 1.)
    } else {
        0.
    };
    ui.painter().rect_filled(rect, CornerRadius::same(3), CTRL);
    if part > 0. {
        let mut done = rect;
        done.set_width((rect.width() * part).max(6.));
        ui.painter()
            .rect_filled(done, CornerRadius::same(3), accent(ui));
    }
}

/// Сочетание клавиш плашками и пояснение к нему.
pub fn keys(ui: &mut Ui, combo: &[&str], note: &str) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            vec2(150., 24.),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.set_min_width(150.);
                ui.spacing_mut().item_spacing.x = 4.;
                for k in combo {
                    e::Frame::new()
                        .fill(CTRL)
                        .stroke(Stroke::new(1_f32, LINE))
                        .inner_margin(Margin::symmetric(7, 2))
                        .corner_radius(5)
                        .show(ui, |ui| ui.label(RichText::new(*k).size(12.)));
                }
            },
        );
        ui.add(e::Label::new(RichText::new(note).color(MUTED).size(13.)).wrap());
    });
}
