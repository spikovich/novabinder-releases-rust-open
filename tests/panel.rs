//! The in-game panel without Windows: geometry, editing, preview and the report label.
use nova_rust::{
    edit::{self, name_group, save, take_off, Place},
    engine::*,
    layout::*,
    model::*,
};

const GAME: (i32, i32) = (1920, 1080);
fn view() -> View {
    View::of(&Settings::default(), &Quick::default())
}
fn content(items: usize, page: usize, edit: bool) -> Content {
    Content {
        items,
        page,
        edit,
        add: true,
    }
}
fn tiles(l: &Layout) -> Vec<(Area, usize)> {
    l.cells
        .iter()
        .filter_map(|(a, p)| match p {
            Part::Tile(i) => Some((*a, *i)),
            _ => None,
        })
        .collect()
}
#[test]
fn cells_fit_and_do_not_overlap() {
    let mut v = view();
    for width in [MIN_W, 510, 700, MAX_W] {
        for (columns, rows, button, text) in [(1, 1, 28, 80), (2, 4, 39, 100), (8, 8, 56, 150)] {
            for (edit, preview, timer) in [
                (false, true, true),
                (true, true, false),
                (true, false, true),
            ] {
                v.set(Knob::Width, width);
                v.set(Knob::Columns, columns);
                v.set(Knob::Rows, rows);
                v.set(Knob::Button, button);
                v.set(Knob::Text, text);
                v.look.preview = preview;
                v.look.timer = timer;
                let l = build(&v, content(100, 0, edit), GAME);
                assert_eq!(l.w, width);
                assert!(l.h <= MAX_H, "{} is too high", l.h);
                for (i, (a, part)) in l.cells.iter().enumerate() {
                    assert!(a.w > 8 && a.h > 8, "{part:?} {a:?}");
                    assert!(a.x >= 0 && a.y >= 0 && a.x + a.w <= l.w && a.y + a.h <= l.h);
                    assert_eq!(l.at(a.x + a.w / 2, a.y + a.h / 2), Some((*a, *part)));
                    for (b, other) in &l.cells[i + 1..] {
                        let apart = a.x + a.w <= b.x
                            || b.x + b.w <= a.x
                            || a.y + a.h <= b.y
                            || b.y + b.h <= a.y;
                        assert!(apart, "{part:?} {a:?} covers {other:?} {b:?}");
                    }
                }
            }
        }
    }
}
#[test]
fn pages_show_every_button_once() {
    let v = view();
    let first = build(&v, content(19, 0, false), GAME);
    assert_eq!(first.pages, 3);
    let mut seen = vec![];
    for page in 0..first.pages {
        seen.extend(
            tiles(&build(&v, content(19, page, false), GAME))
                .iter()
                .map(|t| t.1),
        );
    }
    assert_eq!(seen, (0..19).collect::<Vec<_>>());
    // A page that no longer exists is replaced by the last one.
    assert_eq!(build(&v, content(3, 9, false), GAME).page, 0);
    let empty = build(&v, content(0, 0, false), GAME);
    assert!(tiles(&empty).is_empty() && empty.pages == 1);
    assert!(empty.area(Part::Add).is_none());
    // The button for adding gets a page of its own when the last one is full.
    let full = build(&v, content(8, 1, true), GAME);
    assert_eq!((full.pages, full.page), (2, 1));
    assert!(tiles(&full).is_empty() && full.area(Part::Add).is_some());
}
#[test]
fn narrow_panel_and_small_game_window() {
    let mut v = view();
    v.set(Knob::Columns, 8);
    let row = |v: &View| {
        tiles(&build(v, content(8, 0, false), GAME))
            .iter()
            .filter(|t| t.0.y == 82)
            .count()
    };
    v.set(Knob::Width, MAX_W);
    assert_eq!(row(&v), 8);
    v.set(Knob::Width, 510);
    assert_eq!(row(&v), 4);
    v.set(Knob::Rows, 8);
    let small = build(&v, content(100, 0, true), (1024, 576));
    assert!(small.h <= 576, "{}", small.h);
    assert!(!tiles(&small).is_empty());
}
#[test]
fn hidden_tabs_and_parts() {
    let mut v = view();
    assert_eq!(v.tabs(), [0, 1, 2, 3, 4, 5, 6]);
    v.flip(Flag::Commands);
    v.flip(Flag::Punish);
    v.flip(Flag::Timer);
    v.flip(Flag::Preview);
    assert_eq!(v.tabs(), [0, 1, 2, 3, 6]);
    let l = build(&v, content(4, 0, false), GAME);
    for part in [
        Part::Tab(4),
        Part::Tab(5),
        Part::Timer,
        Part::Preview,
        Part::Done,
    ] {
        assert!(l.area(part).is_none(), "{part:?}");
    }
}
#[test]
fn sliders_cover_the_range() {
    let bar = Area {
        x: 100,
        y: 0,
        w: 90,
        h: 24,
    };
    for (k, _) in KNOBS {
        let (lo, hi, step) = k.range();
        let mut v = view();
        v.slide(k, bar, -500);
        assert_eq!(v.get(k), lo);
        v.slide(k, bar, 5000);
        assert_eq!(v.get(k), hi);
        v.slide(k, bar, 145);
        assert!((v.get(k) - lo) % step == 0 && v.get(k) > lo && v.get(k) < hi);
        v.set(k, hi + step);
        assert_eq!(v.get(k), hi);
    }
}
#[test]
fn view_survives_settings_and_bad_values() {
    let mut s = Settings::default();
    let mut q = Quick::default();
    let mut v = View::of(&s, &q);
    v.set(Knob::Scale, 125);
    v.set(Knob::Width, 640);
    v.set(Knob::Columns, 6);
    v.next_show();
    v.put(&mut s, &mut q);
    assert_eq!(
        (s.scale, s.look.width, q.columns, q.show.as_str()),
        (1.25, 640, 6, "panel")
    );
    let json = serde_json::to_string(&s).unwrap();
    let back: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(View::of(&back, &q).get(Knob::Width), 640);
    // Settings written before this version have no "look".
    let old: Settings = serde_json::from_str(r#"{"scale":1.2}"#).unwrap();
    assert_eq!(View::of(&old, &q).get(Knob::Width), 510);
    assert!(!old.auto_report);
    let broken: Settings = serde_json::from_str(
        r#"{"scale":0.0,"look":{"width":-5,"rows":0,"button":9999,"text":0}}"#,
    )
    .unwrap();
    q.columns = 0;
    let l = build(&View::of(&broken, &q), content(5, 0, true), GAME);
    assert!(l.w >= MIN_W && !tiles(&l).is_empty());
    v.show = "unknown".into();
    v.next_show();
    assert_eq!(v.show, "reports");
}
#[test]
fn automatic_size_follows_the_game() {
    let mut v = view();
    v.set(Knob::Width, 800);
    for (h, scale) in [(1080, 100), (1440, 135), (2160, 160), (720, 80)] {
        v.auto_size(h);
        assert_eq!(
            (v.get(Knob::Scale), v.get(Knob::Width)),
            (scale, 510),
            "{h}"
        );
    }
}
#[test]
fn preview_tells_what_will_happen() {
    let mut p = Profile::standard();
    let mut b = p.get("r_taken").unwrap().clone();
    b.after = vec![p.get("act_close").unwrap().clone()];
    let mut s = Settings::default();
    let (head, body) = describe(&b, &p, &s, "");
    assert_eq!(head, "Ответ • без Enter, отправка выключена");
    assert!(body.starts_with("Здравствуйте"));
    s.send = true;
    let (head, _) = describe(&b, &p, &s, "");
    assert_eq!(head, "Ответ • отправка сразу • затем: Закрыть");
    b.send = false;
    assert_eq!(describe(&b, &p, &s, "").0, "Ответ • только вставка");
    // The preview is the text that is going to be typed, with the prefix.
    p.behavior.prefix_all = true;
    p.behavior.reply_prefix = "[A]".into();
    let body = describe(&b, &p, &s, "").1;
    let ops = plan(&b, &p, &s, "").unwrap();
    assert!(body.starts_with("[A] ") && ops.contains(&Op::Text(body, false)));
    let (_, line) = describe(p.get("c_goto").unwrap(), &p, &s, "");
    assert!(line.starts_with("/goto ["), "{line}");
    assert_eq!(
        describe(p.get("act_close").unwrap(), &p, &s, "").0,
        "Нажатие в игре"
    );
    for b in &p.buttons {
        assert!(!describe(b, &p, &s, "").0.is_empty());
    }
}
#[test]
fn edited_button_is_checked() {
    let p = Profile::standard();
    let mut b = p.get("r_taken").unwrap().clone();
    assert_eq!(edit::check(&p, "T", &b), Ok(()));
    b.hotkey = "Shift+1".into();
    assert_eq!(edit::check(&p, "T", &b), Ok(()));
    for (key, reason) in [
        ("Shift+Ж", "не распознана"),
        ("F6", "занята"),
        ("Alt+Ctrl+F8", "Метка репорта"),
        ("t", "Чат игры"),
        ("Enter", "Enter"),
    ] {
        b.hotkey = key.into();
        let e = edit::check(&p, "T", &b).unwrap_err();
        assert!(e.contains(reason), "{key}: {e}");
    }
    let mut q = p.clone();
    q.buttons
        .iter_mut()
        .find(|x| x.id == "r_wait")
        .unwrap()
        .hotkey = "Ctrl+Shift+2".into();
    b.hotkey = "Shift+Ctrl+2".into();
    assert!(edit::check(&q, "T", &b).is_err());
    b.hotkey.clear();
    b.text = " ".into();
    assert!(edit::check(&p, "T", &b).is_err());
    b.text = "текст".into();
    b.title.clear();
    assert!(edit::check(&p, "T", &b).is_err());
    let mut c = p.get("c_admin").unwrap().clone();
    c.text = "admin".into();
    assert!(edit::check(&p, "T", &c).is_err());
}
#[test]
fn editing_changes_only_what_was_edited() {
    let mut p = Profile::standard();
    let group = p.quick.groups[0].id.clone();
    let place = Place::Group(group.clone());
    let total = p.buttons.len();
    let mut b = p.get("r_taken").unwrap().clone();
    b.title = "Взял".into();
    b.send = false; // not a field of the editor
    save(&mut p, &b, &place);
    let saved = p.get("r_taken").unwrap();
    assert!(saved.title == "Взял" && saved.send);
    assert_eq!(p.buttons.len(), total);

    let new = Button {
        title: "Новый".into(),
        text: "Текст".into(),
        ..Default::default()
    };
    save(&mut p, &new, &place);
    assert_eq!(p.quick.groups[0].buttons.last(), Some(&new.id));
    take_off(&mut p, &new.id, &place);
    assert!(!p.quick.groups[0].buttons.contains(&new.id));
    assert!(p.get(&new.id).is_some(), "the button itself must stay");
    take_off(&mut p, "r_taken", &Place::All);
    assert!(p.get("r_taken").is_some());

    name_group(&mut p, &group, "Старт");
    name_group(&mut p, "new", "Жалобы");
    assert_eq!(p.quick.groups[0].title, "Старт");
    assert_eq!(p.quick.groups.last().unwrap().title, "Жалобы");
    assert_eq!(p.quick.groups.len(), 4);
}
fn picture(at: (usize, usize)) -> Vec<u32> {
    // A dark interface with yellow stripes standing for letters.
    let mut img = vec![0x20242c; SCAN_W * SCAN_H];
    for y in 4..14 {
        for x in (6..58).step_by(4) {
            img[(at.1 + y) * SCAN_W + at.0 + x] = 0xfac832;
            img[(at.1 + y) * SCAN_W + at.0 + x + 1] = 0xfac832;
        }
    }
    img
}
#[test]
fn label_is_found_by_sample_and_by_colour() {
    let img = picture((80, 20));
    let (x, y) = find_patch(&img, None).unwrap();
    let mut sample: Patch = [0; N];
    for (i, c) in sample.iter_mut().enumerate() {
        *c = img[(20 + i / W) * SCAN_W + 80 + i % W];
    }
    assert!(valid_patch(&sample));
    assert!(x.abs_diff(80) <= 8 && y.abs_diff(20) <= 6, "{x} {y}");
    assert_eq!(find_patch(&img, Some(&sample)), Some((80, 20)));
    assert_eq!(find_patch(&picture((30, 8)), Some(&sample)), Some((30, 8)));
    let empty = vec![0x20242c; SCAN_W * SCAN_H];
    assert_eq!(find_patch(&empty, None), None);
    assert_eq!(find_patch(&empty, Some(&sample)), None);
    assert_eq!(find_patch(&img[1..], None), None);
}
#[test]
fn label_moves_with_the_close_button() {
    let p = Profile::standard();
    let old = (1920, 1080);
    let new = (2560, 1440);
    let close = |s: (i32, i32)| spot(&p, "menu_close", s.0, s.1).unwrap();
    let label = (close(old).0 - 20, close(old).1 + 3);
    let moved = label_after_resize(&p, label, old, new).unwrap();
    assert_eq!(moved, (close(new).0 - 20, close(new).1 + 3));
    // A label far from the button, or a window without known positions.
    assert_eq!(label_after_resize(&p, (5, 5), old, new), None);
    assert_eq!(label_after_resize(&p, label, old, (800, 500)), None);
}
