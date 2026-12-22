use nova_rust::{
    bridge::*, completion::Completion, desk::*, engine::*, kit, model::*, prompt::Prompt,
    storage::*,
};
use std::fs;
fn root() -> std::path::PathBuf {
    std::env::temp_dir().join(uid())
}
#[test]
fn catalog() {
    let p = Profile::standard();
    for (k, n) in [("reply", 18), ("command", 68), ("punish", 5), ("click", 6)] {
        assert_eq!(p.buttons.iter().filter(|x| x.kind == k).count(), n)
    }
    for b in &p.buttons {
        assert!(p.get(&b.id).is_some());
    }
}
fn complete(p: &Profile, text: &str) -> Completion {
    let mut list = Completion::default();
    for ch in text.chars() {
        assert!(list.input(ch, p));
    }
    list
}
#[test]
fn completions_follow_profile_without_duplicates() {
    let mut p = Profile::standard();
    assert_eq!(complete(&p, "/").matches().len(), 68);
    p.buttons.push(Button {
        text: "/test_42".into(),
        kind: "command".into(),
        ..Default::default()
    });
    let mut c = complete(&p, "/TeSt_4");
    assert_eq!(c.accept(0).as_deref(), Some("2"));
    assert!(c.accept(0).is_none());
    assert!(serde_json::from_str::<Settings>("{}").unwrap().autocomplete);
}
#[test]
fn completion_appends_only_missing_part() {
    let p = Profile::standard();
    let mut c = complete(&p, "/go");
    assert_eq!(
        c.matches()
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["/goto", "/gotoveh"]
    );
    assert_eq!(c.accept(0).as_deref(), Some("to "));
    assert_eq!(c.syntax(), Some("/goto [ID игрока]"));
    assert!(c.matches().is_empty());
    assert!(!c.input('2', &p));
    let mut c = complete(&p, "/admin");
    assert_eq!(c.matches()[0].name, "/admin");
    assert_eq!(c.accept(0).as_deref(), Some(""));
}
#[test]
fn completion_typo_and_selection() {
    let p = Profile::standard();
    let mut c = complete(&p, "/goxx");
    assert!(c.matches().is_empty());
    assert!(c.accept(0).is_none());
    assert!(c.input('\u{8}', &p) && c.input('\u{8}', &p));
    c.step(-1);
    assert_eq!(c.selected(), 1);
    c.step(1);
    assert_eq!(c.selected(), 0);
    assert_eq!(c.accept(1).as_deref(), Some("toveh "));
    let mut c = complete(&p, "/");
    c.step(6);
    assert_eq!(c.first(), 5);
    assert!(c.input('\u{8}', &p));
    assert!(!c.visible());
}
#[test]
fn completion_stops_before_messages_and_arguments() {
    let p = Profile::standard();
    let mut c = Completion::default();
    assert!(!c.input('п', &p));
    assert!(!c.visible());
    let mut c = complete(&p, "/mute ");
    assert_eq!(c.syntax(), Some("/mute [ID игрока] [Минуты] [Причина]"));
    assert!(!c.input('7', &p));
    assert!(c.accept(0).is_none());
    assert!(!complete(&p, "/mu").input(' ', &p));
}
#[test]
fn completion_drops_arguments_and_actions_in_custom_buttons() {
    let mut p = Profile::default();
    for text in ["/test 123", "/bad!test", "/go\n/quit", "other"] {
        p.buttons.push(Button {
            text: text.into(),
            kind: "command".into(),
            send: true,
            after: vec![Button::default()],
            ..Default::default()
        });
    }
    assert_eq!(complete(&p, "/t").accept(0).as_deref(), Some("est "));
    assert!(complete(&p, "/b").matches().is_empty());
    assert!(complete(&p, "/go").matches().is_empty());
}
#[test]
fn all_commands() {
    let mut p = Profile::standard();
    for b in &mut p.buttons {
        if b.kind == "command" || b.kind == "punish" {
            for a in &mut b.params {
                a.value = "14".into()
            }
            assert!(compose(b, false).unwrap()[0].starts_with('/'));
        }
    }
}
#[test]
fn unicode() {
    let mut p = Profile::standard();
    p.behavior.admin_name = "Артём".into();
    assert_eq!(
        render("Привет {админ}, {id}", &p, "555"),
        "Привет Артём, 555"
    )
}
#[test]
fn extras() {
    let s=br#"{"buttons":[{"id":"k","title":"Test","look":{"x":1}}],"quick":{"custom":123},"new_feature":42}"#;
    let p = parse(s).unwrap();
    let q = parse(&json(&p).unwrap()).unwrap();
    assert_eq!(q.extra["new_feature"], 42);
    assert_eq!(q.quick.extra["custom"], 123);
    assert_eq!(q.buttons[0].extra["look"]["x"], 1)
}
#[test]
fn nb1() {
    let p = Profile::standard();
    let key = code(&p).unwrap();
    assert!(key.starts_with("NB1:"));
    assert_eq!(
        json(&p).unwrap(),
        json(&parse(key.as_bytes()).unwrap()).unwrap()
    )
}
#[test]
fn bad_data() {
    for x in [
        "{}",
        "NB1:bad",
        "[]",
        r#"{"buttons":[],"schema":99}"#,
        r#"{"buttons":[{"id":"k"},{"id":"k"}]}"#,
    ] {
        assert!(parse(x.as_bytes()).is_err())
    }
}
#[test]
fn profile_roundtrip() {
    let mut d = Data::default();
    d.pm().buttons[0].steps.push(Step {
        r#type: "key".into(),
        key: "Enter".into(),
        ..Step::default()
    });
    let x = json(d.p()).unwrap();
    assert_eq!(parse(&x).unwrap().buttons[0].steps[0].r#type, "key");
}
#[test]
fn recovery() {
    let dir = root();
    let mut d = Data::default();
    save(&dir, &d).unwrap();
    d.pm().name = "next".into();
    save(&dir, &d).unwrap();
    fs::write(dir.join("state.json"), "oops").unwrap();
    assert_eq!(load(&dir).unwrap().p().name, "Стандартный");
    fs::remove_dir_all(dir).unwrap()
}
#[test]
fn archive() {
    let dir = root();
    let mut d = Data::default();
    d.notes.push(Note::default());
    let path = backup(&dir, &d).unwrap();
    let Import::Whole(b) = import(&path).unwrap() else {
        panic!()
    };
    assert_eq!(b.notes.len(), 1);
    assert_eq!(b.p().id, d.p().id);
    fs::remove_dir_all(dir).unwrap()
}
#[test]
fn queue_check() {
    assert_eq!(queue("/a 1\n/a 1\ntext\n > /b 2\n/"), vec!["/a 1", "/b 2"])
}
#[test]
fn keys() {
    assert_eq!(parse_key("ctrl + Alt + F8"), Some(vec![17, 18, 119]));
    assert_eq!(parse_key("Ctrl+"), None);
    assert!(parse_key("ctrl+ctrl+X").is_none());
    assert_eq!(parse_key("MouseMiddle"), Some(vec![4]))
}
#[test]
fn gta_process_names() {
    for name in ["GTA5.exe", "gta5.EXE", "GTA5_Enhanced.exe"] {
        assert!(gta_executable(name));
    }
    for name in [
        "GTAVLauncher.exe",
        "ragemp_game_ui.exe",
        "NotGTA5.exe",
        "GTA5.exe.bak",
        "NovaRust.exe",
    ] {
        assert!(!gta_executable(name));
    }
}
#[test]
fn manual_bind_does_not_disable_on_modifier_release() {
    let mut keys = ["Ctrl+Alt+F6", "Ctrl+F6", "F6"].map(|s| (parse_key(s).unwrap(), false));
    let mut poll = |held: &[u16]| {
        keys.each_mut()
            .map(|(key, prev)| hotkey_pressed(key, prev, |vk| held.contains(&vk)))
    };
    assert_eq!(poll(&[17, 18, 117]), [true, false, false]);
    assert_eq!(poll(&[17, 117]), [false; 3]);
    assert_eq!(poll(&[117]), [false; 3]);
    assert_eq!(poll(&[]), [false; 3]);
    assert_eq!(poll(&[117]), [false, false, true]);
}
#[test]
fn panel_stays_on_game_monitor() {
    let fit = |pos, origin| panel_position(pos, origin, (1920, 1080), (510, 350));
    assert_eq!(fit((300, 240), (0, 0)), (300, 240));
    assert_eq!(fit((18, 85), (-1920, 0)), (-1902, 85));
    assert_eq!(fit((18, 85), (1920, 100)), (1938, 185));
    assert_eq!(fit((1900, 1060), (0, 0)), (1410, 730));
    assert_eq!(
        panel_position((18, 85), (0, 0), (640, 400), (816, 560)),
        (0, 0)
    );
}
#[test]
fn coords() {
    for (w, h) in [(1024, 576), (1920, 1080), (2560, 1440), (3840, 2160)] {
        let v = positions(w, h);
        for (k, p) in v {
            if k != "header" {
                assert!(p.ready && p.x < 1. && p.y < 1. && p.x > 0. && p.y > 0.)
            }
        }
    }
}
#[test]
fn fields() {
    let mut p = Profile::standard();
    let b = p.buttons.iter_mut().find(|b| b.id == "c_goto").unwrap();
    assert!(compose(b, false).is_err());
    b.params[0].value = "123".into();
    assert_eq!(compose(b, false).unwrap(), vec!["/goto 123"]);
    b.params[0].value = "123\n/quit".into();
    assert!(compose(b, false).is_err())
}
#[test]
fn chain() {
    let p = Profile::standard();
    let mut b = p.get("c_goto").unwrap().clone();
    b.params[0].value = "44".into();
    b.chain.push(Chain {
        text: "/gethere".into(),
        keys: vec!["p0".into()],
        ..Default::default()
    });
    assert_eq!(compose(&b, false).unwrap(), vec!["/goto 44", "/gethere 44"]);
    assert!(plan(&b, &p, &Settings::default(), "").is_err());
}
#[test]
fn followup() {
    let p = Profile::standard();
    let mut b = p.buttons[0].clone();
    b.after.push(p.get("act_close").unwrap().clone());
    let mut c = Settings::default();
    let a = plan(&b, &p, &c, "").unwrap();
    assert!(!a.contains(&Op::Enter));
    assert!(!a.iter().any(|a| matches!(a, Op::Click(_))));
    c.send = true;
    let a = plan(&b, &p, &c, "").unwrap();
    assert_eq!(a.last(), Some(&Op::Click("menu_close".into())));
    assert!(a.contains(&Op::Enter))
}
#[test]
fn overflow() {
    let p = Profile::standard();
    let mut b = p.get("act_close").unwrap().clone();
    for _ in 0..6 {
        b.after.push(b.clone())
    }
    assert!(plan(&b, &p, &Settings::default(), "").is_err());
}
#[test]
fn no_unknown_steps() {
    assert!(steps(
        &[Step {
            r#type: "other".into(),
            ..Default::default()
        }],
        &Profile::default(),
        ""
    )
    .is_err())
}
#[test]
fn removal() {
    let mut p = Profile::standard();
    p.remove("r_taken");
    assert!(!p.ring.buttons.contains(&"r_taken".into()));
    assert!(!p.quick.groups[0].buttons.contains(&"r_taken".into()));
}
#[test]
fn timer() {
    let mut t = Timer::default();
    let mut c = Settings {
        minutes: 1,
        ..Default::default()
    };
    t.toggle(0);
    t.toggle(12000);
    assert_eq!(t.elapsed(22000), 12000);
    t.toggle(32000);
    assert_eq!(t.tick(80000, &c).1, true);
    assert!(!t.running);
    c.repeat = true;
    t.toggle(90000);
    assert!(t.tick(91000, &c).1);
    assert!(t.running);
    assert_eq!(t.elapsed(91000), 0);
}
fn ready() -> Gate {
    let mut g = Gate::default();
    assert_eq!(g.sample(0, Signal::Match), State::Hidden);
    assert_eq!(g.sample(120, Signal::Match), State::Ready);
    g
}
#[test]
fn loss() {
    let mut g = ready();
    assert_eq!(g.sample(240, Signal::Missing), State::Checking);
    assert_eq!(g.sample(719, Signal::Missing), State::Checking);
    assert_eq!(g.sample(720, Signal::Missing), State::Hidden)
}
#[test]
fn action_doesnt_close() {
    let mut g = ready();
    for t in 1..50 {
        assert_eq!(g.sample(t * 250, Signal::Busy), State::Checking)
    }
    assert_eq!(g.sample(13000, Signal::Match), State::Ready)
}
#[test]
fn background() {
    let mut g = ready();
    g.hold = Some(650);
    // A short loss of focus keeps the report but asks to confirm it again.
    assert_eq!(g.sample(130, Signal::Background), State::Checking);
    assert_eq!(g.sample(1000, Signal::Background), State::Checking);
    assert_eq!(g.sample(1100, Signal::Match), State::Ready);
    // Absences are not summed up.
    assert_eq!(g.sample(1200, Signal::Background), State::Checking);
    assert_eq!(g.sample(2699, Signal::Background), State::Checking);
    assert_eq!(g.sample(2700, Signal::Background), State::Hidden);
    assert_eq!(g.sample(2800, Signal::Match), State::Hidden);
    assert_eq!(g.sample(2900, Signal::Match), State::Ready);
    assert_eq!(g.hold, Some(650))
}
#[test]
fn background_does_not_open_panel() {
    let mut g = Gate::default();
    assert_eq!(g.sample(0, Signal::Match), State::Hidden);
    assert_eq!(g.sample(120, Signal::Background), State::Hidden);
    assert_eq!(g.sample(240, Signal::Match), State::Hidden);
}
#[test]
fn patches() {
    let y = [0xfabe32; N];
    assert!(valid_patch(&y));
    assert!(!matches_patch(&y, &[0x110023; N]));
    assert!(matches_patch(&y, &y));
}
#[test]
fn pages() {
    let dir = root();
    let mut ui = Desk::new(Data::default(), dir.clone());
    let ctx = egui::Context::default();
    for page in 0..PAGES.len() {
        ui.page = page;
        for _ in 0..2 {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1190., 820.),
                    )),
                    ..Default::default()
                },
                |ctx| ui.frame(ctx),
            );
            assert!(!output.shapes.is_empty());
        }
    }
    let _ = fs::remove_dir_all(dir);
}
/// Кадр интерфейса с щелчком в точке, если она задана.
fn kit_frame(ctx: &egui::Context, click: Option<egui::Pos2>, mut ui: impl FnMut(&mut egui::Ui)) {
    let mut events = vec![];
    if let Some(pos) = click {
        events.push(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            });
        }
    }
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(600., 200.),
        )),
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |x| ui(x));
    });
}
#[test]
fn kit_switch_and_chip_react_to_clicks() {
    let ctx = egui::Context::default();
    let (mut on, mut spot) = (false, egui::Rect::NOTHING);
    kit_frame(&ctx, None, |ui| {
        spot = kit::switch(ui, &mut on, "a", "").rect
    });
    kit_frame(&ctx, Some(spot.center()), |ui| {
        kit::switch(ui, &mut on, "a", "");
    });
    assert!(on);

    for (first, right, removed, moved) in [
        (false, false, false, true),
        (false, true, true, false),
        // У первой кнопки стрелки нет, щелчок слева ничего не делает.
        (true, false, false, false),
        (true, true, true, false),
    ] {
        let ctx = egui::Context::default();
        let mut area = egui::Rect::NOTHING;
        kit_frame(&ctx, None, |ui| {
            area = ui
                .horizontal(|ui| kit::chip(ui, "К игроку", first))
                .response
                .rect
        });
        let x = if right {
            area.right() - 10.
        } else {
            area.left() + 10.
        };
        let (mut rm, mut mv) = (false, false);
        kit_frame(&ctx, Some(egui::pos2(x, area.center().y)), |ui| {
            match ui.horizontal(|ui| kit::chip(ui, "К игроку", first)).inner {
                Some(kit::Chip::Remove) => rm = true,
                Some(kit::Chip::Left) => mv = true,
                None => {}
            }
        });
        assert_eq!((rm, mv), (removed, moved), "first={first} right={right}");
    }
}
#[test]
fn offscreen_rules() {
    let r: Vec<Note> = serde_json::from_str(include_str!("../assets/rules.json")).unwrap();
    assert_eq!(r.len(), 39);
    assert!(r
        .iter()
        .all(|n| n.url.starts_with("https://forum.nova-rp.com/threads/")))
}
#[test]
fn extension_pack() {
    let mut p = Profile::standard();
    let q = nova_rust::extensions::pack(include_bytes!("../assets/extra.nrp")).unwrap();
    assert_eq!(nova_rust::extensions::merge(&mut p, q.clone()).unwrap(), 3);
    assert!(nova_rust::extensions::merge(&mut p, q).is_err());
    assert_eq!(p.buttons.len(), 100);
    assert!(!p.get("extra_ans").unwrap().send)
}
#[test]
fn id_extraction() {
    assert_eq!(one_id("Чат с Игроком #12345"), Some("12345"));
    assert_eq!(one_id("11 43"), None);
    assert_eq!(one_id("#12345678"), None)
}
#[test]
fn pixel_diff() {
    assert_eq!(changed(&[0x01ff34, 0x443322], &[0x01cc34, 0x443324]), 1);
    assert_eq!(changed(&[0; 48], &[0; 48]), 0)
}
#[test]
fn automatic_reply_checks() {
    let p = Profile::standard();
    let b = &p.buttons[0];
    let s = Settings {
        auto_click: true,
        send: true,
        ..Default::default()
    };
    let a = plan(b, &p, &s, "").unwrap();
    assert_eq!(a[0], Op::Click("reply_field".into()));
    assert!(a.contains(&Op::Before));
    assert!(a.contains(&Op::Check));
    assert_eq!(a.last(), Some(&Op::Sent))
}
#[test]
fn existing_chat() {
    let p = Profile::standard();
    let b = p.get("c_admin").unwrap();
    let s = Settings::default();
    let a = planned(b, &p, &s, "", true).unwrap();
    assert!(!a.contains(&Op::Key("T".into())));
    assert!(a.contains(&Op::Key("Ctrl+A".into())));
    let b = planned(b, &p, &s, "", false).unwrap();
    assert_eq!(b[0], Op::Key("T".into()));
}
#[test]
fn panel_confirmation_respects_settings() {
    let p = Profile::standard();
    let mut s = Settings::default();
    let admin = p.get("c_admin").unwrap();
    assert!(Prompt::needed(admin, &s, ""));
    let f = Prompt::new(admin.clone(), "", false);
    assert_eq!(f.fields(), 0);
    assert!(f.draft(&p, &s).is_none());
    assert!(!f.plan(&p, &s).unwrap().contains(&Op::Enter));
    s.send = true;
    assert_eq!(f.plan(&p, &s).unwrap().last(), Some(&Op::Enter));
    s.confirm = false;
    assert!(!Prompt::needed(admin, &s, ""));
    assert!(Prompt::needed(p.get("c_goto").unwrap(), &s, ""));
    assert!(!Prompt::needed(p.get("r_taken").unwrap(), &s, ""));
}
#[test]
fn panel_id_is_local_and_checked() {
    let p = Profile::standard();
    let s = Settings::default();
    let mut f = Prompt::new(p.get("c_goto").unwrap().clone(), "234", true);
    assert_eq!(f.preview(&p), "/goto 234");
    let ops = f.plan(&p, &s).unwrap();
    assert!(!ops.contains(&Op::Key("T".into())));
    assert!(ops.contains(&Op::Text("/goto 234".into(), false)));
    *f.value() = "1\n/quit".into();
    assert!(f.plan(&p, &s).is_err());
    assert!(f.draft(&p, &s).is_none());
    assert!(p.get("c_goto").unwrap().params[0].value.is_empty());
    let vehicle = Prompt::new(p.get("c_getveh").unwrap().clone(), "234", false);
    assert!(vehicle.current().value.is_empty());
}
#[test]
fn incomplete_command_is_only_a_draft() {
    let p = Profile::standard();
    let s = Settings {
        send: true,
        ..Default::default()
    };
    let mut b = p.get("p_mute").unwrap().clone();
    b.after.push(p.get("act_close").unwrap().clone());
    let mut f = Prompt::new(b, "45", false);
    assert_eq!(f.current().label, "Минуты");
    *f.value() = "10".into();
    f.select(1);
    assert_eq!(f.current().label, "Причина");
    assert!(f.plan(&p, &s).is_err());
    let draft = f.draft(&p, &s).unwrap();
    assert_eq!(draft, chat("/mute 45 10 ", &s, &p, false));
    f.chat_open = true;
    let draft = f.draft(&p, &s).unwrap();
    assert!(!draft.contains(&Op::Enter) && !draft.contains(&Op::Key("T".into())));
    *f.value() = "Флуд".into();
    assert!(f.draft(&p, &s).is_none());
    assert!(f.plan(&p, &s).unwrap().contains(&Op::Enter));
    f.select(-1);
    f.value().clear();
    assert!(f.draft(&p, &s).is_none());
}
#[test]
fn panel_uses_validated_id_placeholder() {
    let p = Profile::standard();
    let s = Settings::default();
    let b = Button {
        text: "Игрок {ID}".into(),
        ..Default::default()
    };
    assert!(Prompt::needed(&b, &s, ""));
    let mut f = Prompt::new(b, "", false);
    assert!(f.plan(&p, &s).is_err());
    f.value().push_str("42");
    assert!(f
        .plan(&p, &s)
        .unwrap()
        .contains(&Op::Text("Игрок 42".into(), false)));
}
#[test]
fn pack_defuses_nested_after() {
    // A click with a nested reply that would press Enter on its own: the reply must lose
    // send and hotkey on import, so the planned chain has no Enter.
    let pack = r#"{"format":"nova-rust-pack-1","name":"t","buttons":[
        {"id":"x_click","title":"Клик","kind":"click","point":"reply_field","hotkey":"F2",
         "after":[{"id":"x_inner","title":"","kind":"reply","text":"привет","send":true,"hotkey":"F3",
                   "after":[{"id":"x_deep","kind":"reply","text":"ещё","send":true}]}]}]}"#;
    let q = nova_rust::extensions::pack(pack.as_bytes()).unwrap();
    let top = &q.buttons[0];
    assert!(top.hotkey.is_empty() && !top.send);
    let inner = &top.after[0];
    assert!(inner.hotkey.is_empty() && !inner.send);
    assert!(!inner.after[0].send);
    let mut p = Profile::standard();
    nova_rust::extensions::merge(&mut p, q).unwrap();
    let s = Settings {
        send: true,
        auto_click: true,
        ..Default::default()
    };
    let a = plan(p.get("x_click").unwrap(), &p, &s, "").unwrap();
    assert!(!a.contains(&Op::Enter));
}
#[test]
fn pack_rejects_bad_nested_kind_and_depth() {
    let bad = br#"{"format":"nova-rust-pack-1","name":"t","buttons":[
        {"id":"y","title":"Y","kind":"click","after":[{"kind":"shell","text":"x"}]}]}"#;
    assert!(nova_rust::extensions::pack(bad).is_err());
    let deep = br#"{"format":"nova-rust-pack-1","name":"t","buttons":[{"id":"z","title":"Z","kind":"click",
        "after":[{"kind":"click","after":[{"kind":"click","after":[{"kind":"click","after":[{"kind":"click"}]}]}]}]}]}"#;
    assert!(nova_rust::extensions::pack(deep).is_err());
}
#[test]
fn standard_groups_follow_replies() {
    let p = Profile::standard();
    let replies: Vec<String> = p
        .buttons
        .iter()
        .filter(|b| b.kind == "reply")
        .map(|b| b.id.clone())
        .collect();
    let grouped: Vec<String> = p
        .quick
        .groups
        .iter()
        .flat_map(|g| g.buttons.clone())
        .collect();
    assert_eq!(grouped, replies);
    assert!(p.quick.groups.iter().all(|g| !g.buttons.is_empty()));
    assert_eq!(p.quick.current, p.quick.groups[0].id);
    assert!(p.ring.buttons.iter().all(|id| p.get(id).is_some()));
}
#[test]
fn export_goes_to_data_dir() {
    let dir = root();
    let f = export(&dir, &Profile::standard()).unwrap();
    assert!(std::path::Path::new(&f).starts_with(&dir));
    assert!(writable(&dir));
    fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn reply_without_auto_click_is_still_checked() {
    // The runner uses Check to demand a confirmed report, and Before gives it a picture
    // of the field to compare with, so an unconfirmed paste is never sent.
    let p = Profile::standard();
    let s = Settings {
        send: true,
        auto_click: false,
        ..Default::default()
    };
    let a = plan(&p.buttons[0], &p, &s, "").unwrap();
    let at = |op: Op| a.iter().position(|x| *x == op).unwrap();
    assert!(!a.iter().any(|x| matches!(x, Op::Click(_))));
    assert!(at(Op::Draft) < at(Op::Before) && at(Op::Before) < at(Op::Check));
    assert!(at(Op::Check) < at(Op::Enter));
    assert_eq!(a.iter().filter(|x| **x == Op::Enter).count(), 1);
}
fn with_header() -> Profile {
    let mut p = Profile::standard();
    let header = p.points.get_mut("header").unwrap();
    header.ready = true;
    header.source = "manual".into();
    p
}
#[test]
fn draft_is_not_erased() {
    let mut p = Profile::standard();
    let b = p.buttons[0].clone();
    let select = Op::Key("Ctrl+A".into());
    let mut s = Settings {
        auto_click: true,
        ..Default::default()
    };
    // Even without Enter: clearing the field would lose the text.
    let a = plan(&b, &p, &s, "").unwrap();
    assert!(a.contains(&Op::Draft) && !a.contains(&select));
    s.keep_draft = false;
    let a = plan(&b, &p, &s, "").unwrap();
    assert!(!a.contains(&Op::Draft) && a.contains(&select));
    // Nothing is erased or sent, so the text may be added to the draft.
    s.keep_draft = true;
    p.behavior.clear_field = false;
    let a = plan(&b, &p, &s, "").unwrap();
    assert!(!a.contains(&Op::Draft) && !a.contains(&select));
    s.send = true;
    assert!(plan(&b, &p, &s, "").unwrap().contains(&Op::Draft));
}
#[test]
fn player_is_compared_before_enter_and_closing() {
    let mut p = with_header();
    let mut b = p.buttons[0].clone();
    b.send = true;
    b.after = vec![p.get("act_close").unwrap().clone()];
    let mut s = Settings {
        send: true,
        auto_click: true,
        ..Default::default()
    };
    let a = plan(&b, &p, &s, "").unwrap();
    assert_eq!(a[0], Op::Who);
    assert_eq!(a.iter().filter(|x| **x == Op::Who).count(), 1);
    let enter = a.iter().position(|x| *x == Op::Enter).unwrap();
    assert_eq!(a[enter - 1], Op::Same);
    let close = Op::Click("menu_close".into());
    let close = a.iter().position(|x| *x == close).unwrap();
    assert!(close > enter && a[close - 1] == Op::Same);
    // A lone click happens at once, there is nothing to compare with.
    let alone = plan(p.get("act_close").unwrap(), &p, &s, "").unwrap();
    assert_eq!(alone, vec![Op::Click("menu_close".into())]);
    s.check_id = false;
    assert!(!plan(&b, &p, &s, "").unwrap().contains(&Op::Same));
    // An automatic header point is never usable.
    s.check_id = true;
    p.points.get_mut("header").unwrap().source = "auto".into();
    assert!(!plan(&b, &p, &s, "").unwrap().contains(&Op::Who));
}
#[test]
fn guards_are_on_for_old_settings() {
    let s: Settings = serde_json::from_str(r#"{"send":true}"#).unwrap();
    assert!(s.keep_draft && s.check_id);
}
