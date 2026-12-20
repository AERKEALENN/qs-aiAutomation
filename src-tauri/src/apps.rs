use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

use windows::core::{BOOL, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
};

use crate::input;
use crate::parse::normalize_name;

pub const APP_WAIT_MAX: f64 = 6.0;
pub const APP_POLL: f64 = 0.4;

static APP_ALIASES: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    let pairs: &[(&str, &str)] = &[
        // 系统自带
        ("notepad", "notepad"),
        ("记事本", "notepad"),
        ("calc", "calc"),
        ("calculator", "calc"),
        ("计算器", "calc"),
        ("mspaint", "mspaint"),
        ("paint", "mspaint"),
        ("画图", "mspaint"),
        ("explorer", "explorer"),
        ("资源管理器", "explorer"),
        ("文件资源管理器", "explorer"),
        ("cmd", "cmd"),
        ("命令提示符", "cmd"),
        ("命令行", "cmd"),
        ("powershell", "powershell"),
        ("wt", "wt"),
        ("终端", "wt"),
        ("windows terminal", "wt"),
        ("taskmgr", "taskmgr"),
        ("任务管理器", "taskmgr"),
        ("control", "control"),
        ("控制面板", "control"),
        ("regedit", "regedit"),
        ("注册表", "regedit"),
        ("mstsc", "mstsc"),
        ("远程桌面", "mstsc"),
        ("snippingtool", "ms-screenclip:"),
        ("截图", "ms-screenclip:"),
        ("截图工具", "ms-screenclip:"),
        ("settings", "ms-settings:"),
        ("设置", "ms-settings:"),
        ("store", "ms-windows-store:"),
        ("应用商店", "ms-windows-store:"),
        ("微软商店", "ms-windows-store:"),
        ("photos", "ms-photos:"),
        ("照片", "ms-photos:"),
        ("camera", "microsoft.windows.camera:"),
        ("相机", "microsoft.windows.camera:"),
        ("clock", "ms-clock:"),
        ("时钟", "ms-clock:"),
        ("闹钟", "ms-clock:"),
        ("maps", "bingmaps:"),
        ("地图", "bingmaps:"),
        // 常用软件
        ("edge", "msedge"),
        ("microsoft edge", "msedge"),
        ("浏览器", "msedge"),
        ("chrome", "chrome"),
        ("google chrome", "chrome"),
        ("谷歌浏览器", "chrome"),
        ("firefox", "firefox"),
        ("火狐", "firefox"),
        ("wechat", "WeChat"),
        ("微信", "WeChat"),
        ("qq", "QQ"),
        ("tim", "TIM"),
        ("dingtalk", "DingTalk"),
        ("钉钉", "DingTalk"),
        ("feishu", "Feishu"),
        ("lark", "Feishu"),
        ("飞书", "Feishu"),
        ("vscode", "Code"),
        ("vs code", "Code"),
        ("code", "Code"),
        ("word", "winword"),
        ("excel", "excel"),
        ("powerpoint", "powerpnt"),
        ("ppt", "powerpnt"),
        ("wps", "wps"),
        ("网易云音乐", "cloudmusic"),
        ("网易云", "cloudmusic"),
        ("qq音乐", "QQMusic"),
        ("steam", "steam"),
        ("obs", "obs64"),
    ];
    for (k, v) in pairs {
        m.insert(*k, *v);
    }
    m
});

fn lookup_alias(name: &str) -> Option<&'static str> {
    let raw = name.trim().to_lowercase();
    if let Some(v) = APP_ALIASES.get(raw.as_str()) {
        return Some(*v);
    }
    let norm = normalize_name(name);
    APP_ALIASES.get(norm.as_str()).copied()
}

#[derive(Clone, Debug)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub exe: String,
    pub title: String,
}

fn exe_of(pid: u32) -> String {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let mut buf = vec![0u16; 1024];
        let mut size = buf.len() as u32;
        let ok =
            QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size)
                .is_ok();
        let _ = CloseHandle(h);
        if !ok || size == 0 {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buf[..size as usize]);
        let base = path
            .replace('\\', "/")
            .rsplit('/')
            .next()
            .unwrap_or("")
            .to_string();
        base.to_lowercase()
    }
}

unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let out = &mut *(lparam.0 as *mut Vec<WindowInfo>);
    let n = GetWindowTextLengthW(hwnd);
    let mut title = String::new();
    if n > 0 {
        let mut buf = vec![0u16; (n as usize) + 1];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len > 0 {
            let end = buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(len as usize)
                .min(len as usize);
            title = String::from_utf16_lossy(&buf[..end]).trim().to_string();
        }
    }
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    out.push(WindowInfo {
        hwnd: hwnd.0 as isize,
        exe: exe_of(pid),
        title,
    });
    BOOL(1)
}

/// 枚举可见的顶层窗口（按 z 序，最前面的在前）。
pub fn list_windows() -> Vec<WindowInfo> {
    let mut out: Vec<WindowInfo> = Vec::new();
    unsafe {
        let ptr: *mut Vec<WindowInfo> = &mut out;
        let _ = EnumWindows(Some(enum_windows_proc), LPARAM(ptr as isize));
    }
    out
}

/// 把窗口带到前台：最小化则先还原；必要时抖一下 ALT 键解除前台权限限制。
pub fn activate_window(hwnd: isize) -> bool {
    let h = HWND(hwnd as *mut core::ffi::c_void);
    unsafe {
        let cmd = if IsIconic(h).as_bool() {
            SW_RESTORE
        } else {
            SW_SHOW
        };
        let _ = ShowWindow(h, cmd);
        if SetForegroundWindow(h).as_bool() {
            return true;
        }
        input::tap_alt_key();
        if SetForegroundWindow(h).as_bool() {
            return true;
        }
        let _ = BringWindowToTop(h);
        GetForegroundWindow().0 == h.0
    }
}

fn name_keys(name: &str) -> Vec<String> {
    let mut keys: Vec<String> = Vec::new();
    let mut add = |v: &str| {
        let k = normalize_name(v);
        if !k.is_empty() && !keys.contains(&k) {
            keys.push(k);
        }
    };
    add(name);
    if let Some(alias) = lookup_alias(name) {
        add(alias);
    }
    keys
}

fn window_match(w: &WindowInfo, keys: &[String]) -> bool {
    let stem = normalize_name(&w.exe);
    let title = w.title.to_lowercase();
    for k in keys {
        if k.is_empty() || k.ends_with(':') || k.contains("://") {
            continue;
        }
        if !stem.is_empty()
            && (stem == *k
                || (k.chars().count() >= 3 && (k.contains(&stem) || stem.contains(k.as_str()))))
        {
            return true;
        }
        if k.chars().count() >= 2 && title.contains(k.as_str()) {
            return true;
        }
    }
    false
}

fn find_running(name: &str, wins: &[WindowInfo]) -> Option<WindowInfo> {
    let keys = name_keys(name);
    let mut best: Option<WindowInfo> = None;
    for w in wins {
        if !window_match(w, &keys) {
            continue;
        }
        let replace = match &best {
            None => true,
            Some(b) => b.title.is_empty() && !w.title.is_empty(),
        };
        if replace {
            best = Some(w.clone());
        }
    }
    best
}

/// 在开始菜单（用户 + 公共 Programs）里按名字找 .lnk/.url 快捷方式。
pub fn find_start_menu_shortcut(name: &str) -> Option<String> {
    let key = normalize_name(name);
    if key.is_empty() {
        return None;
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    for env_name in ["APPDATA", "ProgramData"] {
        if let Ok(base) = env::var(env_name) {
            if !base.trim().is_empty() {
                roots.push(
                    Path::new(&base)
                        .join("Microsoft")
                        .join("Windows")
                        .join("Start Menu")
                        .join("Programs"),
                );
            }
        }
    }
    let mut partial: Option<String> = None;
    for root in roots {
        if !root.is_dir() {
            continue;
        }
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                let lower = fname.to_lowercase();
                if !(lower.ends_with(".lnk") || lower.ends_with(".url")) {
                    continue;
                }
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(normalize_name)
                    .unwrap_or_default();
                let path_str = path.display().to_string();
                if stem == key {
                    return Some(path_str);
                }
                if partial.is_none()
                    && key.chars().count() >= 2
                    && (stem.contains(key.as_str()) || key.contains(stem.as_str()))
                {
                    partial = Some(path_str);
                }
            }
        }
    }
    partial
}

fn which(cand: &str) -> Option<String> {
    if cand.is_empty() {
        return None;
    }
    let p = Path::new(cand);
    if cand.contains('/') || cand.contains('\\') {
        if p.is_file() {
            return Some(p.display().to_string());
        }
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        for name in [cand.to_string(), format!("{}.exe", cand)] {
            let full = dir.join(&name);
            if full.is_file() {
                return Some(full.display().to_string());
            }
        }
    }
    None
}

/// 应用名 → 依次尝试的启动目标（路径 / 别名 / PATH / 快捷方式 / 原名兜底）。
pub fn resolve_app_targets(name: &str) -> Vec<String> {
    let raw = name
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .to_string();
    if raw.is_empty() {
        return Vec::new();
    }
    let mut targets: Vec<String> = Vec::new();
    let mut add = |t: String| {
        let t = t.trim().to_string();
        if !t.is_empty() && !targets.contains(&t) {
            targets.push(t);
        }
    };
    if Path::new(&raw).exists() {
        add(raw.clone());
    }
    let alias = lookup_alias(&raw).map(|s| s.to_string());
    if let Some(a) = &alias {
        add(a.clone());
    }
    for cand in [raw.clone(), format!("{}.exe", raw)] {
        if let Some(p) = which(&cand) {
            add(p);
        }
    }
    for cand in [Some(raw.clone()), alias.clone()].into_iter().flatten() {
        if let Some(lnk) = find_start_menu_shortcut(&cand) {
            add(lnk);
        }
    }
    add(raw); // ShellExecute 兜底：App Paths / 协议 URI
    targets
}

/// 启动一个目标（exe / 路径 / .lnk / .url / 协议 URI）；成功返回 True。
pub fn launch_target(target: &str) -> bool {
    if target.trim().is_empty() {
        return false;
    }
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let file: Vec<u16> = target.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let r = ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        (r.0 as isize) > 32
    }
}

async fn sleep_poll(cancel: &CancellationToken) -> bool {
    tokio::select! {
        _ = cancel.cancelled() => false,
        _ = tokio::time::sleep(Duration::from_secs_f64(APP_POLL)) => true,
    }
}

/// 打开某个软件；已经在运行就切到它的窗口，不重复开一个。
pub async fn open_app(name: &str, cancel: &CancellationToken) -> Result<String, String> {
    let raw = name.trim().to_string();
    if raw.is_empty() {
        return Err("open_app 缺少应用名（收到空参数）".to_string());
    }
    if cancel.is_cancelled() {
        return Err("操作已取消".to_string());
    }

    if let Some(hit) = find_running(&raw, &list_windows()) {
        if activate_window(hit.hwnd) {
            let label = if !hit.title.is_empty() {
                hit.title.clone()
            } else if !hit.exe.is_empty() {
                hit.exe.clone()
            } else {
                raw.clone()
            };
            let exe_label = if hit.exe.is_empty() {
                "进程未知"
            } else {
                hit.exe.as_str()
            };
            return Ok(format!("已切到运行中的「{}」窗口（{}）", label, exe_label));
        }
        let label = if !hit.title.is_empty() {
            hit.title.clone()
        } else if !hit.exe.is_empty() {
            hit.exe.clone()
        } else {
            raw.clone()
        };
        return Err(format!(
            "「{}」已经在运行，但没能把它切到前台（可以再试一次 open_app，或直接用坐标点任务栏图标）",
            label
        ));
    }

    let targets = resolve_app_targets(&raw);
    let mut launched: Option<String> = None;
    for t in &targets {
        if launch_target(t) {
            launched = Some(t.clone());
            break;
        }
    }
    let Some(launched) = launched else {
        let tried = if targets.is_empty() {
            raw.clone()
        } else {
            targets.join("、")
        };
        return Err(format!(
            "没能打开「{}」：找不到这个应用（试过：{}）。可以改传完整路径（如 C:/Program Files/.../x.exe），或换一个更常见的名字。",
            raw, tried
        ));
    };

    let budget = APP_WAIT_MAX;
    let deadline = Instant::now() + Duration::from_secs_f64(budget);
    loop {
        if let Some(hit) = find_running(&raw, &list_windows()) {
            if activate_window(hit.hwnd) {
                let label = if !hit.title.is_empty() {
                    hit.title
                } else if !hit.exe.is_empty() {
                    hit.exe
                } else {
                    raw.clone()
                };
                return Ok(format!("已启动并切到「{}」", label));
            }
            return Ok(format!(
                "已启动「{}」（窗口已出现，但置前没生效，可以再试一次 open_app）",
                raw
            ));
        }
        if Instant::now() >= deadline {
            break;
        }
        if !sleep_poll(cancel).await {
            return Err("操作已取消".to_string());
        }
    }
    let base = Path::new(&launched)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(&launched);
    let _ = base;
    Ok(format!(
        "已启动「{}」，但 {:.0}s 内没等到窗口出现（界面可能还在加载，可以用 wait() 再等一会儿）",
        raw, budget
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alias_and_match() {
        assert_eq!(lookup_alias("记事本"), Some("notepad"));
        assert_eq!(lookup_alias("WeChat.exe"), Some("WeChat"));
        let w = WindowInfo {
            hwnd: 1,
            exe: "notepad.exe".into(),
            title: "无标题 - 记事本".into(),
        };
        assert!(window_match(&w, &name_keys("记事本")));
        assert!(window_match(&w, &name_keys("notepad")));
        assert!(!window_match(&w, &name_keys("calc")));
    }

    #[test]
    fn resolve_targets_not_empty() {
        let t = resolve_app_targets("notepad");
        assert!(!t.is_empty());
        assert!(t.iter().any(|x| x.to_lowercase().contains("notepad")));
    }

    #[test]
    #[ignore]
    fn list_windows_smoke() {
        let wins = list_windows();
        println!("visible windows: {}", wins.len());
        for w in wins.iter().take(10) {
            println!("  hwnd={} exe={} title={:?}", w.hwnd, w.exe, w.title);
        }
        assert!(!wins.is_empty());
    }
}
