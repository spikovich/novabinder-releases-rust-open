use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap as Map;
pub type Extra = Map<String, Value>;
pub fn uid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    format!(
        "rust_{:x}_{:x}",
        chrono::Local::now().timestamp_micros(),
        N.fetch_add(1, Ordering::Relaxed)
    )
}
macro_rules! record{($n:ident{$($k:ident:$t:ty=$v:expr),*$(,)?})=>{
#[derive(Serialize,Deserialize,Clone,Debug)]
#[serde(default)]
pub struct $n{$(pub $k:$t,)*#[serde(flatten)]pub extra:Extra}
impl Default for $n{fn default()->Self{Self{$($k:$v,)*extra:Extra::new()}}}
}}
record!(Param {
    label: String = "ID игрока".into(),
    kind: String = "id".into(),
    value: String = String::new(),
    key: String = String::new(),
    ask: bool = true
});
record!(Step {
    r#type: String = "wait".into(),
    point: String = "".into(),
    ms: u64 = 100,
    text: String = "".into(),
    key: String = "".into()
});
record!(Chain{text:String=String::new(),keys:Vec<String> =vec![]});
record!(Button{
 id:String=uid(),title:String="Новая кнопка".into(),kind:String="reply".into(),text:String="".into(),send:bool=true,
 point:String="".into(),hotkey:String="".into(),abbr:String="".into(),group:String="".into(),hint:String="".into(),color:String="".into(),
 count:bool=true,params:Vec<Param> =vec![],after:Vec<Button> =vec![],after_ms:u64=400,chain:Vec<Chain> =vec![],chain_ms:u64=700,
 head_keys:Option<Vec<String>> =None,steps:Vec<Step> =vec![]
});
record!(Point {
    name: String = String::new(),
    x: f64 = 0.,
    y: f64 = 0.,
    ready: bool = false,
    source: String = "manual".into()
});
record!(Board{bar:Vec<String> =vec![],per_line:usize=2});
record!(Group{id:String=uid(),title:String="Группа".into(),buttons:Vec<String> =vec![],color:String="".into()});
record!(Quick{groups:Vec<Group> =vec![],current:String="".into(),show:String="reports".into(),opacity:i32=96,columns:usize=2});
record!(Ring{buttons:Vec<String> =vec![]});
record!(Behavior {
    admin_name: String = "".into(),
    reply_prefix: String = "".into(),
    prefix_all: bool = false,
    paste_method: String = "clipboard".into(),
    return_cursor: bool = true,
    clear_field: bool = true,
    auto_points: bool = true,
    report_id: bool = false
});
record!(Timing {
    pre_click_ms: u64 = 40,
    hold_ms: u64 = 35,
    after_click_ms: u64 = 70,
    after_paste_ms: u64 = 80,
    before_send_ms: u64 = 40,
    type_delay_ms: u64 = 0
});
record!(Profile{
 format:String="novabinder-profile".into(),schema:u32=2,id:String=uid(),name:String="Стандартный".into(),app_version:String="0.5.19".into(),
 buttons:Vec<Button> =vec![],points:Map<String,Point> =Map::new(),quick:Quick=Quick::default(),layout:Board=Board::default(),help_layout:Board=Board::default(),
 ring:Ring=Ring::default(),behavior:Behavior=Behavior::default(),timing:Timing=Timing::default(),commands_version:u32=3,hotkeys:Map<String,String> =keys()
});
pub const HOT: [(&str, &str, &str); 12] = [
    ("toggle", "Включить / отключить", "F6"),
    ("popup", "Панель", "F7"),
    ("stop", "Остановить", "Ctrl+F6"),
    ("capture", "Запомнить точку", "F8"),
    ("settings", "Настройки", "Ctrl+F7"),
    ("notes", "Заметки", "Ctrl+F8"),
    ("ring", "Кольцо", "MouseMiddle"),
    ("issue_start", "Запуск очереди", "Ctrl+F9"),
    ("issue_pause", "Пауза очереди", "Ctrl+F10"),
    ("timer_toggle", "Таймер", "Ctrl+F11"),
    ("timer_reset", "Сброс таймера", "Ctrl+F12"),
    ("reply_no_send", "Автоотправка", ""),
];
pub fn keys() -> Map<String, String> {
    HOT.iter()
        .map(|(k, _, v)| (k.to_string(), v.to_string()))
        .collect()
}
pub const POINTS: [(&str, &str); 9] = [
    ("reply_field", "Поле ответа"),
    ("menu_tp_to_player", "К игроку"),
    ("menu_follow", "Следить"),
    ("menu_tp_to_me", "К себе"),
    ("menu_mark", "Метка"),
    ("menu_pass", "Передать"),
    ("menu_close", "Закрыть"),
    ("archive", "Архив"),
    ("header", "Заголовок с ID"),
];
pub fn positions(w: i32, h: i32) -> Map<String, Point> {
    let mut out = Map::new();
    let left = w / 2 + 40;
    let room = w - 120 - left;
    let (mut offset, mut row) = (0, 0);
    for (i, (k, name)) in POINTS.iter().enumerate() {
        let (x, y) = match i {
            0 => (left + room * 3 / 10, h - 97),
            7 => (w / 2 - 80 - 45, 221),
            8 => (0, 0),
            _ => {
                let width = [178, 71, 155, 116, 142, 137][i - 1];
                if offset > 0 && offset + width > room {
                    row += 1;
                    offset = 0
                }
                let x = left + offset + width / 2;
                offset += width + 8;
                (x, h - 160 - row * 45)
            }
        };
        out.insert(
            k.to_string(),
            Point {
                name: name.to_string(),
                x: x as f64 / w as f64,
                y: y as f64 / h as f64,
                source: "auto".into(),
                ready: i != 8 && w >= 1024 && h >= 576,
                ..Default::default()
            },
        );
    }
    out
}
impl Profile {
    pub fn standard() -> Self {
        let mut p = Profile {
            buttons: serde_json::from_str(include_str!("../assets/catalog.json")).unwrap(),
            points: positions(1920, 1080),
            ..Default::default()
        };
        for b in &p.buttons {
            match b.kind.as_str() {
                "reply" | "click" => p.help_layout.bar.push(b.id.clone()),
                "command" | "punish" => p.layout.bar.push(b.id.clone()),
                _ => {}
            }
        }
        // Quick groups take the catalog's replies in order, six per group; anything past
        // the third group goes to "Завершение". Works with any number of replies.
        let replies: Vec<String> = p
            .buttons
            .iter()
            .filter(|b| b.kind == "reply")
            .map(|b| b.id.clone())
            .collect();
        let titles = ["Начало", "Проверка", "Завершение"];
        for (i, title) in titles.iter().enumerate() {
            let end = if i + 1 == titles.len() {
                replies.len()
            } else {
                (i + 1) * 6
            };
            let ids = replies
                .get(i * 6..end.min(replies.len()))
                .unwrap_or_default();
            if !ids.is_empty() {
                p.quick.groups.push(Group {
                    title: (*title).into(),
                    buttons: ids.to_vec(),
                    ..Default::default()
                })
            }
        }
        p.quick.current = p
            .quick
            .groups
            .first()
            .map(|g| g.id.clone())
            .unwrap_or_default();
        p.ring.buttons = [
            "r_taken",
            "r_clarify",
            "r_wait",
            "r_id",
            "act_follow",
            "r_proof",
            "r_close",
            "act_close",
        ]
        .into_iter()
        .filter(|id| p.get(id).is_some())
        .map(String::from)
        .collect();
        p
    }
    pub fn get(&self, id: &str) -> Option<&Button> {
        self.buttons.iter().find(|b| b.id == id)
    }
    pub fn clean(&mut self) -> Result<(), String> {
        if self.format != "novabinder-profile" || self.schema > 2 || self.buttons.len() > 3000 {
            return Err("Несовместимый профиль".into());
        }
        let mut set = std::collections::HashSet::new();
        for b in &mut self.buttons {
            if b.id.is_empty() || !set.insert(b.id.clone()) {
                return Err("Пустой или повторный ID кнопки".into());
            }
            for (i, k) in b.params.iter_mut().enumerate() {
                if k.key.is_empty() {
                    k.key = format!("p{i}")
                }
            }
        }
        for (k, v) in keys() {
            self.hotkeys.entry(k).or_insert(v);
        }
        for (k, p) in positions(1920, 1080) {
            self.points.entry(k).or_insert(p);
        }
        self.quick.opacity = self.quick.opacity.clamp(30, 100);
        self.quick.columns = self.quick.columns.clamp(1, 8);
        Ok(())
    }
    pub fn remove(&mut self, id: &str) {
        self.buttons.retain(|b| b.id != id);
        for v in [
            &mut self.ring.buttons,
            &mut self.help_layout.bar,
            &mut self.layout.bar,
        ] {
            v.retain(|x| x != id)
        }
        for g in &mut self.quick.groups {
            g.buttons.retain(|x| x != id)
        }
    }
}
// Appearance of the in-game panel. Numbers are limited in layout::View.
record!(Look {
    width: i32 = 510,
    rows: i32 = 4,
    button: i32 = 39,
    text: i32 = 100,
    timer: bool = true,
    preview: bool = true,
    commands: bool = true,
    punish: bool = true
});
record!(Settings{theme:usize=0,send:bool=false,auto_click:bool=false,chat_key:String="T".into(),chat_ms:u64=200,hold:u64=480,enabled:bool=true,panel_x:i32=18,panel_y:i32=85,
 minutes:u64=5,label:String="Таймер".into(),stopwatch:bool=false,repeat:bool=false,sound:bool=true,issue_ms:u64=1500,login:Vec<Step> =vec![],after_login:String="".into(),
 hud:bool=true,scale:f32=1.0,goal:u32=100,confirm:bool=true,autocomplete:bool=true,keep_draft:bool=true,check_id:bool=true,auto_report:bool=false,look:Look=Look::default()});
record!(Note {
    title: String = "Новая заметка".into(),
    body: String = "".into(),
    url: String = "".into()
});
record!(Day {
    replies: i64 = 0,
    actions: u64 = 0,
    errors: u64 = 0,
    seconds: u64 = 0
});
record!(Data{profiles:Vec<Profile> =vec![Profile::standard()],current:usize=0,settings:Settings=Settings::default(),days:Map<String,Day> =Map::new(),notes:Vec<Note> =vec![],log:Vec<String> =vec![],queue:String=String::new()});
impl Data {
    pub fn p(&self) -> &Profile {
        &self.profiles[self.current]
    }
    pub fn pm(&mut self) -> &mut Profile {
        &mut self.profiles[self.current]
    }
    pub fn day(&mut self) -> &mut Day {
        self.days.entry(today()).or_default()
    }
    pub fn record(&mut self, s: &str) {
        self.log.insert(
            0,
            format!("{}   {}", chrono::Local::now().format("%d.%m %H:%M:%S"), s),
        );
        self.log.truncate(500)
    }
    pub fn validate(&mut self) -> Result<(), String> {
        if self.profiles.is_empty() || self.profiles.len() > 100 {
            return Err("Проверь набор профилей".into());
        }
        self.current = self.current.min(self.profiles.len() - 1);
        for p in &mut self.profiles {
            p.clean()?
        }
        Ok(())
    }
}
pub fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
