use crate::{edit::Place, engine::*, layout::View, model::*};
use std::sync::{Arc, Mutex};
pub enum Event {
    Dock(i32, i32),
    Number(String),
    Enabled(bool),
    Edit(String, String, bool),
    Log(String),
    Show(usize),
    Point(String, Point),
    Done(String, bool, bool),
    Active(u64),
    Sent(String),
    ReplyMode(bool),
    Count(i64),
    Web(String, Result<String, String>),
    /// Changes made on the panel. Edits carry the ID of the profile they belong to.
    Look(Box<View>),
    SaveButton(String, Box<Button>, Place),
    TakeOff(String, String, Place),
    NameGroup(String, String, String),
}
pub enum Request {
    Run(String, Vec<Op>, bool),
    Pick(String),
    Timer,
    Reset,
    Stop,
    Queue(Vec<String>),
    Pause,
    ResetPos,
    /// Open the panel in the game ready for editing.
    Arrange,
    Refresh,
}
pub type Link = Arc<Mutex<Bus>>;
pub struct Bus {
    pub profile: Arc<Profile>,
    pub settings: Settings,
    pub events: Vec<Event>,
    pub req: Vec<Request>,
    pub status: String,
    pub timer: String,
    pub id: String,
    pub count: i64,
    pub shutdown: bool,
    pub queue: Vec<String>,
    pub notes: Vec<String>,
    pub rev: u64,
}
impl Bus {
    pub fn start(d: &Data) -> Link {
        let mut b = Self {
            profile: Arc::new(Profile::default()),
            settings: Settings::default(),
            events: vec![],
            req: vec![],
            status: "Ищу GTA V…".into(),
            timer: "".into(),
            id: "".into(),
            count: 0,
            shutdown: false,
            queue: vec![],
            notes: vec![],
            rev: 0,
        };
        b.update(d);
        Arc::new(Mutex::new(b))
    }
    pub fn update(&mut self, d: &Data) {
        self.profile = Arc::new(d.p().clone());
        self.settings = d.settings.clone();
        self.count = d.days.get(&today()).map(|x| x.replies).unwrap_or(0);
        self.queue = queue(&d.queue);
        self.notes = d.notes.iter().map(|n| n.title.clone()).collect();
        self.rev += 1
    }
}
pub fn emit(bus: &Link, e: Event) {
    bus.lock().unwrap().events.push(e)
}
#[derive(Default)]
pub struct Timer {
    pub running: bool,
    pub since: u64,
    pub held: u64,
}
impl Timer {
    pub fn elapsed(&self, now: u64) -> u64 {
        self.held
            + if self.running {
                now.saturating_sub(self.since)
            } else {
                0
            }
    }
    pub fn toggle(&mut self, now: u64) {
        self.held = self.elapsed(now);
        self.since = now;
        self.running = !self.running;
    }
    pub fn tick(&mut self, now: u64, c: &Settings) -> (String, bool) {
        let mut elapsed = self.elapsed(now);
        let limit = c.minutes.clamp(1, 1440) * 60000;
        let fire = self.running && !c.stopwatch && elapsed >= limit;
        if fire {
            if c.repeat {
                self.since = now;
                self.held = 0;
                elapsed = 0
            } else {
                self.held = limit;
                self.running = false;
            }
        }
        let s = if c.stopwatch {
            elapsed / 1000
        } else {
            limit.saturating_sub(elapsed).div_ceil(1000)
        };
        (format!("{}  {:02}:{:02}", c.label, s / 60, s % 60), fire)
    }
}
/// Keys that cannot be reassigned.
pub const SERVICE: [(&str, &str, &str); 8] = [
    ("bind", "Метка репорта", "Ctrl+Alt+F8"),
    ("force", "Привязка окна", "Ctrl+Alt+F6"),
    ("num", "Номер под мышью", "Ctrl+Alt+M"),
    ("tab", "Метка вкладки", "Ctrl+Alt+F5"),
    ("ocr", "Считать ID", "Ctrl+Alt+I"),
    ("find", "Поиск", "Ctrl+Alt+Q"),
    ("manual", "Показ по профилю", "Ctrl+Alt+F7"),
    ("escape", "Escape", "Escape"),
];
/// Trigger only on the main key's down edge. Releasing Ctrl/Alt before F6
/// must not turn a manual attachment into a second, plain F6 (disable).
pub fn hotkey_pressed(keys: &[u16], was_down: &mut bool, down: impl Fn(u16) -> bool) -> bool {
    let Some(&key) = keys.iter().find(|k| !(16..=18).contains(*k)) else {
        return false;
    };
    let pressed = down(key);
    let fresh = pressed && !*was_down;
    *was_down = pressed;
    fresh && (16..=18).all(|m| keys.contains(&m) == down(m))
}

pub fn parse_key(s: &str) -> Option<Vec<u16>> {
    let mut codes = vec![];
    for token in s.split('+') {
        let k = token.trim().to_ascii_uppercase();
        let vk = match k.as_str() {
            "CTRL" | "CONTROL" => 17,
            "ALT" => 18,
            "SHIFT" => 16,
            "SPACE" => 32,
            "TAB" => 9,
            "ESC" | "ESCAPE" => 27,
            "ENTER" | "RETURN" => 13,
            "BACKSPACE" => 8,
            "MOUSEMIDDLE" | "MMB" => 4,
            "MOUSE4" | "X1" | "MOUSEX1" => 5,
            "MOUSE5" | "X2" | "MOUSEX2" => 6,
            "UP" => 38,
            "DOWN" => 40,
            "LEFT" => 37,
            "RIGHT" => 39,
            "HOME" => 36,
            "END" => 35,
            "DEL" | "DELETE" => 46,
            "INSERT" => 45,
            "PAGEUP" => 33,
            "PAGEDOWN" => 34,
            _ if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k.as_bytes()[0] as u16,
            _ if k.starts_with('F') => {
                let i = k[1..].parse::<u16>().ok()?;
                if !(1..=24).contains(&i) {
                    return None;
                }
                111 + i
            }
            _ if k.starts_with("NUM") => {
                let i = k
                    .trim_start_matches("NUMPAD")
                    .trim_start_matches("NUM")
                    .parse::<u16>()
                    .ok()?;
                if i > 9 {
                    return None;
                }
                96 + i
            }
            _ => return None,
        };
        if codes.contains(&vk) {
            return None;
        }
        codes.push(vk);
    }
    if codes.len() > 4 || codes.iter().filter(|k| !(16..=18).contains(*k)).count() != 1 {
        return None;
    }
    Some(codes)
}
