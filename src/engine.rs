use crate::model::*;
#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Click(String),
    Move(String),
    Key(String),
    Wait(u64),
    Text(String, bool),
    Before,
    Check,
    Sent,
    Enter,
    Pixel(String, String, u64),
    /// Stop if the reply field already holds text typed by the user.
    Draft,
    /// Remember the player ID from the report header.
    Who,
    /// Stop if the header now shows another player.
    Same,
}
/// The header point has no automatic position: it works only after the user captured it.
pub fn header_ready(p: &Profile) -> bool {
    p.points
        .get("header")
        .is_some_and(|x| x.ready && !(p.behavior.auto_points && x.source == "auto"))
}
pub fn render(s: &str, p: &Profile, id: &str) -> String {
    let now = chrono::Local::now();
    s.replace("{админ}", &p.behavior.admin_name)
        .replace("{время}", &now.format("%H:%M").to_string())
        .replace("{дата}", &now.format("%d.%m.%Y").to_string())
        .replace("{id}", id)
        .replace("{ID}", id)
        .lines()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}
fn reply_text(b: &Button, p: &Profile, id: &str) -> String {
    let prefix = if p.behavior.prefix_all {
        &p.behavior.reply_prefix
    } else {
        ""
    };
    render(&format!("{prefix} {}", b.text), p, id)
}
/// What a button is going to do: a line about the way it runs and the text itself.
pub fn describe(b: &Button, p: &Profile, s: &Settings, id: &str) -> (String, String) {
    let send = s.send && b.send;
    let own = matches!(b.kind.as_str(), "click" | "steps");
    let point = |k: &str| {
        let name = p.points.get(k).map(|x| x.name.clone());
        name.filter(|n| !n.is_empty()).unwrap_or_else(|| k.into())
    };
    let mut head = match b.kind.as_str() {
        "click" => "Нажатие в игре".to_owned(),
        "steps" => format!("Макрос • шагов: {}", b.steps.len()),
        kind => {
            let what = if kind == "reply" {
                "Ответ"
            } else {
                "Команда"
            };
            let how = match (send, b.send) {
                (true, _) => "отправка сразу",
                (_, true) => "без Enter, отправка выключена",
                _ => "только вставка",
            };
            format!("{what} • {how}")
        }
    };
    if !b.after.is_empty() && (send || own) {
        let list: Vec<String> = b
            .after
            .iter()
            .map(|x| match (x.title.trim(), x.kind.as_str()) {
                ("", "click") => point(&x.point),
                ("", _) => x.text.chars().take(24).collect(),
                (title, _) => title.to_owned(),
            })
            .collect();
        head.push_str(&format!(" • затем: {}", list.join(", ")));
    }
    let body = match b.kind.as_str() {
        "reply" => reply_text(b, p, id),
        "chat" => render(&b.text, p, id),
        "click" => point(&b.point),
        "steps" => b.hint.clone(),
        _ => {
            let line = compose(b, true).map(|v| v.join("  →  "));
            let line = line.unwrap_or_else(|_| b.text.clone());
            if b.hint.is_empty() {
                line
            } else {
                format!("{line}   —   {}", b.hint)
            }
        }
    };
    (head, body)
}
/// Position of a point in a game window of the given size.
pub fn spot(p: &Profile, key: &str, w: i32, h: i32) -> Result<(i32, i32), String> {
    let pt = p
        .points
        .get(key)
        .ok_or_else(|| format!("Нет точки {key}"))?;
    let auto = positions(w, h);
    let pt = if p.behavior.auto_points && pt.source == "auto" {
        auto.get(key).unwrap_or(pt)
    } else {
        pt
    };
    if !pt.ready || !(0.0..1.0).contains(&pt.x) || !(0.0..1.0).contains(&pt.y) {
        return Err(format!("Настрой точку {key}"));
    }
    Ok((
        (pt.x * w as f64).round() as _,
        (pt.y * h as f64).round() as _,
    ))
}
/// Where to look for the report label after the window has changed its size. The label is
/// kept at the same distance from the "Закрыть" button.
pub fn label_after_resize(
    p: &Profile,
    label: (i32, i32),
    old: (i32, i32),
    new: (i32, i32),
) -> Option<(i32, i32)> {
    let was = spot(p, "menu_close", old.0, old.1).ok()?;
    let now = spot(p, "menu_close", new.0, new.1).ok()?;
    let (dx, dy) = (label.0 - was.0, label.1 - was.1);
    // A label taken from something else has no known place in the new window.
    (dx.abs() <= 150 && dy.abs() <= 60).then_some((now.0 + dx, now.1 + dy))
}
pub fn check(v: &Param) -> Result<(), String> {
    let s = v.value.trim();
    let valid = match v.kind.as_str() {
        "id" => s.len() <= 7 && s.bytes().all(|b| b.is_ascii_digit()),
        "number" => s
            .replace(',', ".")
            .parse::<f64>()
            .is_ok_and(|f| f.is_finite()),
        _ => true,
    };
    if !valid || s.is_empty() || s.chars().any(char::is_control) {
        Err(format!("Проверь поле «{}»", v.label))
    } else {
        Ok(())
    }
}
pub fn compose(b: &Button, preview: bool) -> Result<Vec<String>, String> {
    let mut v = vec![];
    for (t, keys) in std::iter::once((&b.text, b.head_keys.as_ref()))
        .chain(b.chain.iter().map(|x| (&x.text, Some(&x.keys))))
    {
        let mut s = t.trim().to_owned();
        if !s.starts_with('/') || s.contains(['\n', '\r']) {
            return Err("Команда начинается с /".into());
        }
        for param in &b.params {
            if keys.is_some_and(|k| !k.contains(&param.key)) {
                continue;
            }
            s.push(' ');
            if preview && param.value.is_empty() {
                s.push_str(&format!("[{}]", param.label));
            } else {
                check(param)?;
                s.push_str(param.value.trim());
            }
        }
        v.push(s);
    }
    Ok(v)
}
pub fn queue(s: &str) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    s.lines()
        .filter_map(|line| {
            let clean = line.trim_matches(|c: char| c.is_whitespace() || c == '`' || c == '>');
            if !clean.starts_with('/')
                || clean.len() < 2
                || clean.len() > 512
                || clean.chars().any(char::is_control)
                || !seen.insert(clean.to_lowercase())
            {
                None
            } else {
                Some(clean.to_owned())
            }
        })
        .take(500)
        .collect()
}
pub fn steps(v: &[Step], p: &Profile, id: &str) -> Result<Vec<Op>, String> {
    let mut out = vec![];
    for x in v {
        out.push(match x.r#type.as_str() {
            "wait" => Op::Wait(x.ms.min(60000)),
            "click" => Op::Click(x.point.clone()),
            "move" => Op::Move(x.point.clone()),
            "paste" | "text" => Op::Text(render(&x.text, p, id), false),
            "type" => Op::Text(render(&x.text, p, id), true),
            "key" => Op::Key(x.key.clone()),
            "pixel" => Op::Pixel(x.point.clone(), x.text.clone(), x.ms.min(60000)),
            t => return Err(format!("Неизвестный шаг {t}")),
        })
    }
    Ok(out)
}
pub fn chat(text: &str, s: &Settings, p: &Profile, send: bool) -> Vec<Op> {
    let mut a = vec![
        Op::Text(text.into(), p.behavior.paste_method == "typing"),
        Op::Wait(p.timing.after_paste_ms.min(3000)),
    ];
    if !s.chat_key.is_empty() {
        a.insert(0, Op::Wait(s.chat_ms.min(3000)));
        a.insert(0, Op::Key(s.chat_key.clone()));
    }
    if send {
        a.push(Op::Enter)
    }
    a
}
pub fn plan(b: &Button, p: &Profile, s: &Settings, id: &str) -> Result<Vec<Op>, String> {
    fn add(
        b: &Button,
        p: &Profile,
        s: &Settings,
        id: &str,
        a: &mut Vec<Op>,
        depth: usize,
    ) -> Result<(), String> {
        if depth > 3 || a.len() > 500 {
            return Err("Слишком много действий".into());
        }
        let send = s.send && b.send;
        match b.kind.as_str() {
            "reply" => {
                let verify = send && s.check_id && header_ready(p);
                if verify && !a.contains(&Op::Who) {
                    a.push(Op::Who)
                }
                if s.auto_click {
                    a.push(Op::Click("reply_field".into()));
                }
                let clear = s.auto_click && p.behavior.clear_field;
                if s.keep_draft && (send || clear) {
                    // Either the draft would be erased or it would be sent along with the reply.
                    a.push(Op::Draft)
                } else if clear {
                    a.push(Op::Key("Ctrl+A".into()));
                    a.push(Op::Wait(30))
                }
                let txt = reply_text(b, p, id);
                if txt.is_empty() {
                    return Err("Нет текста ответа".into());
                }
                if send {
                    a.push(Op::Before)
                }
                a.push(Op::Text(txt, p.behavior.paste_method == "typing"));
                a.push(Op::Wait(p.timing.after_paste_ms.min(3000)));
                if send {
                    // native::Task also uses Check to require a confirmed report.
                    a.extend([Op::Check, Op::Wait(p.timing.before_send_ms.min(2000))]);
                    if verify {
                        a.push(Op::Same)
                    }
                    a.extend([Op::Enter, Op::Wait(100), Op::Sent]);
                }
            }
            "command" | "punish" => {
                let lines = compose(b, false)?;
                if !send && lines.len() > 1 {
                    return Err("Для цепочки включи отправку".into());
                }
                for (i, line) in lines.iter().enumerate() {
                    if i > 0 {
                        a.push(Op::Wait(b.chain_ms.min(60000)))
                    }
                    a.extend(chat(&render(line, p, id), s, p, send))
                }
            }
            "chat" => a.extend(chat(&render(&b.text, p, id), s, p, send)),
            "click" => {
                // "Закрыть" after a reply must not close a report opened in the meantime.
                if b.point.starts_with("menu_") && a.contains(&Op::Who) {
                    a.push(Op::Same)
                }
                a.push(Op::Click(b.point.clone()))
            }
            "steps" => a.extend(steps(&b.steps, p, id)?),
            _ => return Err("Вид действия не поддерживается".into()),
        }
        if send || matches!(b.kind.as_str(), "click" | "steps") {
            for x in &b.after {
                a.push(Op::Wait(b.after_ms.min(60000)));
                add(x, p, s, id, a, depth + 1)?
            }
        }
        Ok(())
    }
    let mut out = vec![];
    add(b, p, s, id, &mut out, 0)?;
    if out.is_empty() || out.len() > 512 {
        return Err("Пустой или слишком длинный план".into());
    }
    Ok(out)
}
pub fn gta_executable(name: &str) -> bool {
    name.eq_ignore_ascii_case("GTA5.exe") || name.eq_ignore_ascii_case("GTA5_Enhanced.exe")
}

/// Saved positions are desktop coordinates. Keep the whole panel on the
/// game's monitor even after switching monitors or changing resolution.
pub fn panel_position(
    saved: (i32, i32),
    origin: (i32, i32),
    game: (i32, i32),
    panel: (i32, i32),
) -> (i32, i32) {
    fn fit(pos: i32, start: i32, size: i32, extent: i32, default: i32) -> i32 {
        let offset = pos.saturating_sub(start);
        let offset = if (0..size).contains(&offset) {
            offset
        } else {
            default
        };
        start + offset.min((size - extent).max(0))
    }
    (
        fit(saved.0, origin.0, game.0, panel.0, 18),
        fit(saved.1, origin.1, game.1, panel.1, 85),
    )
}

pub const W: usize = 64;
pub const H: usize = 18;
pub const N: usize = W * H;
pub const PAGE: usize = 8;
pub const HOLD: u64 = 480;
/// A Windows notification may take the focus for a moment. The report is forgotten only
/// after a longer absence; the panel itself is hidden right away.
pub const AWAY: u64 = 1500;
pub type Patch = [u32; N];
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    #[default]
    Hidden,
    Checking,
    Ready,
}
#[derive(Default)]
pub struct Gate {
    pub hold: Option<u64>,
    pub state: State,
    miss: Option<u64>,
    away: Option<u64>,
    hits: u8,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    Match,
    Missing,
    Background,
    Busy,
}
impl Gate {
    pub fn sample(&mut self, now: u64, s: Signal) -> State {
        if s != Signal::Background {
            self.away = None
        }
        match s {
            Signal::Background => {
                self.miss = None;
                self.hits = 0;
                let since = *self.away.get_or_insert(now);
                if now.saturating_sub(since) >= AWAY {
                    self.state = State::Hidden
                } else if self.state != State::Hidden {
                    self.state = State::Checking
                }
            }
            Signal::Busy => {
                if self.state != State::Hidden {
                    self.state = State::Checking;
                }
            }
            Signal::Match => {
                self.miss = None;
                self.hits = self.hits.saturating_add(1);
                if self.hits >= 2 || self.state != State::Hidden {
                    self.state = State::Ready
                }
            }
            Signal::Missing => {
                self.hits = 0;
                let since = *self.miss.get_or_insert(now);
                if now.saturating_sub(since) >= self.hold.unwrap_or(HOLD) {
                    self.state = State::Hidden
                } else if self.state != State::Hidden {
                    self.state = State::Checking
                }
            }
        }
        self.state
    }
}
fn gold(c: u32) -> bool {
    let (r, g, b) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
    r >= 182 && (125..=249).contains(&g) && b <= 126 && r > b + 86
}
pub fn valid_patch(p: &Patch) -> bool {
    p.iter().filter(|&&c| gold(c)).count() >= 28
}
// A small rectangle under the cursor replaces a whole-frame search. Match
// yellow text on a dark button or the filled background of a bright button.
pub fn matches_patch(base: &Patch, p: &Patch) -> bool {
    let (mut n, mut hit, mut total) = (0, 0, 0);
    for (&a, &b) in base.iter().zip(p) {
        let (m, k) = (gold(a), gold(b));
        n += m as usize;
        total += k as usize;
        hit += (m && k) as usize;
    }
    n >= 28
        && total >= 24
        && (hit * 100 >= n * 53 || (n > N / 2 && total >= 45) || (n < N / 2 && total > N / 2))
}

pub const SCAN_W: usize = 192;
pub const SCAN_H: usize = 54;
/// Looks for the report button in a SCAN_W × SCAN_H picture. With a sample it finds the same
/// button, without one the place with the most yellow. Returns the corner of the patch.
pub fn find_patch(img: &[u32], sample: Option<&Patch>) -> Option<(usize, usize)> {
    if img.len() != SCAN_W * SCAN_H {
        return None;
    }
    let mut best = None;
    let mut top = 0;
    let mut p: Patch = [0; N];
    for y in (0..=SCAN_H - H).step_by(2) {
        for x in (0..=SCAN_W - W).step_by(2) {
            for (row, line) in p.chunks_exact_mut(W).enumerate() {
                let from = (y + row) * SCAN_W + x;
                line.copy_from_slice(&img[from..from + W]);
            }
            let score = match sample {
                Some(s) if matches_patch(s, &p) => {
                    let same = |(a, b): (&u32, &u32)| gold(*a) == gold(*b);
                    s.iter().zip(&p).filter(|v| same(*v)).count()
                }
                None if valid_patch(&p) => p.iter().filter(|&&c| gold(c)).count(),
                _ => 0,
            };
            if score > top {
                top = score;
                best = Some((x, y))
            }
        }
    }
    best
}
pub fn changed(a: &[u32], b: &[u32]) -> usize {
    a.iter()
        .zip(b)
        .filter(|(x, y)| {
            [0, 8, 16]
                .iter()
                .any(|k| ((**x >> k) & 255u32).abs_diff((**y >> k) & 255) > 48)
        })
        .count()
}
pub fn one_id(text: &str) -> Option<&str> {
    let after = text.split_once('#').map(|x| x.1).unwrap_or(text);
    let mut ids = after
        .split(|c: char| !c.is_ascii_digit())
        .filter(|x| !x.is_empty());
    let id = ids.next()?;
    if id.len() > 7 || ids.next().is_some() {
        None
    } else {
        Some(id)
    }
}

pub fn planned(
    b: &Button,
    p: &Profile,
    s: &Settings,
    id: &str,
    already_open: bool,
) -> Result<Vec<Op>, String> {
    let mut ops = plan(b, p, s, id)?;
    if already_open
        && matches!(b.kind.as_str(), "chat" | "command" | "punish")
        && matches!(ops.as_slice(), [Op::Key(_), Op::Wait(_), ..])
    {
        ops.drain(0..2);
        if p.behavior.clear_field {
            ops.splice(0..0, [Op::Key("Ctrl+A".into()), Op::Wait(30)]);
        }
    }
    Ok(ops)
}
