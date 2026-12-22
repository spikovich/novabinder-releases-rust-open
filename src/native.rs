mod editor;
mod form;
mod suggest;
use crate::{
    bridge::*,
    edit::Place,
    engine::*,
    layout::{self, Area, Content, Knob, Layout, Part, View},
    model::*,
    prompt::Prompt,
};
use editor::{Editor, Subject};
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{DataExchange::*, Diagnostics::ToolHelp::*, LibraryLoader::*, Memory::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn rgb(c: u32) -> u32 {
    ((c & 255) << 16) | (c & 0xff00) | ((c >> 16) & 255)
}
unsafe fn clipboard(hwnd: HWND, s: &str) -> bool {
    let v = wide(s);
    let n = v.len() * 2;
    let h = GlobalAlloc(GMEM_MOVEABLE, n);
    if h.is_null() {
        return false;
    }
    let dst = GlobalLock(h);
    if dst.is_null() {
        GlobalFree(h);
        return false;
    }
    std::ptr::copy_nonoverlapping(v.as_ptr(), dst.cast(), v.len());
    GlobalUnlock(h);
    if OpenClipboard(hwnd) == 0 {
        GlobalFree(h);
        return false;
    }
    let ok = EmptyClipboard() != 0 && !SetClipboardData(13, h).is_null();
    CloseClipboard();
    if !ok {
        GlobalFree(h);
    }
    ok
}
unsafe fn paste() -> bool {
    let mut keys: [INPUT; 4] = zeroed();
    for (i, key) in [VK_CONTROL, 0x56, 0x56, VK_CONTROL].into_iter().enumerate() {
        keys[i].r#type = INPUT_KEYBOARD;
        keys[i].Anonymous.ki.wVk = key;
        keys[i].Anonymous.ki.dwFlags = if i >= 2 { KEYEVENTF_KEYUP } else { 0 };
    }
    let sent = SendInput(4, keys.as_ptr(), size_of::<INPUT>() as _);
    if (1..4).contains(&sent) {
        let k = if sent == 2 { 2 } else { 3 };
        SendInput(
            4 - k,
            keys.as_ptr().add(k as usize),
            size_of::<INPUT>() as _,
        );
    }
    sent == 4
}
struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    orig: HGDIOBJ,
    bits: *mut u32,
}
impl Surface {
    unsafe fn new(w: i32, h: i32) -> Option<Self> {
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
        bi.bmiHeader.biWidth = w;
        bi.bmiHeader.biHeight = -h;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() {
            DeleteDC(dc);
            return None;
        }
        let orig = SelectObject(dc, bmp);
        if orig.is_null() {
            DeleteObject(bmp);
            DeleteDC(dc);
            return None;
        }
        Some(Self {
            dc,
            bmp,
            orig,
            bits: bits.cast(),
        })
    }
    unsafe fn grab(&self, x: i32, y: i32) -> Option<Patch> {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let ok = BitBlt(self.dc, 0, 0, W as _, H as _, screen, x, y, SRCCOPY);
        ReleaseDC(null_mut(), screen);
        if ok == 0 || GdiFlush() == 0 {
            return None;
        }
        Some(*self.bits.cast::<Patch>())
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.orig);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
unsafe fn fill(dc: HDC, x: i32, y: i32, w: i32, h: i32, c: u32) {
    let b = CreateSolidBrush(rgb(c));
    FillRect(
        dc,
        &RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
        b,
    );
    DeleteObject(b);
}
unsafe fn label(
    dc: HDC,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    s: &str,
    color: u32,
    size: i32,
    bold: bool,
    flags: u32,
) {
    let f = CreateFontW(
        -size,
        0,
        0,
        0,
        if bold { 600 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide("Segoe UI").as_ptr(),
    );
    let old = SelectObject(dc, f);
    SetTextColor(dc, rgb(color));
    SetBkMode(dc, TRANSPARENT as _);
    let mut r = RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    let mut chars = wide(s);
    DrawTextW(
        dc,
        chars.as_mut_ptr(),
        -1,
        &mut r,
        flags | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    SelectObject(dc, old);
    DeleteObject(f);
}
/// Draws text in several lines and returns the full height it needs. `shift` scrolls it.
unsafe fn paragraph(dc: HDC, a: Area, s: &str, size: i32, shift: i32) -> i32 {
    let face = wide("Segoe UI");
    let f = CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
    let saved = SaveDC(dc);
    SelectObject(dc, f);
    SetTextColor(dc, rgb(WHITE));
    SetBkMode(dc, TRANSPARENT as _);
    IntersectClipRect(dc, a.x, a.y, a.x + a.w, a.y + a.h);
    let chars = wide(s);
    let mut r = RECT {
        left: a.x,
        top: 0,
        right: a.x + a.w,
        bottom: 0,
    };
    let flags = DT_WORDBREAK | DT_NOPREFIX;
    DrawTextW(dc, chars.as_ptr() as _, -1, &mut r, flags | DT_CALCRECT);
    let height = r.bottom;
    r = RECT {
        left: a.x,
        top: a.y - shift,
        right: a.x + a.w,
        bottom: a.y - shift + height,
    };
    DrawTextW(dc, chars.as_ptr() as _, -1, &mut r, flags);
    RestoreDC(dc, saved);
    DeleteObject(f);
    height
}
const LEFT: u32 = DT_SINGLELINE | DT_VCENTER;
const MID: u32 = LEFT | DT_CENTER;
const WHITE: u32 = 0xf0f4fc;
const GRAY: u32 = 0xa7b5ca;
const DARK: u32 = 0x141b27;

// RAGE MP can change the window title and class. Match the executable owning
// the foreground window, without opening the process or reading its memory.
#[derive(Default)]
struct GameSearch {
    next: u64,
    pids: Vec<u32>,
    failed: bool,
}
impl GameSearch {
    unsafe fn refresh(&mut self, now: u64) {
        if now < self.next {
            return;
        }
        self.next = now + 2000;
        self.pids.clear();
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            self.failed = true;
            return;
        }
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as _;
        let mut ok = Process32FirstW(snapshot, &mut entry);
        self.failed = ok == 0;
        while ok != 0 {
            let name = entry
                .szExeFile
                .split(|&c| c == 0)
                .next()
                .unwrap_or_default();
            if gta_executable(&String::from_utf16_lossy(name)) {
                self.pids.push(entry.th32ProcessID);
            }
            ok = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }

    unsafe fn candidate(&self, window: HWND) -> Option<Target> {
        if self.pids.is_empty() {
            return None;
        }
        Target::from_window(window).filter(|t| self.pids.contains(&t.pid))
    }

    fn status(&self) -> &'static str {
        if self.failed {
            "Автопоиск недоступен • в игре нажми Ctrl + Alt + F6"
        } else if self.pids.is_empty() {
            "Ищу GTA V • для ручной привязки нажми Ctrl + Alt + F6 в игре"
        } else {
            "GTA V запущена • переключись в игру для подключения"
        }
    }
}

#[derive(Clone, Copy)]
struct Target {
    window: HWND,
    pid: u32,
    left: i32,
    top: i32,
    w: i32,
    h: i32,
    base: Option<Patch>,
}
impl Target {
    unsafe fn from_window(window: HWND) -> Option<Self> {
        let mut pid = 0;
        if window.is_null()
            || GetWindowThreadProcessId(window, &mut pid) == 0
            || pid == std::process::id()
            || IsWindowVisible(window) == 0
            || IsIconic(window) != 0
        {
            return None;
        }
        let r = rect(window);
        if r.right < 640 || r.bottom < 400 {
            return None;
        }
        Some(Self {
            window,
            pid,
            left: 0,
            top: 0,
            w: r.right,
            h: r.bottom,
            base: None,
        })
    }
    unsafe fn alive(&self) -> bool {
        let mut pid = 0;
        GetWindowThreadProcessId(self.window, &mut pid) != 0 && pid == self.pid
    }
    unsafe fn active(&self) -> bool {
        GetForegroundWindow() == self.window && self.alive()
    }
    /// Picture of the area around a point of the window and the area's corner.
    unsafe fn look(&self, scan: &Surface, center: (i32, i32)) -> Option<(Vec<u32>, i32, i32)> {
        let r = rect(self.window);
        let (w, h) = (SCAN_W as i32, SCAN_H as i32);
        if !self.active() || r.right < w || r.bottom < h {
            return None;
        }
        let x = (center.0 - w / 2).clamp(0, r.right - w);
        let y = (center.1 - h / 2).clamp(0, r.bottom - h);
        let at = absolute(self.window, x, y);
        let middle = absolute(self.window, x + w / 2, y + h / 2);
        if GetAncestor(WindowFromPoint(middle), GA_ROOT) != self.window {
            return None;
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let ok = BitBlt(scan.dc, 0, 0, w, h, screen, at.x, at.y, SRCCOPY);
        ReleaseDC(null_mut(), screen);
        if ok == 0 || GdiFlush() == 0 {
            return None;
        }
        let pixels = std::slice::from_raw_parts(scan.bits, SCAN_W * SCAN_H);
        Some((pixels.to_vec(), x, y))
    }
    unsafe fn test(&self, reader: &Surface) -> Signal {
        if !self.active() {
            return Signal::Background;
        }
        let Some(base) = &self.base else {
            return Signal::Missing;
        };
        let mut r: RECT = zeroed();
        if GetClientRect(self.window, &mut r) == 0 || r.right != self.w || r.bottom != self.h {
            return Signal::Missing;
        }
        let mut p = POINT {
            x: self.left,
            y: self.top,
        };
        if ClientToScreen(self.window, &mut p) == 0 {
            return Signal::Missing;
        }
        if GetAncestor(
            WindowFromPoint(POINT {
                x: p.x + W as i32 / 2,
                y: p.y + H as i32 / 2,
            }),
            GA_ROOT,
        ) != self.window
        {
            return Signal::Missing;
        }
        if reader
            .grab(p.x, p.y)
            .is_some_and(|pic| matches_patch(base, &pic))
        {
            Signal::Match
        } else {
            Signal::Missing
        }
    }
}
unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_ERASEBKGND => 1,
        WM_DESTROY => 0,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(h, &mut ps);
            let src = GetWindowLongPtrW(h, GWLP_USERDATA) as HDC;
            if !src.is_null() {
                BitBlt(
                    dc,
                    0,
                    0,
                    ps.rcPaint.right,
                    ps.rcPaint.bottom,
                    src,
                    0,
                    0,
                    SRCCOPY,
                );
            }
            EndPaint(h, &ps);
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
#[link(name = "runtimeobject")]
extern "system" {
    fn RoInitialize(init: u32) -> i32;
    fn RoUninitialize();
}
pub fn error(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            wide("Nova Rust").as_ptr(),
            MB_OK | MB_TOPMOST,
        );
    }
}
pub fn running() -> bool {
    unsafe {
        let h = FindWindowW(wide("NovaRustOverlay05").as_ptr(), null());
        if h.is_null() {
            return false;
        }
        focus_editor();
        true
    }
}
unsafe fn focus_editor() {
    let e = FindWindowW(null(), wide("Nova Rust").as_ptr());
    if !e.is_null() {
        ShowWindowAsync(e, SW_RESTORE);
        SetForegroundWindow(e);
    }
}
unsafe fn down(k: u16) -> bool {
    GetAsyncKeyState(k as _) < 0
}
unsafe fn pos() -> POINT {
    let mut p = zeroed();
    GetCursorPos(&mut p);
    p
}
unsafe fn inside(h: HWND) -> POINT {
    let mut p = pos();
    ScreenToClient(h, &mut p);
    p
}
unsafe fn rect(h: HWND) -> RECT {
    let mut r = zeroed();
    GetClientRect(h, &mut r);
    r
}
unsafe fn absolute(h: HWND, x: i32, y: i32) -> POINT {
    let mut pt = POINT { x, y };
    ClientToScreen(h, &mut pt);
    pt
}
unsafe fn bind(reader: &Surface, force: bool) -> Result<Target, String> {
    let mut t = Target::from_window(GetForegroundWindow()).ok_or("Открой окно игры и повтори")?;
    // A window-only binding needs neither a visible cursor nor a screen capture.
    if force {
        return Ok(t);
    }
    let mut p: POINT = zeroed();
    if GetCursorPos(&mut p) == 0
        || GetAncestor(WindowFromPoint(p), GA_ROOT) != t.window
        || ScreenToClient(t.window, &mut p) == 0
    {
        return Err("Покажи кнопку в игре и убери с неё другие окна".into());
    }
    t.left = p.x - W as i32 / 2;
    t.top = p.y - H as i32 / 2;
    if t.left < 0 || t.top < 0 || t.left + W as i32 > t.w || t.top + H as i32 > t.h {
        return Err("Наведи на кнопку внутри окна".into());
    }
    let pt = absolute(t.window, t.left, t.top);
    let base = reader.grab(pt.x, pt.y).ok_or("Ошибка снимка")?;
    if !valid_patch(&base) || !t.active() {
        return Err("Наведи на жёлтую часть кнопки и повтори Ctrl + Alt + F8".into());
    }
    t.base = Some(base);
    Ok(t)
}
unsafe fn locate(t: &Target, p: &Profile, key: &str) -> Result<POINT, String> {
    let r = rect(t.window);
    let (x, y) = spot(p, key, r.right, r.bottom)?;
    Ok(absolute(t.window, x, y))
}
unsafe fn read_id(t: &Target, p: &Profile, mouse: bool) -> Result<String, String> {
    use windows::{
        Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
        Media::Ocr::OcrEngine,
        Storage::Streams::DataWriter,
    };
    let pt = if mouse {
        pos()
    } else {
        locate(t, p, "header")?
    };
    let half = if mouse { 50 } else { 225 };
    let width = half * 4;
    let img = Surface::new(width, 100).ok_or("Нет буфера")?;
    let screen = GetDC(null_mut());
    if screen.is_null() {
        return Err("Нет экрана".into());
    }
    let ok = StretchBlt(
        img.dc,
        0,
        0,
        width,
        100,
        screen,
        pt.x - half,
        pt.y - 25,
        half * 2,
        50,
        SRCCOPY,
    );
    ReleaseDC(null_mut(), screen);
    GdiFlush();
    if ok == 0 {
        return Err("Нет заголовка".into());
    }
    let read = || -> windows::core::Result<String> {
        let data = DataWriter::new()?;
        data.WriteBytes(std::slice::from_raw_parts(
            img.bits.cast(),
            width as usize * 100 * 4,
        ))?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &data.DetachBuffer()?,
            BitmapPixelFormat::Bgra8,
            width,
            100,
        )?;
        Ok(OcrEngine::TryCreateFromUserProfileLanguages()?
            .RecognizeAsync(&bitmap)?
            .get()?
            .Text()?
            .to_string())
    };
    let text = read().map_err(|_| "Windows OCR недоступен")?;
    one_id(&text)
        .map(String::from)
        .ok_or("Неоднозначный ID. Проверь заголовок.".into())
}
unsafe fn field(t: &Target, p: &Profile) -> Result<Vec<u32>, String> {
    let point = locate(t, p, "reply_field")?;
    if GetAncestor(WindowFromPoint(point), GA_ROOT) != t.window {
        return Err("Поле ответа перекрыто другим окном".into());
    }
    let left = (t.w as f32 * 0.15) as i32;
    let right = (t.w as f32 * 0.30) as i32;
    let origin = absolute(t.window, 0, 0);
    let x = (point.x - left).max(origin.x);
    let end = (point.x + right).min(origin.x + t.w);
    let w = end - x;
    if w <= 0 {
        return Err("Нет поля ответа".into());
    }
    let buf = Surface::new(w, 17).ok_or("Ошибка буфера поля")?;
    let dc = GetDC(null_mut());
    if dc.is_null() {
        return Err("Нет экрана".into());
    }
    let ok = BitBlt(buf.dc, 0, 0, w, 17, dc, x, point.y - 8, SRCCOPY);
    ReleaseDC(null_mut(), dc);
    if ok == 0 || GdiFlush() == 0 {
        return Err("Поле не видно".into());
    }
    Ok(std::slice::from_raw_parts(buf.bits, w as usize * 17).to_vec())
}
unsafe fn key(code: u16, up: bool, unicode: bool) -> bool {
    let mut x: INPUT = zeroed();
    x.r#type = INPUT_KEYBOARD;
    if unicode {
        x.Anonymous.ki.wScan = code
    } else {
        x.Anonymous.ki.wVk = code
    }
    x.Anonymous.ki.dwFlags =
        (if up { KEYEVENTF_KEYUP } else { 0 }) | (if unicode { KEYEVENTF_UNICODE } else { 0 });
    SendInput(1, &x, size_of::<INPUT>() as _) == 1
}
unsafe fn combo(k: &str) -> Result<(), String> {
    let keys = parse_key(k).ok_or_else(|| format!("Неизвестная клавиша {k}"))?;
    if keys.iter().any(|k| *k < 8) {
        return Err("Используй шаг «Клик»".into());
    }
    let mut ok = true;
    for x in &keys {
        ok &= key(*x, false, false)
    }
    for x in keys.iter().rev() {
        ok &= key(*x, true, false)
    }
    if ok {
        Ok(())
    } else {
        Err("Windows отклонила ввод".into())
    }
}
struct Task {
    baseline: Vec<u32>,
    limit: usize,
    deadline: Option<u64>,
    ops: VecDeque<Op>,
    title: String,
    count: bool,
    due: u64,
    start: POINT,
    queued: Option<String>,
    pixel: Option<u64>,
    reply: bool,
    clip: u32,
    remaining: VecDeque<u16>,
    wait_keys: u64,
    // Only a request from the settings window may wait for initial focus.
    focus_until: Option<u64>,
    chat_after: Option<bool>,
    /// Click in progress: target point and whether the button is already down.
    /// Clicks advance one stage per timer tick instead of sleeping in the window thread.
    press: Option<(POINT, bool)>,
    /// Draft check: the field's text is selected / clipboard number before Ctrl+C and
    /// how long to wait for a copy.
    selected: bool,
    probe: Option<(u32, u64)>,
    /// Player ID read when the action started and failed attempts in a row.
    who: Option<String>,
    tries: u8,
}
const DRAFT: &str = "В поле уже есть текст. Ответ не вставлен.";
impl Drop for Task {
    fn drop(&mut self) {
        // A task stopped mid-click must not leave the left button held down.
        self.release()
    }
}
impl Task {
    /// Lets go of a held left button. Call it before moving the cursor back, so a stopped
    /// click does not turn into a drag.
    fn release(&mut self) {
        if matches!(self.press.take(), Some((_, true))) {
            unsafe { mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0) }
        }
    }
    /// Ends the task at any stage. A draft must not stay selected, otherwise the next key
    /// typed by the user would replace it.
    unsafe fn finish(&mut self, t: Option<&Target>) {
        self.release();
        if std::mem::take(&mut self.selected) && t.is_some_and(|t| t.active()) {
            let _ = combo("End");
        }
    }
    unsafe fn new(
        ops: Vec<Op>,
        title: String,
        count: bool,
        queued: Option<String>,
        now: u64,
    ) -> Self {
        let reply = ops.contains(&Op::Check)
            || ops
                .iter()
                .any(|op| matches!(op,Op::Click(k) if k.starts_with("menu_")||k=="reply_field"));
        Self {
            baseline: vec![],
            limit: 16,
            deadline: None,
            ops: ops.into(),
            title,
            count,
            due: now + 50,
            start: pos(),
            queued,
            pixel: None,
            reply,
            clip: 0,
            remaining: VecDeque::new(),
            wait_keys: now + 1100,
            focus_until: None,
            chat_after: None,
            press: None,
            selected: false,
            probe: None,
            who: None,
            tries: 0,
        }
    }
    unsafe fn run(
        &mut self,
        now: u64,
        t: &Target,
        p: &Profile,
        h: HWND,
        reader: &Surface,
    ) -> Result<bool, String> {
        if let Some(deadline) = self.focus_until {
            if now >= deadline {
                return Err("Не удалось вернуть фокус в игру. Ввод отменён.".into());
            }
            if !t.active() || IsIconic(t.window) != 0 {
                return Ok(false);
            }
            self.focus_until = None;
            self.start = pos();
            self.wait_keys = now + 1100;
            self.due = now + 150;
        }
        if !t.active() {
            return Err("Игра потеряла фокус".into());
        }
        if now < self.due {
            return Ok(false);
        }
        if [16, 17, 18].into_iter().any(|k| down(k)) {
            if now < self.wait_keys {
                return Ok(false);
            }
            return Err("Нажата клавиша-модификатор".into());
        }
        if let Some((pt, down)) = self.press {
            if !down {
                if GetAncestor(WindowFromPoint(pos()), GA_ROOT) != t.window
                    || pos().x.abs_diff(pt.x) > 3
                    || pos().y.abs_diff(pt.y) > 3
                {
                    self.press = None;
                    return Err("Курсор сместился".into());
                }
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                self.press = Some((pt, true));
                self.due = now + p.timing.hold_ms.min(180);
            } else {
                mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
                self.press = None;
                self.due = now + p.timing.after_click_ms.min(2000);
            }
            return Ok(false);
        }
        if self.reply && !self.remaining.is_empty() && t.test(reader) != Signal::Match {
            return Err("Репорт не подтверждён".into());
        }
        if !self.remaining.is_empty() {
            for _ in 0..if p.timing.type_delay_ms > 0 { 1 } else { 16 } {
                if let Some(c) = self.remaining.pop_front() {
                    if !key(c, false, true) || !key(c, true, true) {
                        return Err("Ввод отклонён".into());
                    }
                }
            }
            self.due = now + p.timing.type_delay_ms.min(1000);
            return Ok(false);
        }
        let Some(op) = self.ops.pop_front() else {
            // Nothing left to do: the report may already be closed by the last action.
            return Ok(true);
        };
        // Only steps that touch the report need it on screen. A pause after
        // "Закрыть обращение" must not fail because the report is gone.
        if self.reply && !matches!(op, Op::Wait(_)) && t.test(reader) != Signal::Match {
            return Err("Репорт не подтверждён".into());
        }
        match op {
            Op::Click(ref k) | Op::Move(ref k) => {
                let pt = locate(t, p, k)?;
                if GetAncestor(WindowFromPoint(pt), GA_ROOT) != t.window {
                    return Err("Точка перекрыта другим окном".into());
                }
                if SetCursorPos(pt.x, pt.y) == 0 {
                    return Err("Курсор недоступен".into());
                }
                if matches!(op, Op::Click(_)) {
                    self.press = Some((pt, false));
                    self.due = now + p.timing.pre_click_ms.min(250);
                }
            }
            Op::Wait(ms) => self.due = now + ms.min(60000),
            Op::Key(k) => combo(&k)?,
            Op::Text(x, typing) => {
                if x.trim().is_empty() || x.len() > 8192 || x.chars().any(char::is_control) {
                    return Err("Пустой или некорректный текст".into());
                }
                // The game may answer Ctrl+C later than the check waited for it.
                if let Some((number, _)) = self.probe.take() {
                    if number != GetClipboardSequenceNumber() {
                        self.selected = true;
                        return Err(DRAFT.into());
                    }
                }
                self.limit = (x.chars().count() * 2).clamp(16, 80);
                if typing {
                    self.remaining = x.encode_utf16().collect()
                } else {
                    if !clipboard(h, &x) || GetClipboardOwner() != h || !t.active() {
                        return Err("Буфер обмена недоступен".into());
                    }
                    self.clip = GetClipboardSequenceNumber();
                    if !paste() {
                        return Err("Windows не приняла Ctrl+V".into());
                    }
                }
            }
            // Copying an empty field leaves the clipboard alone, so its number tells whether
            // there is a draft. No screen thresholds or field borders are involved.
            Op::Draft => match self.probe {
                None if !self.selected => {
                    combo("Ctrl+A")?;
                    self.selected = true;
                    self.ops.push_front(op);
                    self.due = now + 30;
                }
                None => {
                    let number = GetClipboardSequenceNumber();
                    combo("Ctrl+C")?;
                    self.probe = Some((number, now + 200));
                    self.ops.push_front(op);
                    self.due = now + 25;
                }
                Some((number, _)) if number != GetClipboardSequenceNumber() => {
                    return Err(DRAFT.into())
                }
                Some((_, until)) if now < until => {
                    self.ops.push_front(op);
                    self.due = now + 25;
                }
                Some(_) => self.selected = false,
            },
            Op::Who | Op::Same => {
                let read = read_id(t, p, false);
                match read {
                    Ok(id) if op == Op::Who => {
                        self.who = Some(id);
                        self.tries = 0;
                    }
                    Ok(id) if self.who.as_ref() == Some(&id) => self.tries = 0,
                    // One bad frame must not cancel the reply.
                    _ if self.tries < 2 => {
                        self.tries += 1;
                        self.ops.push_front(op);
                        self.due = now + 75;
                    }
                    Ok(_) => {
                        return Err(
                            "Открыт другой игрок. Действие остановлено, проверь поле.".into()
                        )
                    }
                    Err(e) => return Err(format!("ID игрока не сверен: {e}")),
                }
            }
            Op::Before => {
                self.baseline = field(t, p)?;
                self.deadline = None;
            }
            Op::Check | Op::Sent => {
                if !self.baseline.is_empty() {
                    let now_field = field(t, p)?;
                    if changed(&self.baseline, &now_field) < self.limit {
                        if now >= *self.deadline.get_or_insert(now + 450) {
                            return Err(if op == Op::Sent {
                                "Исчезновение текста не подтверждено. Проверь репорт."
                            } else {
                                "Вставка не подтверждена, Enter отменён. Проверь точку «Поле ответа»."
                            }
                            .into());
                        }
                        self.ops.push_front(op);
                        self.due = now + 75;
                    } else {
                        self.deadline = None;
                        if op == Op::Check {
                            self.baseline = now_field
                        } else {
                            self.baseline.clear()
                        }
                    }
                }
            }
            Op::Enter => {
                if self.clip != 0 && self.clip != GetClipboardSequenceNumber() {
                    return Err("Буфер изменился до Enter".into());
                }
                combo("Enter")?;
                self.clip = 0;
            }
            Op::Pixel(id, color, timeout) => {
                let pt = locate(t, p, &id)?;
                let expected = u32::from_str_radix(color.trim_start_matches('#'), 16)
                    .map_err(|_| "Нужен цвет #RRGGBB")?;
                let dc = GetDC(null_mut());
                let c = GetPixel(dc, pt.x, pt.y);
                ReleaseDC(null_mut(), dc);
                if c != rgb(expected) {
                    if now >= *self.pixel.get_or_insert(now + timeout) {
                        return Err("Истекло ожидание цвета".into());
                    }
                    self.ops.push_front(Op::Pixel(id, color, timeout));
                    self.due = now + 80
                } else {
                    self.pixel = None
                }
            }
        }
        Ok(self.ops.is_empty()
            && self.remaining.is_empty()
            && self.press.is_none()
            && self.due <= now)
    }
}
const PANEL_W: i32 = 510;
const PANEL_H: i32 = 350;
const TABS: [&str; 7] = [
    "Репорт",
    "Ответы",
    "Клики",
    "Чат",
    "Команды",
    "Санкции",
    "Группы",
];
/// A slider or the corner of the panel held by the mouse. The window may move or change its
/// scale meanwhile, so the cursor is measured from where the drag began.
#[derive(Clone, Copy)]
enum Grip {
    Slider(Knob, Area),
    Corner {
        at: (i32, i32),
        width: i32,
        rows: i32,
    },
}
struct Panel {
    h: HWND,
    board: Surface,
    screen: Surface,
    reader: Surface,
    scan: Surface,
    layout: Layout,
    editing: bool,
    editor: Option<Editor>,
    grip: Option<(Grip, POINT, f32)>,
    /// Button in the preview and how far its text is scrolled / can be scrolled.
    shown: Option<String>,
    scroll: i32,
    overflow: i32,
    /// Search for the report label: next attempt, last place, times in a row.
    seek: u64,
    seen: ((i32, i32), u8),
    ctx: egui::Context,
    bus: Link,
    rev: u64,
    p: Arc<Profile>,
    s: Settings,
    search: GameSearch,
    target: Option<Target>,
    tab_target: Option<Target>,
    admin: bool,
    gate: Gate,
    manual: Option<bool>,
    reset_position: bool,
    keys: Vec<(String, Vec<u16>, bool)>,
    timer: Timer,
    clock: String,
    task: Option<Task>,
    prompt: Option<Prompt>,
    items: VecDeque<String>,
    pause: bool,
    issue_at: u64,
    slot: String,
    id: String,
    tab: usize,
    page: usize,
    group: usize,
    ring: bool,
    chat: bool,
    completion: Option<suggest::ChatKeys>,
    hover: Option<usize>,
    origin: Option<(i32, i32)>,
    tiles: Vec<(i32, i32, i32, i32, String)>,
    notice: String,
    until: u64,
    /// The notice is about the open report and goes away together with it.
    hint: bool,
    session: Instant,
    next: u64,
    seconds: u64,
    dirty: bool,
    prev_mode: u8,
    scale: f32,
    samples: u64,
    activity: u64,
    report_total: i64,
    labels: Vec<String>,
}
struct Buffers {
    board: Surface,
    screen: Surface,
    reader: Surface,
    scan: Surface,
}
impl Buffers {
    unsafe fn new() -> Option<Self> {
        let zoom = |n: i32| n * Knob::Scale.range().1 / 100 + 1;
        Some(Self {
            board: Surface::new(layout::MAX_W, layout::MAX_H)?,
            screen: Surface::new(zoom(layout::MAX_W), zoom(layout::MAX_H))?,
            reader: Surface::new(W as _, H as _)?,
            scan: Surface::new(SCAN_W as _, SCAN_H as _)?,
        })
    }
}
impl Panel {
    fn new(bus: Link, ctx: egui::Context, h: HWND, buffers: Buffers) -> Self {
        Self {
            bus,
            ctx,
            h,
            board: buffers.board,
            screen: buffers.screen,
            reader: buffers.reader,
            scan: buffers.scan,
            layout: Layout::default(),
            editing: false,
            editor: None,
            grip: None,
            shown: None,
            scroll: 0,
            overflow: 0,
            seek: 0,
            seen: ((0, 0), 0),
            rev: 0,
            p: Arc::new(Profile::default()),
            s: Settings::default(),
            search: GameSearch::default(),
            target: None,
            tab_target: None,
            gate: Default::default(),
            admin: false,
            manual: None,
            reset_position: false,
            keys: vec![],
            timer: Default::default(),
            clock: String::new(),
            task: None,
            prompt: None,
            items: VecDeque::new(),
            pause: false,
            issue_at: 0,
            slot: String::new(),
            id: String::new(),
            tab: 0,
            page: 0,
            group: 0,
            ring: false,
            chat: false,
            completion: None,
            hover: None,
            origin: None,
            tiles: vec![],
            notice: String::new(),
            until: 0,
            hint: false,
            session: Instant::now(),
            next: 0,
            seconds: 1000,
            dirty: true,
            prev_mode: 0,
            scale: 1.,
            samples: 0,
            activity: 0,
            report_total: 0,
            labels: vec![],
        }
    }
    fn now(&self) -> u64 {
        self.session.elapsed().as_millis() as u64
    }
    fn log(&mut self, s: &str) {
        self.flash(s);
        emit(&self.bus, Event::Log(s.into()));
        self.ctx.request_repaint();
    }
    fn flash(&mut self, s: &str) {
        self.notify(s, false)
    }
    fn notify(&mut self, s: &str, hint: bool) {
        let now = self.now();
        self.hint = hint;
        // Repeated clicks do not keep the same notice on screen.
        if self.until > now && self.notice == s {
            return;
        }
        self.notice = s.into();
        self.until = now + 2200;
        self.dirty = true
    }
    fn refresh(&mut self) {
        let b = self.bus.lock().unwrap();
        if b.count != self.report_total {
            self.report_total = b.count;
            self.dirty = true
        }
        if b.rev == self.rev {
            return;
        }
        if self.p.id != b.profile.id || self.s.chat_key != b.settings.chat_key {
            self.chat = false;
        }
        if self.p.id != b.profile.id || self.s.send != b.settings.send {
            self.prompt = None;
        }
        self.p = b.profile.clone();
        self.s = b.settings.clone();
        self.rev = b.rev;
        self.labels = b.notes.clone();
        self.scale = View::of(&self.s, &self.p.quick).scale as f32 / 100.;
        self.gate.hold = Some(self.s.hold.min(2000));
        self.dirty = true;
        let mut keys = BTreeMap::new();
        for (k, _, v) in SERVICE {
            keys.insert(parse_key(v).unwrap(), k.into());
        }
        for (k, v) in &self.p.hotkeys {
            if let Some(code) = parse_key(v) {
                keys.entry(code).or_insert(k.clone());
            }
        }
        for b in &self.p.buttons {
            if let Some(code) = parse_key(&b.hotkey) {
                keys.entry(code).or_insert(format!("do:{}", b.id));
            }
        }
        if let Some(k) = parse_key(&self.s.chat_key) {
            keys.entry(k).or_insert("chat".into());
        }
        keys.entry(vec![13]).or_insert("enter".into());
        self.keys = keys.into_iter().map(|(k, v)| (v, k, true)).collect();
    }
    unsafe fn focus(&mut self, page: usize) {
        emit(&self.bus, Event::Show(page));
        self.ctx.request_repaint();
        focus_editor()
    }
    unsafe fn trigger(&mut self, id: &str, review: bool) {
        self.end_completion();
        if !self.s.enabled
            || self.task.is_some()
            || self.prompt.is_some()
            || self.editing
            || !self.items.is_empty() && !self.pause
        {
            return;
        }
        let Some(t) = self.target else { return };
        let Some(b) = self.p.get(id).cloned() else {
            return;
        };
        if self.gate.state == State::Checking && matches!(b.kind.as_str(), "reply" | "click") {
            self.notify("Проверяю репорт", true);
            return;
        }
        if !t.active() {
            return;
        }
        if review {
            emit(&self.bus, Event::Edit(b.id, self.id.clone(), self.chat));
            self.ctx.request_repaint();
            focus_editor();
            return;
        }
        if Prompt::needed(&b, &self.s, &self.id) {
            self.until = 0;
            self.prompt = Some(Prompt::new(b, &self.id, self.chat));
            self.dirty = true;
            return;
        }
        match planned(&b, &self.p, &self.s, &self.id, self.chat) {
            Ok(ops) => self.start_button(b, ops),
            Err(x) => self.log(&x),
        }
    }
    unsafe fn start_button(&mut self, b: Button, ops: Vec<Op>) {
        if !self.s.enabled
            || self.task.is_some()
            || (!self.items.is_empty() && !self.pause)
            || !self.target.as_ref().is_some_and(|t| t.active())
        {
            return;
        }
        let count = b.count && b.kind == "reply" && b.send && self.s.send;
        let chat = matches!(b.kind.as_str(), "command" | "punish" | "chat");
        let open = !ops.contains(&Op::Enter);
        let mut task = Task::new(ops, b.title, count, None, self.now());
        task.chat_after = chat.then_some(open);
        self.task = Some(task);
        self.dirty = true;
    }
    fn id_to(&mut self, v: String) {
        self.id = v.clone();
        self.bus.lock().unwrap().id = v;
        self.dirty = true;
    }
    unsafe fn ocr(&mut self) {
        let Some(t) = self.target.filter(|t| t.active()) else {
            return;
        };
        self.id_to(String::new());
        match read_id(&t, &self.p, false) {
            Ok(id) => {
                self.notify(&format!("Проверь ID  {id}"), true);
                self.id_to(id)
            }
            Err(x) => self.flash(&x),
        }
    }
    unsafe fn stop(&mut self) {
        self.end_completion();
        self.prompt = None;
        if let Some(mut t) = self.task.take() {
            t.finish(self.target.as_ref());
            if t.focus_until.is_none()
                && self.p.behavior.return_cursor
                && self.target.is_some_and(|t| t.active())
            {
                SetCursorPos(t.start.x, t.start.y);
            }
        }
        self.items.clear();
        self.pause = false;
        self.log("Выполнение остановлено")
    }
    unsafe fn queue(&mut self, q: Vec<String>) {
        if !self.s.send || q.is_empty() || !self.s.enabled {
            self.log("Проверь очередь, включение и Enter");
            return;
        }
        if self.task.is_some() || self.prompt.is_some() || !self.items.is_empty() {
            self.flash("Очередь уже запущена");
            return;
        }
        if let Some(t) = self.target {
            SetForegroundWindow(t.window);
            self.items = q.into();
            self.issue_at = self.now() + 500;
            self.pause = false;
            self.flash("Очередь • пауза Ctrl+F10")
        } else {
            self.log("Сначала переключись в GTA V или привяжи окно через Ctrl + Alt + F6")
        }
    }
    unsafe fn request(&mut self, r: Request) {
        match r {
            Request::Run(title, ops, count) => {
                if self.task.is_some()
                    || self.prompt.is_some()
                    || !self.s.enabled
                    || !self.items.is_empty()
                {
                    self.log("Биндер занят или выключен");
                    return;
                }
                if let Some(t) = self.target {
                    if IsIconic(t.window) != 0 {
                        ShowWindowAsync(t.window, SW_RESTORE);
                    }
                    SetForegroundWindow(t.window);
                    let mut task = Task::new(ops, title, count, None, self.now());
                    task.focus_until = Some(self.now() + 3000);
                    self.task = Some(task);
                } else {
                    self.log("Сначала переключись в GTA V или привяжи окно через Ctrl + Alt + F6")
                }
            }
            Request::Pick(k) => {
                self.slot = k;
                self.flash("Снять точку • F8")
            }
            Request::Timer => {
                self.timer.toggle(self.now());
                self.dirty = true
            }
            Request::Reset => {
                self.timer = Timer::default();
                self.dirty = true
            }
            Request::Stop => self.stop(),
            Request::Queue(q) => self.queue(q),
            Request::Pause => {
                self.pause = !self.pause;
                if !self.pause {
                    if let Some(t) = self.target {
                        SetForegroundWindow(t.window);
                        self.issue_at = self.now() + 500;
                    }
                }
                self.flash(if self.pause {
                    "Очередь приостановлена"
                } else {
                    "Очередь продолжена"
                })
            }
            Request::ResetPos => {
                self.reset_position = true;
                self.manual = Some(true);
                self.dirty = true;
            }
            Request::Arrange => self.set_editing(true),
            Request::Refresh => self.dirty = true,
        }
    }
    unsafe fn attach(&mut self, t: Target, manual: Option<bool>, message: &str) {
        self.end_completion();
        // Never carry an in-flight action, queued commands or a player's ID
        // over to a newly selected window.
        if self.task.is_some() || !self.items.is_empty() {
            self.stop();
        }
        if self.ring {
            self.close_ring();
        }
        self.target = Some(t);
        self.prompt = None;
        self.tab_target = None;
        self.admin = false;
        self.chat = false;
        self.tab = 0;
        self.page = 0;
        self.id_to(String::new());
        self.gate = Gate::default();
        self.gate.hold = Some(self.s.hold.min(2000));
        if t.base.is_some() {
            self.gate.sample(self.now(), Signal::Match);
        }
        self.manual = manual;
        self.samples = 0;
        self.next = 0;
        self.log(message);
    }

    unsafe fn update_target(&mut self, now: u64) {
        if let Some(t) = &self.target {
            if t.alive() {
                return;
            }
            if self.task.is_some() || !self.items.is_empty() {
                self.stop();
            }
            self.target = None;
            self.editing = false;
            self.grip = None;
            self.prompt = None;
            self.tab_target = None;
            self.manual = None;
            self.slot.clear();
            self.id_to(String::new());
            self.search.next = 0;
            self.next = 0;
            self.log("Окно игры закрыто. Ищу GTA V…");
        }
        self.search.refresh(now);
        if let Some(t) = self.search.candidate(GetForegroundWindow()) {
            self.attach(t, self.manual, "GTA V подключена • F7 — панель");
        }
    }

    unsafe fn action(&mut self, k: &str) {
        self.dirty = true;
        if self.prompt.is_some() {
            match k {
                "escape" | "enter" | "popup" | "stop" | "toggle" | "settings" => self.prompt = None,
                _ => return,
            }
            if k == "popup" {
                return;
            }
        }
        if matches!(k, "bind" | "tab" | "force") {
            match bind(&self.reader, k == "force") {
                Ok(t) if k == "tab" => {
                    if self
                        .target
                        .is_some_and(|x| x.window == t.window && x.pid == t.pid)
                    {
                        self.tab_target = Some(t);
                        self.flash("Метка вкладки записана");
                    } else {
                        self.log("Сначала привяжи окно игры")
                    }
                }
                Ok(t) if k == "force" => {
                    self.attach(t, Some(true), "Окно привязано вручную • F7 — панель")
                }
                Ok(t) => self.attach(t, None, "Метка репорта записана • F7 — панель"),
                Err(e) => {
                    self.log(&e);
                    error(&e)
                }
            }
            return;
        }
        if k == "settings" {
            self.focus(0);
            return;
        }
        if k == "toggle" {
            self.s.enabled = !self.s.enabled;
            if !self.s.enabled {
                self.stop()
            }
            emit(&self.bus, Event::Enabled(self.s.enabled));
            self.flash(if self.s.enabled {
                "Биндер включён"
            } else {
                "Биндер выключен"
            });
            return;
        }
        if !self.s.enabled {
            return;
        }
        if self.chat && k.starts_with("do:") {
            return;
        }
        match k {
            "manual" => {
                self.manual = None;
                self.flash("Показ по профилю")
            }
            "capture" => {
                if let Some(t) = self.target {
                    let pos = inside(t.window);
                    let r = rect(t.window);
                    if pos.x < 0 || pos.y < 0 || pos.x >= r.right || pos.y >= r.bottom {
                        return;
                    }
                    let key = if self.slot.is_empty() {
                        "reply_field".into()
                    } else {
                        std::mem::take(&mut self.slot)
                    };
                    let mut point = self.p.points.get(&key).cloned().unwrap_or_default();
                    point.ready = true;
                    point.source = "manual".into();
                    point.x = pos.x as f64 / r.right as f64;
                    point.y = pos.y as f64 / r.bottom as f64;
                    self.flash(&format!("Готово  •  {}", point.name));
                    emit(&self.bus, Event::Point(key, point));
                    self.ctx.request_repaint();
                }
            }
            "popup" if self.prev_mode == 3 => self.end_completion(),
            "popup" | "escape" if self.editing => self.set_editing(false),
            "popup" => self.manual = Some(self.prev_mode != 2),
            "ocr" => self.ocr(),
            "num" => {
                if let Some(t) = self.target {
                    match read_id(&t, &self.p, true) {
                        Ok(id) => {
                            self.id_to(id.clone());
                            emit(&self.bus, Event::Number(id));
                            self.ctx.request_repaint();
                            focus_editor()
                        }
                        Err(x) => self.flash(&x),
                    }
                }
            }
            "notes" => self.focus(9),
            "find" => self.focus(99),
            "ring" => {
                if !self.chat {
                    self.open_ring()
                }
            }
            "issue_start" => {
                let q = self.bus.lock().unwrap().queue.clone();
                self.queue(q)
            }
            "issue_pause" => self.request(Request::Pause),
            "timer_toggle" => self.request(Request::Timer),
            "timer_reset" => self.request(Request::Reset),
            "stop" => self.stop(),
            "reports_plus" => emit(&self.bus, Event::Count(1)),
            "reports_minus" => emit(&self.bus, Event::Count(-1)),
            "reply_no_send" => {
                self.s.send = !self.s.send;
                emit(&self.bus, Event::ReplyMode(self.s.send))
            }
            "chat" => {
                if self.task.is_none() && !self.chat && self.gate.state == State::Hidden {
                    self.chat = true;
                    self.tab = 3;
                    self.page = 0;
                    self.begin_completion();
                }
            }
            "enter" | "escape" => {
                if self.chat {
                    self.chat = false;
                    self.tab = 0
                }
                if self.ring {
                    self.close_ring()
                }
            }
            _ => {
                if let Some(id) = k.strip_prefix("do:") {
                    self.trigger(id, false)
                }
            }
        }
    }
    unsafe fn progress(&mut self, now: u64) {
        let Some(t) = self.target else { return };
        if self.task.is_none() && now >= self.issue_at && !self.pause && !self.items.is_empty() {
            if !self.s.send || !t.active() {
                self.pause = true;
                self.log("Очередь на паузе. Проверь фокус и Enter.");
                return;
            }
            let text = self.items.front().unwrap().clone();
            self.task = Some(Task::new(
                chat(&text, &self.s, &self.p, true),
                "Выдача".into(),
                false,
                Some(text),
                now,
            ));
        }
        let Some(task) = &mut self.task else { return };
        let result = task.run(now, &t, &self.p, self.h, &self.reader);
        if matches!(result, Ok(false)) {
            return;
        }
        let mut x = self.task.take().unwrap();
        x.finish(Some(&t));
        if x.focus_until.is_none() && self.p.behavior.return_cursor && t.active() {
            SetCursorPos(x.start.x, x.start.y);
        }
        let ok = result.is_ok();
        if ok {
            if let Some(open) = x.chat_after {
                self.chat = open;
            }
        }
        let msg = match result {
            Ok(_) => format!("Готово  •  {}", x.title),
            Err(e) => format!("{}  •  {e}", x.title),
        };
        if let Some(text) = x.queued.take() {
            if ok {
                self.items.pop_front();
                emit(&self.bus, Event::Sent(text));
                self.issue_at = now + self.s.issue_ms.clamp(600, 15000);
            } else {
                self.pause = true
            }
        }
        // The reason of a failure stays even if the report is already closed.
        self.notify(&msg, ok && x.reply);
        emit(&self.bus, Event::Done(msg, ok, x.count));
        self.ctx.request_repaint();
    }
    unsafe fn open_ring(&mut self) {
        if self.ring {
            self.close_ring();
            return;
        }
        let mut old = zeroed();
        GetWindowRect(self.h, &mut old);
        self.origin = Some((old.left, old.top));
        let cur = pos();
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as _;
        GetMonitorInfoW(MonitorFromPoint(cur, MONITOR_DEFAULTTONEAREST), &mut mi);
        let ww = (PANEL_W as f32 * self.scale) as i32;
        let hh = (PANEL_H as f32 * self.scale) as i32;
        let x = (cur.x - ww / 2)
            .min(mi.rcWork.right - ww)
            .max(mi.rcWork.left);
        let y = (cur.y - hh / 2)
            .min(mi.rcWork.bottom - hh)
            .max(mi.rcWork.top);
        SetWindowPos(
            self.h,
            HWND_TOPMOST,
            x,
            y,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE,
        );
        self.ring = true;
        self.dirty = true;
    }
    unsafe fn close_ring(&mut self) {
        if let Some((x, y)) = self.origin.take() {
            SetWindowPos(
                self.h,
                null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER,
            );
        }
        self.ring = false;
        self.dirty = true;
    }
    unsafe fn tick(&mut self) -> bool {
        let now = self.now();
        let req = {
            let mut b = self.bus.lock().unwrap();
            if b.shutdown {
                return false;
            }
            std::mem::take(&mut b.req)
        };
        self.refresh();
        self.update_target(now);
        if !self.s.enabled || !self.target.as_ref().is_some_and(|t| t.active()) {
            self.prompt = None;
            self.end_completion();
            if self.chat {
                self.chat = false;
                self.tab = 0;
                self.dirty = true;
            }
        }
        for r in req {
            self.request(r)
        }
        self.poll_editor();
        self.poll_grip();
        self.relocate(now);
        let active = self.target.is_some_and(|t| t.active());
        let mut pressed = vec![];
        for (k, key, was) in &mut self.keys {
            if !active && k != "bind" && k != "tab" && k != "force" {
                *was = true;
                continue;
            }
            if hotkey_pressed(key, was, |key| down(key)) {
                pressed.push(k.clone())
            }
        }
        for k in pressed {
            self.action(&k)
        }
        self.poll_completion(now);
        if !self.s.enabled && (self.task.is_some() || !self.items.is_empty()) {
            self.stop()
        }
        self.progress(now);
        let sample = now >= self.next;
        if sample {
            self.next = now + 120;
            let mut status = self.search.status();
            let before = self.gate.state;
            let sig = if let Some(t) = self.target {
                if !t.active() {
                    if self.ring {
                        self.close_ring()
                    }
                    status = if self.task.as_ref().is_some_and(|t| t.focus_until.is_some()) {
                        "Вернись в игру для выполнения • ожидание до 3 секунд"
                    } else {
                        "Окно подключено • игра в фоне"
                    };
                    Signal::Background
                } else {
                    self.admin = self
                        .tab_target
                        .is_some_and(|z| z.test(&self.reader) == Signal::Match);
                    if self.task.is_some() {
                        status = "Выполняется действие";
                        Signal::Busy
                    } else if t.base.is_none() {
                        status = "Игра активна • F7 — панель";
                        Signal::Missing
                    } else {
                        self.samples += 1;
                        let x = t.test(&self.reader);
                        status = if x == Signal::Match {
                            "Репорт распознан"
                        } else {
                            "Окно активно • ориентир не виден"
                        };
                        x
                    }
                }
            } else {
                Signal::Background
            };
            let state = self.gate.sample(now, sig);
            if before != state {
                self.dirty = true;
                if state == State::Hidden {
                    self.id_to(String::new());
                    if self.hint {
                        self.until = 0
                    }
                }
                if before == State::Hidden && state == State::Ready {
                    self.tab = 0;
                    self.page = 0;
                    if self.p.behavior.report_id {
                        self.ocr()
                    }
                }
            }
            let (clock, fire) = self.timer.tick(now, &self.s);
            if self.clock != clock {
                self.clock = clock;
                self.dirty = true
            }
            if fire {
                if self.s.sound {
                    MessageBeepLocal(0x40);
                }
                self.flash("Таймер завершён")
            }
            if now >= self.seconds {
                self.seconds = now + 1000;
                if active {
                    self.activity += 1;
                    if self.activity >= 10 {
                        emit(&self.bus, Event::Active(self.activity));
                        self.activity = 0;
                    }
                }
            }
            let mut info = status.to_owned();
            if let Some(t) = &self.target {
                if t.base.is_some() {
                    info.push_str(&format!(" • Проверок репорта: {}", self.samples));
                } else {
                    info.push_str(" • Метка репорта не задана");
                }
            }
            if !self.items.is_empty() {
                info.push_str(&format!(" • В очереди: {}", self.items.len()));
            }
            let mut bus = self.bus.lock().unwrap();
            bus.status = info;
            bus.timer = self.clock.clone();
        }
        if self.until > 0 && now >= self.until {
            self.until = 0;
            self.dirty = true
        }
        let reported = self.gate.state != State::Hidden;
        let full = self.prompt.is_some()
            || self.ring
            || self.editing
            || self.manual.unwrap_or(match self.p.quick.show.as_str() {
                "always" => true,
                "panel" => self.admin || reported,
                "hotkey" => false,
                _ => reported || self.chat,
            });
        let front = self.target.is_some_and(|t| t.active()) || self.editing_text();
        let mode = if !front || !self.s.enabled {
            0
        } else if self.completion.as_ref().is_some_and(|c| c.model.visible()) {
            3
        } else if full {
            2
        } else if self.s.hud || self.until > 0 {
            1
        } else {
            0
        };
        let (x, y) = self.mouse();
        let hover = self
            .tiles
            .iter()
            .position(|(l, t, w, h, _)| x >= *l && y >= *t && x < l + w && y < t + h);
        if hover != self.hover {
            self.hover = hover;
            self.dirty = true;
            // The preview stays while the cursor is on it, so that it can be scrolled.
            let over = matches!(self.layout.at(x, y), Some((_, Part::Preview)));
            let next = hover.map(|i| self.tiles[i].4.clone());
            if next != self.shown && !(over && next.is_none()) {
                self.shown = next;
                self.scroll = 0;
            }
        }
        if mode != self.prev_mode {
            self.prev_mode = mode;
            self.dirty = true;
            if mode == 0 {
                ShowWindow(self.h, SW_HIDE);
            }
        }
        if sample && mode != 0 && !self.above_game() {
            self.dirty = true
        }
        if mode != 0 && self.dirty {
            self.arrange();
            if !self.ring {
                self.fit_panel();
            }
            self.draw(mode);
            self.dirty = false;
        }
        true
    }
    /// Overlays of other programs, such as Discord or NVIDIA, may stay above the panel.
    /// It has to be raised only when hidden or covered by the game itself.
    unsafe fn above_game(&self) -> bool {
        if IsWindowVisible(self.h) == 0
            || GetWindowLongPtrW(self.h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0
        {
            return false;
        }
        let Some(t) = &self.target else { return true };
        let mut w = self.h;
        // The order may change during the walk, so its length is limited.
        for _ in 0..256 {
            w = GetWindow(w, GW_HWNDPREV);
            if w.is_null() {
                return true;
            }
            if w == t.window {
                return false;
            }
        }
        true
    }
    unsafe fn fit_panel(&mut self) {
        let Some(t) = &self.target else { return };
        let r = rect(t.window);
        let mut origin: POINT = zeroed();
        let mut current: RECT = zeroed();
        if r.right <= 0
            || r.bottom <= 0
            || ClientToScreen(t.window, &mut origin) == 0
            || GetWindowRect(self.h, &mut current) == 0
        {
            return;
        }
        let saved = if self.reset_position {
            (origin.x + 18, origin.y + 85)
        } else {
            (current.left, current.top)
        };
        let (x, y) = panel_position(
            saved,
            (origin.x, origin.y),
            (r.right, r.bottom),
            self.extent(),
        );
        if (x, y) != (current.left, current.top)
            && SetWindowPos(
                self.h,
                null_mut(),
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
            ) == 0
        {
            return;
        }
        if self.reset_position {
            self.reset_position = false;
            emit(&self.bus, Event::Dock(x, y));
        }
    }
    /// Size of what is on screen now, in pixels.
    fn extent(&self) -> (i32, i32) {
        let (w, h) = if self.ring || self.prompt.is_some() || self.prev_mode == 3 {
            (PANEL_W, PANEL_H)
        } else {
            (self.layout.w, self.layout.h)
        };
        (
            (w as f32 * self.scale) as i32,
            (h as f32 * self.scale) as i32,
        )
    }
    unsafe fn arrange(&mut self) {
        let v = View::of(&self.s, &self.p.quick);
        if !v.tabs().contains(&self.tab) {
            self.tab = 0
        }
        let limit = self.target.map_or((i32::MAX, i32::MAX), |t| {
            let r = rect(t.window);
            let fit = |n: i32| (n as f32 / self.scale) as i32;
            (fit(r.right), fit(r.bottom))
        });
        let content = Content {
            items: self.deck().len(),
            page: self.page,
            edit: self.editing,
            add: matches!(self.tab, 0 | 1) || matches!(self.place(), Place::Group(_)),
        };
        self.layout = layout::build(&v, content, limit);
        self.page = self.layout.page;
    }
    /// The list open on the panel.
    fn place(&self) -> Place {
        match self.tab {
            0 => Place::Report,
            3 => Place::Chat,
            6 => match self.p.quick.groups.get(self.group) {
                Some(g) => Place::Group(g.id.clone()),
                None => Place::All,
            },
            _ => Place::All,
        }
    }
    unsafe fn set_editing(&mut self, on: bool) {
        if on && (self.task.is_some() || !self.items.is_empty()) {
            self.flash("Сначала дождись конца действия");
            return;
        }
        self.prompt = None;
        self.close_ring();
        self.end_completion();
        self.editing = on;
        self.grip = None;
        self.until = 0;
        self.dirty = true;
        if !on {
            self.close_editor()
        }
    }
    /// Applies a change of the appearance here at once and sends it to the settings.
    fn restyle(&mut self, save: bool, f: impl FnOnce(&mut View)) {
        let mut v = View::of(&self.s, &self.p.quick);
        f(&mut v);
        v.put(&mut self.s, &mut Arc::make_mut(&mut self.p).quick);
        self.scale = v.scale as f32 / 100.;
        self.dirty = true;
        if save {
            emit(&self.bus, Event::Look(Box::new(v)));
            self.ctx.request_repaint();
        }
    }
    unsafe fn poll_grip(&mut self) {
        let Some((grip, origin, scale)) = self.grip else {
            return;
        };
        let held = down(VK_LBUTTON) && self.editing;
        let p = pos();
        let x = ((p.x - origin.x) as f32 / scale) as i32;
        let y = ((p.y - origin.y) as f32 / scale) as i32;
        if !held {
            self.grip = None
        }
        self.restyle(!held, |v| match grip {
            Grip::Slider(k, bar) => v.slide(k, bar, x),
            Grip::Corner { at, width, rows } => {
                let step = v.get(Knob::Button) + 5;
                v.set(Knob::Width, (width + x - at.0) / 10 * 10);
                v.set(
                    Knob::Rows,
                    rows + ((y - at.1) as f32 / step as f32).round() as i32,
                );
            }
        });
    }
    unsafe fn press(&mut self, a: Area, part: Part, right: bool) {
        let step = |k: Knob, sign: i32| move |v: &mut View| v.set(k, v.get(k) + sign * k.range().2);
        let grip = |panel: &Panel, g: Grip| {
            let mut r: RECT = zeroed();
            GetWindowRect(panel.h, &mut r);
            let corner = POINT {
                x: r.left,
                y: r.top,
            };
            Some((g, corner, panel.scale))
        };
        match part {
            Part::Drag => {
                ReleaseCapture();
                SendMessageW(
                    self.h,
                    WM_NCLBUTTONDOWN,
                    HTCAPTION as _,
                    GetMessagePos() as _,
                );
                let mut r = zeroed();
                if GetWindowRect(self.h, &mut r) != 0 {
                    emit(&self.bus, Event::Dock(r.left, r.top));
                }
            }
            Part::Gear => self.set_editing(!self.editing),
            Part::Menu => self.focus(0),
            Part::Fold => {
                self.manual = Some(self.prev_mode != 2);
                if self.editing {
                    self.set_editing(false)
                }
            }
            Part::Tab(i) => {
                self.tab = i;
                self.page = 0
            }
            Part::Prev => self.turn(-1),
            Part::Next => self.turn(1),
            Part::Group => {
                let n = self.p.quick.groups.len();
                if n == 0 {
                    return;
                }
                if right && self.editing {
                    let g = &self.p.quick.groups[self.group.min(n - 1)];
                    let subject = Subject::Group(g.id.clone(), g.title.clone());
                    self.open_editor(subject);
                    return;
                }
                if self.tab == 6 {
                    self.group = (self.group + 1) % n
                }
                self.tab = 6;
                self.page = 0
            }
            Part::Id => self.ocr(),
            Part::Timer => self.request(Request::Timer),
            Part::Find => self.focus(99),
            Part::Add => {
                let b = Button {
                    title: String::new(),
                    ..Default::default()
                };
                self.open_editor(Subject::Button(Box::new(b), self.place()))
            }
            Part::NewGroup => self.open_editor(Subject::Group(uid(), String::new())),
            Part::Less(k) => self.restyle(true, step(k, -1)),
            Part::More(k) => self.restyle(true, step(k, 1)),
            Part::Bar(k) => self.grip = grip(self, Grip::Slider(k, a)),
            Part::Corner => {
                let v = View::of(&self.s, &self.p.quick);
                self.grip = grip(
                    self,
                    Grip::Corner {
                        at: self.mouse(),
                        width: self.layout.w,
                        rows: v.get(Knob::Rows),
                    },
                )
            }
            Part::Switch(f) => self.restyle(true, |v| v.flip(f)),
            Part::Show => self.restyle(true, View::next_show),
            Part::AutoSize => {
                let h = self.target.map_or(1080, |t| rect(t.window).bottom);
                self.restyle(true, |v| v.auto_size(h))
            }
            Part::AutoPlace => self.reset_position = true,
            Part::Done => self.set_editing(false),
            Part::Tile(_) | Part::Preview | Part::Name(_) | Part::Hint => {}
        }
    }
    fn turn(&mut self, delta: isize) {
        self.shown = None;
        self.change(delta)
    }
    /// Keeps the report label after the game window changes its size and, if allowed, finds
    /// the label without the user. Any doubt leaves everything as it was: no label, no input.
    unsafe fn relocate(&mut self, now: u64) {
        if now < self.seek || self.task.is_some() {
            return;
        }
        self.seek = now + 500;
        let Some(mut t) = self.target.filter(|t| t.active()) else {
            return;
        };
        let r = rect(t.window);
        let resized = (r.right, r.bottom) != (t.w, t.h);
        let center = match (&t.base, resized) {
            (Some(_), true) => label_after_resize(
                &self.p,
                (t.left + W as i32 / 2, t.top + H as i32 / 2),
                (t.w, t.h),
                (r.right, r.bottom),
            ),
            (None, _) => {
                if resized {
                    (t.w, t.h) = (r.right, r.bottom);
                    self.target = Some(t);
                }
                if !self.s.auto_report {
                    return;
                }
                spot(&self.p, "menu_close", r.right, r.bottom).ok()
            }
            _ => return,
        };
        let found = center
            .and_then(|c| t.look(&self.scan, c))
            .and_then(|(img, x, y)| {
                let (dx, dy) = find_patch(&img, t.base.as_ref())?;
                Some((x + dx as i32, y + dy as i32))
            });
        let Some(place) = found else {
            self.seen.1 = 0;
            return;
        };
        // The world behind the interface moves, a button stays where it is.
        if self.seen.0 != place {
            self.seen = (place, 0);
        }
        self.seen.1 += 1;
        if self.seen.1 < if t.base.is_some() { 2 } else { 4 } {
            return;
        }
        self.seen.1 = 0;
        let at = absolute(t.window, place.0, place.1);
        let Some(base) = self.reader.grab(at.x, at.y).filter(valid_patch) else {
            return;
        };
        let new = t.base.replace(base).is_none();
        (t.left, t.top, t.w, t.h) = (place.0, place.1, r.right, r.bottom);
        self.target = Some(t);
        self.log(if new {
            "Метка репорта найдена автоматически"
        } else {
            "Метка репорта найдена после смены размера окна"
        });
    }
    unsafe fn mouse(&self) -> (i32, i32) {
        let p = inside(self.h);
        (
            (p.x as f32 / self.scale).floor() as i32,
            (p.y as f32 / self.scale).floor() as i32,
        )
    }
    fn deck(&self) -> Vec<String> {
        if self.ring {
            return self.p.ring.buttons.iter().take(8).cloned().collect();
        }
        let mut a = match self.tab {
            0 => self.p.help_layout.bar.clone(),
            3 => self.p.layout.bar.clone(),
            6 => self
                .p
                .quick
                .groups
                .get(self.group)
                .map(|g| g.buttons.clone())
                .unwrap_or_default(),
            k => self
                .p
                .buttons
                .iter()
                .filter(|b| match k {
                    1 => b.kind == "reply",
                    2 => matches!(b.kind.as_str(), "click" | "steps"),
                    4 => matches!(b.kind.as_str(), "command" | "chat"),
                    _ => b.kind == "punish",
                })
                .map(|b| b.id.clone())
                .collect(),
        };
        a.retain(|i| self.p.get(i).is_some());
        a
    }
    fn change(&mut self, delta: isize) {
        if self.prev_mode == 3 {
            if let Some(keys) = &mut self.completion {
                keys.model.step(delta);
                self.dirty = true;
            }
            return;
        }
        if let Some(prompt) = &mut self.prompt {
            prompt.select(delta);
            self.dirty = true;
            return;
        }
        // A long text is scrolled to its end first, then the pages are turned.
        let next = (self.scroll + delta as i32 * 20).clamp(0, self.overflow);
        if self.shown.is_some() && next != self.scroll {
            self.scroll = next;
            self.dirty = true;
            return;
        }
        let pages = self.layout.pages.max(1);
        self.page = ((self.page as isize + delta).rem_euclid(pages as isize)) as usize;
        self.dirty = true
    }
    unsafe fn click(&mut self, right: bool) {
        let (x, y) = self.mouse();
        self.dirty = true;
        if self.prev_mode == 0 {
            return;
        }
        if self.prev_mode == 3 {
            if !right {
                self.click_suggestion(x, y);
            }
            return;
        }
        if self.prompt.is_some() {
            if !right {
                self.prompt_click(x, y);
            }
            return;
        }
        if !self.ring {
            match self.layout.at(x, y) {
                Some((_, Part::Tile(_))) | None => {}
                Some((a, part)) => {
                    // Only the header is on screen when the panel is folded.
                    if self.prev_mode == 2 || a.y == 0 {
                        self.press(a, part, right)
                    }
                    return;
                }
            }
            if self.prev_mode == 1 {
                return;
            }
        }
        let id = self
            .tiles
            .iter()
            .find(|(l, t, w, h, _)| x >= *l && y >= *t && x < l + w && y < t + h)
            .map(|v| v.4.clone());
        if self.ring {
            self.close_ring()
        }
        let Some(id) = id else { return };
        if !self.editing {
            self.trigger(&id, right)
        } else if let Some(b) = self.p.get(&id).cloned() {
            self.open_editor(Subject::Button(Box::new(b), self.place()))
        }
    }
    /// Draws the current state into the buffer and returns its size. No window is needed.
    unsafe fn paint(&mut self, mode: u8) -> (i32, i32) {
        let dc = self.board.dc;
        let ac = [0x63dbbf, 0x8bb6ff, 0xf6bb5e, 0xc7a0ff, 0xf994a7, 0xb5e070][self.s.theme % 6];
        self.tiles.clear();
        if let Some(keys) = self.completion.as_ref().filter(|_| mode == 3) {
            fill(dc, 0, 0, PANEL_W, PANEL_H, DARK);
            fill(dc, 0, 0, 4, PANEL_H, ac);
            return (PANEL_W, keys.draw(dc, ac));
        }
        if let Some(prompt) = &self.prompt {
            fill(dc, 0, 0, 4, PANEL_H, ac);
            self.draw_prompt(prompt, ac);
            return (PANEL_W, PANEL_H);
        }
        if self.ring && mode == 2 {
            self.paint_ring(ac);
            return (PANEL_W, PANEL_H);
        }
        let w = self.layout.w;
        let h = if mode == 1 { 40 } else { self.layout.h };
        fill(dc, 0, 0, w, h, DARK);
        fill(dc, 0, 0, 4, h, ac);
        let view = View::of(&self.s, &self.p.quick);
        let size = |n: i32| n * view.look.text / 100;
        let deck = self.deck();
        for (a, part) in self.layout.cells.clone() {
            // The folded panel is just its header.
            if mode == 1 && a.y != 0 {
                continue;
            }
            // Plate: background, caption, colour of the caption.
            let plate = |bg: u32, s: &str, color: u32| {
                fill(dc, a.x, a.y, a.w, a.h, bg);
                label(dc, a.x + 3, a.y, a.w - 6, a.h, s, color, 14, true, MID);
            };
            let bare = |s: &str, color: u32, px: i32, bold: bool, flags: u32| {
                label(dc, a.x, a.y, a.w, a.h, s, color, px, bold, flags)
            };
            match part {
                Part::Drag => {
                    let title = self.caption(&view);
                    label(dc, 14, 0, a.w - 18, a.h, &title, ac, 16, true, LEFT);
                }
                Part::Gear => {
                    let color = if self.editing { ac } else { GRAY };
                    bare("⚙", color, 19, false, MID)
                }
                Part::Menu => bare("Меню", GRAY, 14, true, MID),
                Part::Fold => bare(if mode == 1 { "+" } else { "−" }, WHITE, 22, true, MID),
                Part::Tab(i) => {
                    let on = i == self.tab;
                    fill(dc, a.x, a.y, a.w, a.h, if on { 0x35475e } else { 0x202c40 });
                    bare(TABS[i], if on { ac } else { WHITE }, 13, true, MID);
                }
                Part::Tile(i) => {
                    let Some(b) = deck.get(i).and_then(|k| self.p.get(k)).cloned() else {
                        continue;
                    };
                    self.paint_tile(a, &b, ac, size(15));
                }
                Part::Add => {
                    fill(dc, a.x, a.y, a.w, a.h, 0x1b2434);
                    bare("+ Добавить", GRAY, size(15), false, MID)
                }
                Part::Preview => self.paint_preview(a, ac, &size),
                Part::Prev => plate(0x243044, "‹", ac),
                Part::Next => plate(0x243044, "›", ac),
                Part::Group => {
                    let g = self.p.quick.groups.get(self.group);
                    plate(0x243044, g.map_or("Группы", |g| g.title.as_str()), ac)
                }
                Part::Id if self.id.is_empty() => plate(0x243044, "ID", ac),
                Part::Id => plate(0x243044, &self.id, ac),
                Part::Timer => plate(0x243044, "Таймер", ac),
                Part::Find => plate(0x243044, "Поиск", ac),
                Part::Name(k) => {
                    let name = layout::KNOBS.iter().find(|x| x.0 == k).map_or("", |x| x.1);
                    bare(name, GRAY, 13, false, LEFT)
                }
                Part::Less(_) => plate(0x243044, "−", WHITE),
                Part::More(_) => plate(0x243044, "+", WHITE),
                Part::Bar(k) => {
                    let (lo, hi, _) = k.range();
                    let value = view.get(k);
                    let done = a.w * (value - lo) / (hi - lo);
                    fill(dc, a.x, a.y, a.w, a.h, 0x1b2434);
                    fill(dc, a.x, a.y, done, a.h, 0x35475e);
                    let unit = matches!(k, Knob::Scale | Knob::Text | Knob::Opacity);
                    let text = format!("{value}{}", if unit { " %" } else { "" });
                    bare(&text, WHITE, 13, true, MID)
                }
                Part::Switch(f) => {
                    let on = view.flag(f);
                    let name = layout::FLAGS.iter().find(|x| x.0 == f).map_or("", |x| x.1);
                    let mark = if on { "✓ " } else { "" };
                    let (bg, color) = if on { (0x35475e, ac) } else { (0x1b2434, GRAY) };
                    plate(bg, &format!("{mark}{name}"), color)
                }
                Part::Show => plate(0x243044, &format!("Показ: {}", view.show_name()), WHITE),
                Part::NewGroup => plate(0x243044, "+ Группа", WHITE),
                Part::AutoSize => plate(0x243044, "Авторазмер", WHITE),
                Part::AutoPlace => plate(0x243044, "Автопозиция", WHITE),
                Part::Done => plate(ac, "Готово", DARK),
                Part::Hint => bare(
                    "Нажми на кнопку для правки. ПКМ по группе внизу — имя.",
                    GRAY,
                    13,
                    false,
                    LEFT,
                ),
                Part::Corner => {
                    for i in 0..3 {
                        let d = 4 + i * 4;
                        fill(dc, a.x + a.w - 4, a.y + a.h - d, 2, 2, GRAY);
                        fill(dc, a.x + a.w - d, a.y + a.h - 4, 2, 2, GRAY);
                    }
                }
            }
        }
        (w, h)
    }
    fn caption(&self, view: &View) -> String {
        if self.until > 0 {
            return self.notice.clone();
        }
        if self.editing {
            return match self.target {
                Some(t) => format!("ПРАВКА   /   игра {} × {}", t.w, t.h),
                None => "ПРАВКА".into(),
            };
        }
        if !self.items.is_empty() {
            let state = if self.pause {
                "пауза"
            } else {
                "идёт выдача"
            };
            return format!("Очередь  {}  •  {state}", self.items.len());
        }
        // The way of sending goes first: a narrow header cuts the end of the line.
        let send = if self.s.send {
            "Enter"
        } else {
            "вставка"
        };
        let mut s = format!("NOVA  /  {}  •  {send}", self.report_total);
        if view.look.timer {
            s.push_str(&format!("  •  {}", self.clock))
        }
        s
    }
    unsafe fn paint_tile(&mut self, a: Area, b: &Button, ac: u32, size: i32) {
        let dc = self.board.dc;
        let hot = self.hover == Some(self.tiles.len());
        self.tiles.push((a.x, a.y, a.w, a.h, b.id.clone()));
        let plain = if b.kind == "punish" {
            0x513039
        } else {
            0x253349
        };
        let bg = u32::from_str_radix(b.color.trim_start_matches('#'), 16).unwrap_or(plain);
        fill(dc, a.x, a.y, a.w, a.h, if hot { 0x345562 } else { bg });
        if hot {
            fill(dc, a.x, a.y, 3, a.h, ac)
        }
        let t = if b.hotkey.is_empty() {
            b.title.clone()
        } else {
            format!("{}  ·  {}", b.title, b.hotkey)
        };
        label(dc, a.x + 6, a.y, a.w - 12, a.h, &t, WHITE, size, true, MID);
    }
    unsafe fn paint_ring(&mut self, ac: u32) {
        let dc = self.board.dc;
        fill(dc, 0, 0, PANEL_W, PANEL_H, DARK);
        label(dc, 167, 140, 176, 34, "NOVA", ac, 21, true, MID);
        let hint = "Выбери действие";
        label(dc, 159, 175, 192, 32, hint, WHITE, 15, false, MID);
        for (i, k) in self.deck().iter().enumerate() {
            let Some(b) = self.p.get(k).cloned() else {
                continue;
            };
            let angle = i as f64 * std::f64::consts::TAU / 8.;
            let a = Area {
                x: 182 + (angle.sin() * 178.) as i32,
                y: 151 - (angle.cos() * 140.) as i32,
                w: 146,
                h: 47,
            };
            self.paint_tile(a, &b, ac, 15);
        }
    }
    unsafe fn paint_preview(&mut self, a: Area, ac: u32, size: &dyn Fn(i32) -> i32) {
        let dc = self.board.dc;
        let Some(b) = self.shown.as_ref().and_then(|k| self.p.get(k)) else {
            self.overflow = 0;
            let hint = format!(
                "{} / {}     ЛКМ выполнить     ПКМ проверить     F7 панель",
                self.layout.page + 1,
                self.layout.pages
            );
            label(dc, a.x, a.y, a.w, a.h, &hint, GRAY, size(14), false, LEFT);
            return;
        };
        let (head, body) = describe(b, &self.p, &self.s, &self.id);
        label(dc, a.x, a.y, a.w, 20, &head, ac, 13, true, LEFT);
        let text = Area {
            y: a.y + 20,
            w: a.w - 8,
            h: a.h - 20,
            ..a
        };
        // An empty area only measures: the scroll may be too far after a change of the width.
        let height = paragraph(dc, Area { h: 0, ..text }, &body, size(15), 0);
        self.overflow = (height - text.h).max(0);
        self.scroll = self.scroll.min(self.overflow);
        paragraph(dc, text, &body, size(15), self.scroll);
        if self.overflow > 0 {
            let bar = (text.h * text.h / height).max(8);
            let y = text.y + (text.h - bar) * self.scroll.min(self.overflow) / self.overflow;
            fill(dc, a.x + a.w - 3, text.y, 3, text.h, 0x243044);
            fill(dc, a.x + a.w - 3, y, 3, bar, ac);
        }
    }
    unsafe fn draw(&mut self, mode: u8) {
        let (ww, hh) = self.paint(mode);
        let (w, h) = (
            (ww as f32 * self.scale) as i32,
            (hh as f32 * self.scale) as i32,
        );
        StretchBlt(
            self.screen.dc,
            0,
            0,
            w,
            h,
            self.board.dc,
            0,
            0,
            ww,
            hh,
            SRCCOPY,
        );
        SetLayeredWindowAttributes(
            self.h,
            0,
            (self.p.quick.opacity.clamp(30, 100) * 255 / 100) as u8,
            LWA_ALPHA,
        );
        let order = if self.above_game() { SWP_NOZORDER } else { 0 };
        SetWindowPos(
            self.h,
            HWND_TOPMOST,
            0,
            0,
            w,
            h,
            SWP_NOMOVE | SWP_NOACTIVATE | SWP_SHOWWINDOW | order,
        );
        InvalidateRect(self.h, null(), 0);
        UpdateWindow(self.h);
    }
}
#[link(name = "user32")]
extern "system" {
    #[link_name = "MessageBeep"]
    fn MessageBeepLocal(k: u32) -> i32;
}
pub unsafe fn run(bus: Link, ctx: egui::Context) {
    let init = RoInitialize(1);
    let inst = GetModuleHandleW(null());
    let name = wide("NovaRustOverlay05");
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(proc);
    wc.hInstance = inst;
    wc.lpszClassName = name.as_ptr();
    wc.hCursor = LoadCursorW(null_mut(), IDC_ARROW);
    if RegisterClassW(&wc) == 0 {
        error("Ошибка регистрации игрового окна");
        return;
    }
    let Some(buffers) = Buffers::new() else {
        error("Ошибка буфера");
        return;
    };
    editor::Editor::register();
    let mut dock = {
        let b = bus.lock().unwrap();
        POINT {
            x: b.settings.panel_x,
            y: b.settings.panel_y,
        }
    };
    if MonitorFromPoint(dock, MONITOR_DEFAULTTONULL).is_null() {
        dock = POINT { x: 18, y: 85 }
    }
    let h = CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
        name.as_ptr(),
        wide("Nova Rust HUD").as_ptr(),
        WS_POPUP,
        dock.x,
        dock.y,
        PANEL_W,
        PANEL_H,
        null_mut(),
        null_mut(),
        inst,
        null(),
    );
    if h.is_null() {
        error("Не удалось создать игровое окно");
        return;
    }
    SetWindowLongPtrW(h, GWLP_USERDATA, buffers.screen.dc as _);
    let mut panel = Panel::new(bus, ctx, h, buffers);
    let mut m: MSG = zeroed();
    if SetTimer(h, 1, 25, None) == 0 {
        error("Не удалось запустить таймер");
        return;
    }
    while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
        if panel.editor.as_ref().is_some_and(|e| e.message(&m)) {
            continue;
        }
        match m.message {
            WM_TIMER => {
                if !panel.tick() {
                    break;
                }
            }
            WM_MOUSEWHEEL => panel.change(if ((m.wParam >> 16) as i16) > 0 { -1 } else { 1 }),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => panel.click(m.message == WM_RBUTTONDOWN),
            _ => {
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
    }
    KillTimer(h, 1);
    DestroyWindow(h);
    if init >= 0 {
        RoUninitialize();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_editor_actions_wait_for_initial_focus() {
        unsafe {
            let target = Target {
                window: null_mut(),
                pid: 0,
                left: 0,
                top: 0,
                w: 1920,
                h: 1080,
                base: None,
            };
            let reader = Surface::new(W as _, H as _).unwrap();
            let profile = Profile::default();
            let mut task = Task::new(vec![Op::Wait(10)], "test".into(), false, None, 0);
            assert!(task
                .run(10, &target, &profile, null_mut(), &reader)
                .is_err());
            task.focus_until = Some(3000);
            for now in [350, 1000, 2999] {
                assert_eq!(
                    task.run(now, &target, &profile, null_mut(), &reader),
                    Ok(false)
                );
            }
            assert!(task
                .run(3000, &target, &profile, null_mut(), &reader)
                .is_err());
            assert_eq!(task.ops.len(), 1);
        }
    }

    /// Set NOVA_DUMP to a folder to get the pictures as page_*.ppm.
    unsafe fn dump(panel: &mut Panel, name: &str) -> usize {
        panel.arrange();
        let mode = if name == "folded" { 1 } else { 2 };
        let (w, h) = panel.paint(mode);
        assert!((1..=layout::MAX_W).contains(&w) && (1..=layout::MAX_H).contains(&h));
        GdiFlush();
        let all = (layout::MAX_W * layout::MAX_H) as usize;
        let bits = std::slice::from_raw_parts(panel.board.bits, all);
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        let mut colours = std::collections::HashSet::new();
        for row in bits.chunks_exact(layout::MAX_W as usize).take(h as usize) {
            for c in &row[..w as usize] {
                colours.insert(c & 0xffffff);
                out.extend([(c >> 16) as u8, (c >> 8) as u8, *c as u8]);
            }
        }
        if let Ok(dir) = std::env::var("NOVA_DUMP") {
            let file = std::path::Path::new(&dir).join(format!("panel_{name}.ppm"));
            std::fs::write(file, out).unwrap();
        }
        colours.len()
    }

    #[test]
    fn panel_renders_without_a_window() {
        let bus = Bus::start(&Data::default());
        unsafe {
            let buffers = Buffers::new().unwrap();
            let mut panel = Panel::new(bus, egui::Context::default(), null_mut(), buffers);
            panel.refresh();
            panel.until = 0;
            panel.clock = "Таймер  05:00".into();
            assert!(dump(&mut panel, "folded") > 3);
            panel.tab = 6;
            assert!(dump(&mut panel, "groups") > 10);
            panel.shown = Some("r_taken".into());
            panel.hover = Some(0);
            dump(&mut panel, "preview");
            assert_eq!(panel.overflow, 0);
            panel.editing = true;
            dump(&mut panel, "edit");
            panel.editing = false;

            // A long text can be scrolled to its end, after that the wheel turns pages.
            let p = Arc::make_mut(&mut panel.p);
            p.buttons
                .iter_mut()
                .find(|b| b.id == "r_taken")
                .unwrap()
                .text = "слово ".repeat(120);
            dump(&mut panel, "long");
            assert!(panel.overflow > 0);
            while panel.scroll < panel.overflow {
                panel.change(1);
                assert_eq!(panel.page, 0);
            }
            dump(&mut panel, "scrolled");
            panel.tab = 1;
            panel.arrange();
            panel.change(1);
            assert_eq!(panel.page, 1);

            panel.tab = 6;
            panel.page = 0;
            panel.editing = true;
            dump(&mut panel, "edit_long");
            panel.restyle(true, |v| {
                v.set(Knob::Width, layout::MAX_W);
                v.set(Knob::Columns, 5);
                v.set(Knob::Rows, 2);
                v.flip(layout::Flag::Punish);
            });
            assert_eq!(panel.s.look.width, layout::MAX_W);
            let far = panel.scroll;
            assert!(matches!(
                panel.bus.lock().unwrap().events.last(),
                Some(Event::Look(_))
            ));
            dump(&mut panel, "edit_wide");
            assert!(panel.scroll < far && panel.scroll == panel.overflow);
            panel.restyle(false, |v| {
                v.set(Knob::Width, layout::MIN_W);
                v.set(Knob::Text, 130);
            });
            dump(&mut panel, "edit_narrow");
            panel.editing = false;
            panel.ring = true;
            dump(&mut panel, "ring");
        }
    }

    #[test]
    #[ignore = "set NOVA_TEST_GTA_HWND to the decimal handle of a running GTA V window"]
    fn detect_running_gta() {
        let hwnd = std::env::var("NOVA_TEST_GTA_HWND")
            .unwrap()
            .parse::<usize>()
            .unwrap() as HWND;
        let mut search = GameSearch::default();
        unsafe {
            search.refresh(0);
            assert!(!search.failed);
            assert!(search.candidate(null_mut()).is_none());
            let game = search.candidate(hwnd).expect("GTA window not found");
            assert!(game.alive());
            assert!(game.base.is_none());
            println!("GTA V: {} × {}, active: {}", game.w, game.h, game.active());
        }
    }
}
