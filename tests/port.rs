use nova_rust::{bridge::*, desk::*, engine::*, model::*, storage::*};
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
    assert_eq!(g.sample(130, Signal::Background), State::Hidden);
    assert_eq!(g.hold, Some(650))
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
fn reply_without_auto_click_still_needs_report() {
    // Check stays in the plan without auto_click: the runner uses it to demand a
    // confirmed report, even though there is no baseline to compare.
    let p = Profile::standard();
    let s = Settings {
        send: true,
        auto_click: false,
        ..Default::default()
    };
    let a = plan(&p.buttons[0], &p, &s, "").unwrap();
    assert!(a.contains(&Op::Check) && !a.contains(&Op::Before));
}
