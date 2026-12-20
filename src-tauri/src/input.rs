use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

use windows::Win32::Foundation::{HANDLE, POINT};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, GetAsyncKeyState, SendInput, INPUT, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_WHEEL, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, SetCursorPos};

/// 程序自己注入键盘（如 hotkey ctrl c）期间置位，避免全局 Ctrl+C 监听误判。
pub static INPUT_BUSY: AtomicBool = AtomicBool::new(false);

/// 本程序正在执行鼠标动作（移动/点击/拖拽/滚轮）期间置位，供“用户移动鼠标”检测忽略 AI 自己的光标移动。
static SELF_MOUSE_ACTIVE: AtomicBool = AtomicBool::new(false);

struct MouseBusyGuard;

impl MouseBusyGuard {
    fn new() -> Self {
        SELF_MOUSE_ACTIVE.store(true, Ordering::SeqCst);
        MouseBusyGuard
    }
}

impl Drop for MouseBusyGuard {
    fn drop(&mut self) {
        SELF_MOUSE_ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// 供全局鼠标监听判断当前光标移动是否由 AI 自动化产生。
pub fn mouse_input_busy() -> bool {
    SELF_MOUSE_ACTIVE.load(Ordering::SeqCst)
}

/// 只记录并释放由本程序实际按下的鼠标键；未按下的键绝不发送 UP 事件，
/// 避免强制停止时向系统注入多余的右键抬起（会被部分程序当成右键点击）。
static BUTTON_LOCK: Mutex<()> = Mutex::new(());
static LEFT_DOWN: AtomicBool = AtomicBool::new(false);
static RIGHT_DOWN: AtomicBool = AtomicBool::new(false);
static MIDDLE_DOWN: AtomicBool = AtomicBool::new(false);

struct BusyGuard;

impl BusyGuard {
    fn new() -> Self {
        INPUT_BUSY.store(true, Ordering::SeqCst);
        BusyGuard
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        INPUT_BUSY.store(false, Ordering::SeqCst);
    }
}

// ── 鼠标 ─────────────────────────────────────────────

fn send_mouse(flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS, data: u32) {
    let mut input = INPUT::default();
    input.r#type = INPUT_MOUSE;
    input.Anonymous.mi = MOUSEINPUT {
        dx: 0,
        dy: 0,
        mouseData: data,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: 0,
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

pub fn move_cursor(x: i32, y: i32) {
    unsafe {
        let _ = SetCursorPos(x, y);
    }
}

pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            return Some((pt.x, pt.y));
        }
    }
    None
}

/// pyautogui 风格 FAILSAFE：鼠标在屏幕左上角（0,0 附近）。
pub fn failsafe_hit() -> bool {
    match cursor_pos() {
        Some((x, y)) => x <= 1 && y <= 1,
        None => false,
    }
}

fn button_down(flag: MOUSE_EVENT_FLAGS, state: &AtomicBool) {
    let _guard = BUTTON_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    state.store(true, Ordering::SeqCst);
    send_mouse(flag, 0);
}

fn button_up(flag: MOUSE_EVENT_FLAGS, state: &AtomicBool) {
    let _guard = BUTTON_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if state.swap(false, Ordering::SeqCst) {
        send_mouse(flag, 0);
    }
}

fn release_pressed_with(mut send: impl FnMut(MOUSE_EVENT_FLAGS)) {
    if LEFT_DOWN.swap(false, Ordering::SeqCst) {
        send(MOUSEEVENTF_LEFTUP);
    }
    if RIGHT_DOWN.swap(false, Ordering::SeqCst) {
        send(MOUSEEVENTF_RIGHTUP);
    }
    if MIDDLE_DOWN.swap(false, Ordering::SeqCst) {
        send(MOUSEEVENTF_MIDDLEUP);
    }
}

/// 强制停止前仅抬起本程序实际按下的鼠标键，防止拖拽中途被打断导致按键卡住；
/// 不注入未按下按钮的 UP 事件，避免停止任务时误触发右键菜单。
pub fn release_mouse_buttons() {
    let _guard = BUTTON_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    release_pressed_with(|flag| send_mouse(flag, 0));
}

pub fn click(x: i32, y: i32) {
    let _busy = MouseBusyGuard::new();
    move_cursor(x, y);
    thread::sleep(Duration::from_millis(25));
    button_down(MOUSEEVENTF_LEFTDOWN, &LEFT_DOWN);
    thread::sleep(Duration::from_millis(15));
    button_up(MOUSEEVENTF_LEFTUP, &LEFT_DOWN);
    thread::sleep(Duration::from_millis(25));
}

pub fn double_click(x: i32, y: i32) {
    let _busy = MouseBusyGuard::new();
    move_cursor(x, y);
    thread::sleep(Duration::from_millis(25));
    for i in 0..2 {
        button_down(MOUSEEVENTF_LEFTDOWN, &LEFT_DOWN);
        thread::sleep(Duration::from_millis(15));
        button_up(MOUSEEVENTF_LEFTUP, &LEFT_DOWN);
        if i == 0 {
            thread::sleep(Duration::from_millis(80));
        }
    }
    thread::sleep(Duration::from_millis(25));
}

pub fn right_click(x: i32, y: i32) {
    let _busy = MouseBusyGuard::new();
    move_cursor(x, y);
    thread::sleep(Duration::from_millis(25));
    button_down(MOUSEEVENTF_RIGHTDOWN, &RIGHT_DOWN);
    thread::sleep(Duration::from_millis(15));
    button_up(MOUSEEVENTF_RIGHTUP, &RIGHT_DOWN);
    thread::sleep(Duration::from_millis(25));
}

pub fn drag(x1: i32, y1: i32, x2: i32, y2: i32, cancel: &CancellationToken) {
    let _busy = MouseBusyGuard::new();
    move_cursor(x1, y1);
    thread::sleep(Duration::from_millis(60));
    button_down(MOUSEEVENTF_LEFTDOWN, &LEFT_DOWN);
    thread::sleep(Duration::from_millis(25));
    let steps = 34u32; // ≈0.5s（每步 15ms）
    for i in 1..=steps {
        if cancel.is_cancelled() {
            break;
        }
        let t = i as f64 / steps as f64;
        let x = (x1 as f64 + (x2 - x1) as f64 * t).round() as i32;
        let y = (y1 as f64 + (y2 - y1) as f64 * t).round() as i32;
        move_cursor(x, y);
        thread::sleep(Duration::from_millis(15));
    }
    thread::sleep(Duration::from_millis(25));
    button_up(MOUSEEVENTF_LEFTUP, &LEFT_DOWN);
    thread::sleep(Duration::from_millis(25));
}

/// 滚轮：magnitude 为格数（1 格 = 120 WHEEL_DELTA）。
pub fn scroll(pt: Option<(i32, i32)>, direction: &str, magnitude: i32) {
    let _busy = MouseBusyGuard::new();
    if let Some((x, y)) = pt {
        move_cursor(x, y);
        thread::sleep(Duration::from_millis(25));
    }
    let mag = magnitude.clamp(1, 20);
    let notches = mag * 120;
    let data = if direction.starts_with("up") {
        notches as u32
    } else {
        (-notches) as u32
    };
    send_mouse(MOUSEEVENTF_WHEEL, data);
    thread::sleep(Duration::from_millis(20));
}

// ── 键盘 ─────────────────────────────────────────────

fn vk_for_key(key: &str) -> Option<(u16, bool)> {
    let k = key.trim().to_lowercase();
    if k.is_empty() {
        return None;
    }
    let basic: Option<(u16, bool)> = match k.as_str() {
        "ctrl" | "control" | "leftcontrol" | "lctrl" => Some((0x11, false)),
        "rctrl" | "rightcontrol" => Some((0xA3, false)),
        "alt" | "option" | "menu" | "lalt" => Some((0x12, false)),
        "ralt" | "rightalt" => Some((0xA5, false)),
        "shift" | "lshift" => Some((0x10, false)),
        "rshift" => Some((0xA1, false)),
        "win" | "winleft" | "cmd" | "command" | "super" | "meta" | "windows" => Some((0x5B, true)),
        "winright" | "rwin" => Some((0x5C, true)),
        "enter" | "return" => Some((0x0D, false)),
        "esc" | "escape" => Some((0x1B, false)),
        "tab" => Some((0x09, false)),
        "space" | "spacebar" => Some((0x20, false)),
        "backspace" | "back" => Some((0x08, false)),
        "delete" | "del" => Some((0x2E, true)),
        "insert" | "ins" => Some((0x2D, true)),
        "home" => Some((0x24, true)),
        "end" => Some((0x23, true)),
        "pageup" | "pgup" | "page_up" => Some((0x21, true)),
        "pagedown" | "pgdn" | "page_down" => Some((0x22, true)),
        "up" | "arrowup" | "up_arrow" => Some((0x26, true)),
        "down" | "arrowdown" | "down_arrow" => Some((0x28, true)),
        "left" | "arrowleft" | "left_arrow" => Some((0x25, true)),
        "right" | "arrowright" | "right_arrow" => Some((0x27, true)),
        "capslock" | "caps_lock" => Some((0x14, false)),
        "numlock" | "num_lock" => Some((0x90, true)),
        "scrolllock" | "scroll_lock" => Some((0x91, false)),
        "printscreen" | "prtsc" | "print_screen" => Some((0x2C, true)),
        "pause" => Some((0x13, false)),
        "apps" | "contextmenu" => Some((0x5D, true)),
        "minus" | "-" => Some((0xBD, false)),
        "equal" | "=" | "equals" => Some((0xBB, false)),
        "comma" | "," => Some((0xBC, false)),
        "period" | "." | "dot" => Some((0xBE, false)),
        "slash" | "/" => Some((0xBF, false)),
        "backtick" | "`" | "grave" => Some((0xC0, false)),
        "leftbracket" | "[" => Some((0xDB, false)),
        "backslash" | "\\" => Some((0xDC, false)),
        "rightbracket" | "]" => Some((0xDD, false)),
        "semicolon" | ";" => Some((0xBA, false)),
        "quote" | "'" => Some((0xDE, false)),
        _ => None,
    };
    if basic.is_some() {
        return basic;
    }
    if let Some(rest) = k.strip_prefix('f') {
        if let Ok(n) = rest.parse::<u16>() {
            if (1..=24).contains(&n) {
                return Some((0x70 + n - 1, false));
            }
        }
    }
    let chars: Vec<char> = k.chars().collect();
    if chars.len() == 1 {
        let c = chars[0];
        if c.is_ascii_alphabetic() {
            return Some((c.to_ascii_uppercase() as u16, false));
        }
        if c.is_ascii_digit() {
            return Some((c as u16, false));
        }
    }
    None
}

fn send_key(vk: u16, extended: bool, up: bool) {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let mut input = INPUT::default();
    input.r#type = INPUT_KEYBOARD;
    input.Anonymous.ki = KEYBDINPUT {
        wVk: VIRTUAL_KEY(vk),
        wScan: 0,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: 0,
    };
    unsafe {
        SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
    }
}

/// 按下并释放一组组合键（按住顺序按下，反序释放）。
pub fn press_hotkey(keys: &[String]) -> Result<(), String> {
    let mut mapped: Vec<(u16, bool)> = Vec::new();
    for k in keys {
        let Some(v) = vk_for_key(k) else {
            return Err(format!("不支持的按键：{}", k));
        };
        mapped.push(v);
    }
    if mapped.is_empty() {
        return Err("hotkey 缺少按键参数".to_string());
    }
    let _busy = BusyGuard::new();
    for (vk, ext) in &mapped {
        send_key(*vk, *ext, false);
        thread::sleep(Duration::from_millis(12));
    }
    thread::sleep(Duration::from_millis(30));
    for (vk, ext) in mapped.iter().rev() {
        send_key(*vk, *ext, true);
        thread::sleep(Duration::from_millis(8));
    }
    thread::sleep(Duration::from_millis(20));
    Ok(())
}

// ── 剪贴板粘贴 ───────────────────────────────────────

/// Windows 剪贴板按 CF_UNICODETEXT 约定用 CRLF，避免多行文本粘成一行。
pub fn clipboard_text(content: &str) -> String {
    content
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n")
}

fn set_clipboard_text(text: &str) -> Result<(), String> {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = wide.len() * 2;
    unsafe {
        let h =
            GlobalAlloc(GMEM_MOVEABLE, bytes).map_err(|e| format!("分配剪贴板内存失败：{}", e))?;
        let ptr = GlobalLock(h);
        if ptr.is_null() {
            return Err("锁定剪贴板内存失败".to_string());
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr as *mut u8, bytes);
        let _ = GlobalUnlock(h);

        let mut opened = false;
        for _ in 0..10 {
            if OpenClipboard(None).is_ok() {
                opened = true;
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        if !opened {
            return Err("无法打开剪贴板（可能被其他程序占用）".to_string());
        }
        let res = (|| -> Result<(), String> {
            EmptyClipboard().map_err(|e| format!("清空剪贴板失败：{}", e))?;
            // CF_UNICODETEXT = 13
            SetClipboardData(13, Some(HANDLE(h.0)))
                .map_err(|e| format!("写入剪贴板失败：{}", e))?;
            Ok(())
        })();
        let _ = CloseClipboard();
        res
    }
}

pub fn paste_text(content: &str) -> Result<(), String> {
    thread::sleep(Duration::from_millis(100));
    set_clipboard_text(&clipboard_text(content))?;
    thread::sleep(Duration::from_millis(100));
    press_hotkey(&["ctrl".to_string(), "v".to_string()])
}

// ── 全局 Ctrl+C 监听辅助 ─────────────────────────────

pub fn ctrl_c_down() -> bool {
    unsafe {
        let c = (GetAsyncKeyState(0x43) as u16 & 0x8000) != 0; // VK_C
        let ctrl = ((GetAsyncKeyState(0x11) as u16 & 0x8000) != 0) // VK_CONTROL
            || ((GetAsyncKeyState(0xA3) as u16 & 0x8000) != 0); // VK_RCONTROL
        c && ctrl
    }
}

/// 系统级 keybd_event 抖 ALT 键（用于绕过 SetForegroundWindow 前台权限限制）。
pub fn tap_alt_key() {
    unsafe {
        keybd_event(0x12, 0, KEYBD_EVENT_FLAGS(0), 0);
        keybd_event(0x12, 0, KEYEVENTF_KEYUP, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_crlf_normalization() {
        assert_eq!(clipboard_text("a\nb\r\nc"), "a\r\nb\r\nc");
        assert_eq!(clipboard_text("单行"), "单行");
    }

    #[test]
    fn key_mapping() {
        assert_eq!(vk_for_key("ctrl"), Some((0x11, false)));
        assert_eq!(vk_for_key("C"), Some((0x43, false)));
        assert_eq!(vk_for_key("enter"), Some((0x0D, false)));
        assert_eq!(vk_for_key("f12"), Some((0x7B, false)));
        assert_eq!(vk_for_key("left"), Some((0x25, true)));
        assert!(vk_for_key("unknown_key").is_none());
    }

    #[test]
    fn release_pressed_only_emits_events_for_buttons_held_by_automation() {
        let _guard = BUTTON_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        LEFT_DOWN.store(false, Ordering::SeqCst);
        RIGHT_DOWN.store(false, Ordering::SeqCst);
        MIDDLE_DOWN.store(false, Ordering::SeqCst);

        let mut sent = Vec::new();
        release_pressed_with(|flag| sent.push(flag));
        assert!(
            sent.is_empty(),
            "no button held => stop must not inject right click"
        );

        RIGHT_DOWN.store(true, Ordering::SeqCst);
        release_pressed_with(|flag| sent.push(flag));
        assert_eq!(sent, vec![MOUSEEVENTF_RIGHTUP]);
        assert!(!RIGHT_DOWN.load(Ordering::SeqCst));

        sent.clear();
        release_pressed_with(|flag| sent.push(flag));
        assert!(sent.is_empty());
    }

    #[test]
    #[ignore]
    fn clipboard_set_smoke() {
        set_clipboard_text("QSai剪贴板测试\r\n第二行").unwrap();
    }

    #[test]
    #[ignore]
    fn click_and_paste_smoke() {
        // 配合外部置顶窗口（坐标由环境变量 QSAI_TEST_COORDS 指向的 "x,y" 文件给出）
        let path = std::env::var("QSAI_TEST_COORDS").expect("missing QSAI_TEST_COORDS");
        let text = std::fs::read_to_string(path).unwrap();
        let mut parts = text.trim().split(',');
        let x: i32 = parts.next().unwrap().parse().unwrap();
        let y: i32 = parts.next().unwrap().parse().unwrap();
        click(x, y);
        thread::sleep(Duration::from_millis(300));
        paste_text("Hello 世界").unwrap();
        thread::sleep(Duration::from_millis(400));
    }
}
