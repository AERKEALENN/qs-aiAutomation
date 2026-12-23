use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

#[cfg(windows)]
use windows::core::{BOOL, PCWSTR, PWSTR};
#[cfg(windows)]
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
#[cfg(windows)]
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
#[cfg(windows)]
use windows::Win32::UI::Shell::ShellExecuteW;
#[cfg(windows)]
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    SW_RESTORE, SW_SHOW, SW_SHOWNORMAL,
};

#[cfg(target_os = "linux")]
use crate::x11;

#[cfg(windows)]
use crate::input;
use crate::parse::normalize_name;

pub const APP_WAIT_MAX: f64 = 6.0;
pub const APP_POLL: f64 = 0.4;

static APP_ALIASES: LazyLock<HashMap<&'static str, &'static str>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    #[cfg(windows)]
    {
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
    }
    #[cfg(target_os = "linux")]
    {
        let pairs: &[(&str, &str)] = &[
            // 文件管理器
            ("files", "nautilus"),
            ("file manager", "nautilus"),
            ("文件", "nautilus"),
            ("文件管理器", "nautilus"),
            ("资源管理器", "nautilus"),
            ("nautilus", "nautilus"),
            ("dolphin", "dolphin"),
            ("thunar", "thunar"),
            // 终端
            ("terminal", "gnome-terminal"),
            ("终端", "gnome-terminal"),
            ("命令行", "gnome-terminal"),
            ("命令提示符", "gnome-terminal"),
            ("cmd", "gnome-terminal"),
            ("gnome-terminal", "gnome-terminal"),
            ("konsole", "konsole"),
            ("xterm", "xterm"),
            // 文本编辑器
            ("editor", "gedit"),
            ("text editor", "gedit"),
            ("记事本", "gedit"),
            ("文本编辑器", "gedit"),
            ("编辑器", "gedit"),
            ("gedit", "gedit"),
            ("gnome-text-editor", "gnome-text-editor"),
            ("mousepad", "mousepad"),
            ("pluma", "pluma"),
            ("kate", "kate"),
            ("kwrite", "kwrite"),
            // 浏览器
            ("browser", "firefox"),
            ("浏览器", "firefox"),
            ("firefox", "firefox"),
            ("firefox-esr", "firefox-esr"),
            ("火狐", "firefox"),
            ("火狐浏览器", "firefox"),
            ("chrome", "chromium"),
            ("google chrome", "chromium"),
            ("chromium", "chromium"),
            ("chromium-browser", "chromium"),
            ("谷歌浏览器", "chromium"),
            ("edge", "microsoft-edge"),
            ("microsoft edge", "microsoft-edge"),
            // 开发与办公
            ("vscode", "code"),
            ("vs code", "code"),
            ("code", "code"),
            ("visual studio code", "code"),
            ("libreoffice", "libreoffice"),
            ("word", "libreoffice-writer"),
            ("writer", "libreoffice-writer"),
            ("文档", "libreoffice-writer"),
            ("libreoffice writer", "libreoffice-writer"),
            ("libreoffice-writer", "libreoffice-writer"),
            ("excel", "libreoffice-calc"),
            ("calc", "gnome-calculator"),
            ("表格", "libreoffice-calc"),
            ("libreoffice calc", "libreoffice-calc"),
            ("libreoffice-calc", "libreoffice-calc"),
            ("powerpoint", "libreoffice-impress"),
            ("ppt", "libreoffice-impress"),
            ("演示", "libreoffice-impress"),
            ("libreoffice impress", "libreoffice-impress"),
            ("libreoffice-impress", "libreoffice-impress"),
            ("thunderbird", "thunderbird"),
            ("邮件", "thunderbird"),
            // 系统工具
            ("calculator", "gnome-calculator"),
            ("计算器", "gnome-calculator"),
            ("gnome-calculator", "gnome-calculator"),
            ("settings", "gnome-control-center"),
            ("设置", "gnome-control-center"),
            ("系统设置", "gnome-control-center"),
            ("控制面板", "gnome-control-center"),
            ("image viewer", "eog"),
            ("图片", "eog"),
            ("图片查看器", "eog"),
            ("看图", "eog"),
            ("eog", "eog"),
            ("archive manager", "file-roller"),
            ("压缩包", "file-roller"),
            ("归档管理器", "file-roller"),
            ("system monitor", "gnome-system-monitor"),
            ("系统监视器", "gnome-system-monitor"),
            ("任务管理器", "gnome-system-monitor"),
            ("screenshot", "gnome-screenshot"),
            ("截图", "gnome-screenshot"),
            ("截图工具", "gnome-screenshot"),
            // 常用应用（中文名方便语音/自然语言）
            ("wechat", "wechat"),
            ("微信", "wechat"),
            ("qq", "qq"),
            ("vlc", "vlc"),
            ("播放器", "vlc"),
            ("gimp", "gimp"),
            ("obs", "obs"),
            ("obs studio", "obs"),
            ("steam", "steam"),
            ("discord", "discord"),
            ("telegram", "telegram"),
            ("网易云音乐", "netease-cloud-music"),
            ("netease cloud music", "netease-cloud-music"),
        ];
        for (k, v) in pairs {
            m.insert(*k, *v);
        }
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

// ── Windows：窗口枚举 / 启动 / 激活 ──────────────────────

#[cfg(windows)]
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

#[cfg(windows)]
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
#[cfg(windows)]
pub fn list_windows() -> Vec<WindowInfo> {
    let mut out: Vec<WindowInfo> = Vec::new();
    unsafe {
        let ptr: *mut Vec<WindowInfo> = &mut out;
        let _ = EnumWindows(Some(enum_windows_proc), LPARAM(ptr as isize));
    }
    out
}

/// 把窗口带到前台：最小化则先还原；必要时抖一下 ALT 键解除前台权限限制。
#[cfg(windows)]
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

#[cfg(windows)]
fn find_start_menu_shortcut(name: &str) -> Option<String> {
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

#[cfg(windows)]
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
#[cfg(windows)]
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
#[cfg(windows)]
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

// ── Linux X11：窗口枚举 / 应用启动 / 桌面项查找 ─────────

#[cfg(target_os = "linux")]
fn process_name(pid: u32) -> String {
    // 优先 /proc/<pid>/exe 的真实文件名（comm 会被截断到 15 字符）。
    if let Ok(exe) = fs::read_link(format!("/proc/{}/exe", pid)) {
        if let Some(name) = exe.file_name().and_then(|s| s.to_str()) {
            let base = name.trim().trim_end_matches(" (deleted)").to_lowercase();
            if !base.is_empty() {
                return base;
            }
        }
    }
    fs::read_to_string(format!("/proc/{}/comm", pid))
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default()
}

/// 枚举可见的顶层客户端窗口（按 EWMH 堆叠顺序，最前面的在前）。
#[cfg(target_os = "linux")]
pub fn list_windows() -> Vec<WindowInfo> {
    let me = std::process::id();
    let mut out = Vec::new();
    for xid in x11::client_list_top_first() {
        if !x11::window_visible(xid) {
            continue;
        }
        let pid = x11::window_pid(xid);
        if pid == Some(me) {
            continue;
        }
        let title = x11::window_title(xid);
        let exe = pid.map(process_name).unwrap_or_default();
        out.push(WindowInfo {
            hwnd: xid as isize,
            exe,
            title,
        });
    }
    out
}

#[cfg(target_os = "linux")]
pub fn activate_window(hwnd: isize) -> bool {
    if hwnd <= 0 {
        return false;
    }
    x11::activate_window(hwnd as u32)
}

#[cfg(target_os = "linux")]
fn is_executable_file(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata()
        .map(|m| m.is_file() && (m.permissions().mode() & 0o111) != 0)
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
fn which(cand: &str) -> Option<String> {
    if cand.is_empty() {
        return None;
    }
    let p = Path::new(cand);
    if cand.contains('/') {
        if is_executable_file(p) || p.is_file() {
            return Some(p.display().to_string());
        }
        return None;
    }
    let path_var = env::var_os("PATH")?;
    for dir in env::split_paths(&path_var) {
        let full = dir.join(cand);
        if is_executable_file(&full) {
            return Some(full.display().to_string());
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if !dirs.contains(&p) {
            dirs.push(p);
        }
    };
    let home = env::var_os("HOME").map(PathBuf::from);
    match env::var_os("XDG_DATA_HOME") {
        Some(v) if !v.is_empty() => add(PathBuf::from(v).join("applications")),
        _ => {
            if let Some(h) = &home {
                add(h.join(".local/share/applications"));
            }
        }
    }
    if let Some(h) = &home {
        add(h.join(".local/share/flatpak/exports/share/applications"));
    }
    match env::var_os("XDG_DATA_DIRS") {
        Some(v) if !v.is_empty() => {
            for p in env::split_paths(&v) {
                add(p.join("applications"));
            }
        }
        _ => {
            add(PathBuf::from("/usr/local/share/applications"));
            add(PathBuf::from("/usr/share/applications"));
        }
    }
    add(PathBuf::from("/var/lib/flatpak/exports/share/applications"));
    dirs
}

#[cfg(target_os = "linux")]
struct DesktopEntry {
    names: Vec<String>,
    exec_cmd: String,
    exec_line: String,
    terminal: bool,
}

#[cfg(target_os = "linux")]
fn parse_exec_line(line: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = line.chars().peekable();
    let mut token_started = false;
    while let Some(ch) = chars.next() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else if ch == '\\' && q == '"' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                    }
                } else {
                    cur.push(ch);
                }
            }
            None => {
                if ch == '\'' || ch == '"' {
                    quote = Some(ch);
                    token_started = true;
                } else if ch == '\\' {
                    if let Some(n) = chars.next() {
                        cur.push(n);
                        token_started = true;
                    }
                } else if ch.is_whitespace() {
                    if token_started {
                        out.push(std::mem::take(&mut cur));
                        token_started = false;
                    }
                } else {
                    cur.push(ch);
                    token_started = true;
                }
            }
        }
    }
    if token_started {
        out.push(cur);
    }
    out.into_iter()
        .filter_map(|tok| {
            let t = tok.trim();
            if t.is_empty() {
                return None;
            }
            // 去掉 Desktop Entry 字段码（%f %F %u %U %i %c %k 等）。
            if t.starts_with('%') && t.chars().count() == 2 {
                return None;
            }
            Some(t.replace("%%", "%"))
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn read_desktop_entry(path: &Path) -> Option<DesktopEntry> {
    let text = fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut names: Vec<String> = Vec::new();
    let mut exec_line = String::new();
    let mut no_display = false;
    let mut hidden = false;
    let mut terminal = false;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with('[') && line.ends_with(']') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key == "Name" || key.starts_with("Name[") {
            if !value.is_empty() {
                names.push(value.to_lowercase());
            }
        } else if key == "Exec" && exec_line.is_empty() {
            exec_line = value.to_string();
        } else if key == "NoDisplay" {
            no_display = value.eq_ignore_ascii_case("true");
        } else if key == "Hidden" {
            hidden = value.eq_ignore_ascii_case("true");
        } else if key == "Terminal" {
            terminal = value.eq_ignore_ascii_case("true");
        }
    }
    if no_display || hidden || exec_line.is_empty() {
        return None;
    }
    let exec_parts = parse_exec_line(&exec_line);
    let exec_cmd = exec_parts
        .first()
        .and_then(|p| Path::new(p).file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    Some(DesktopEntry {
        names,
        exec_cmd,
        exec_line,
        terminal,
    })
}

#[cfg(target_os = "linux")]
fn find_desktop_entry(name: &str) -> Option<String> {
    let key = name
        .trim()
        .to_lowercase()
        .trim_end_matches(".desktop")
        .to_string();
    if key.is_empty() || key.contains('/') {
        return None;
    }
    let mut best: Option<(i32, PathBuf)> = None;
    for root in desktop_dirs() {
        if !root.is_dir() {
            continue;
        }
        let mut stack = vec![(root, 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            if depth > 2 {
                continue;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push((path, depth + 1));
                    continue;
                }
                let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
                    continue;
                };
                if !fname.to_lowercase().ends_with(".desktop") {
                    continue;
                }
                let stem = fname
                    .trim_end_matches(".desktop")
                    .trim_end_matches(".Desktop")
                    .to_lowercase();
                let Some(d) = read_desktop_entry(&path) else {
                    continue;
                };
                let score = if stem == key {
                    100
                } else if d.names.iter().any(|n| *n == key) {
                    90
                } else if !d.exec_cmd.is_empty() && d.exec_cmd == key {
                    80
                } else if key.chars().count() >= 3
                    && (stem.contains(key.as_str()) || key.contains(stem.as_str()))
                {
                    50
                } else if key.chars().count() >= 3
                    && d.names
                        .iter()
                        .any(|n| n.contains(key.as_str()) || key.contains(n.as_str()))
                {
                    40
                } else if key.chars().count() >= 3
                    && !d.exec_cmd.is_empty()
                    && (d.exec_cmd.contains(key.as_str()) || key.contains(d.exec_cmd.as_str()))
                {
                    30
                } else {
                    0
                };
                if score > 0 {
                    let replace = match &best {
                        None => true,
                        Some((s, _)) => score > *s,
                    };
                    if replace {
                        best = Some((score, path));
                    }
                }
            }
        }
    }
    best.map(|(_, p)| p.display().to_string())
}

/// 常见通用应用名在 Debian 不同桌面环境下的候选命令回退。
#[cfg(target_os = "linux")]
fn linux_fallbacks(base: &str) -> &'static [&'static str] {
    match base.to_lowercase().as_str() {
        "gnome-terminal" => &["konsole", "xfce4-terminal", "kgx", "xterm"],
        "nautilus" => &["dolphin", "thunar", "pcmanfm"],
        "gedit" | "gnome-text-editor" => &["gnome-text-editor", "mousepad", "pluma", "kate"],
        "firefox" => &[
            "firefox-esr",
            "chromium",
            "chromium-browser",
            "google-chrome",
        ],
        "chromium" => &["chromium-browser", "google-chrome", "microsoft-edge"],
        "gnome-calculator" => &["kcalc", "galculator", "qalculate-gtk", "xcalc"],
        "gnome-control-center" => &["systemsettings", "xfce4-settings-manager"],
        "eog" => &["gwenview", "ristretto", "feh"],
        "gnome-screenshot" => &["spectacle", "xfce4-screenshooter", "scrot"],
        "gnome-system-monitor" => &["ksysguard", "qps"],
        "file-roller" => &["ark", "xarchiver"],
        _ => &[],
    }
}

/// 应用名 → 依次尝试的启动目标（路径 / 别名 / PATH / .desktop / 原名兜底）。
#[cfg(target_os = "linux")]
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
    let mut bases: Vec<String> = Vec::new();
    if let Some(a) = &alias {
        bases.push(a.clone());
    }
    bases.push(raw.clone());
    for base in &bases {
        for cand in
            std::iter::once(base.clone()).chain(linux_fallbacks(base).iter().map(|s| s.to_string()))
        {
            if let Some(p) = which(&cand) {
                add(p);
            }
            if let Some(d) = find_desktop_entry(&cand) {
                add(d);
            }
        }
    }
    add(raw); // 协议 URI / 兜底命令
    targets
}

#[cfg(target_os = "linux")]
fn launch_desktop_file_fallback(path: &Path) -> bool {
    use std::process::{Command, Stdio};
    let Some(d) = read_desktop_entry(path) else {
        return false;
    };
    let mut parts = parse_exec_line(&d.exec_line);
    if parts.is_empty() {
        return false;
    }
    let spawn = |parts: &[String]| -> bool {
        let Some((cmd, args)) = parts.split_first() else {
            return false;
        };
        Command::new(cmd)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    };
    if d.terminal {
        let mut wrapped = vec!["x-terminal-emulator".to_string(), "-e".to_string()];
        wrapped.append(&mut parts);
        if spawn(&wrapped) {
            return true;
        }
    }
    spawn(&parts)
}

/// 启动一个目标（可执行文件 / 桌面项 .desktop / 协议 URI）；成功返回 True。
#[cfg(target_os = "linux")]
pub fn launch_target(target: &str) -> bool {
    use std::process::{Command, Stdio};
    let t = target.trim();
    if t.is_empty() {
        return false;
    }
    if t.ends_with(".desktop") && Path::new(t).is_file() {
        let gio = Command::new("gio")
            .arg("launch")
            .arg(t)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        if gio.is_ok() {
            return true;
        }
        return launch_desktop_file_fallback(Path::new(t));
    }
    if t.contains("://") || t.starts_with("mailto:") {
        return Command::new("xdg-open")
            .arg(t)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok();
    }
    Command::new(t)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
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

async fn sleep_poll(cancel: &CancellationToken) -> bool {
    tokio::select! {
        _ = cancel.cancelled() => false,
        _ = tokio::time::sleep(Duration::from_secs_f64(APP_POLL)) => true,
    }
}

fn app_path_hint() -> &'static str {
    #[cfg(windows)]
    {
        "可以改传完整路径（如 C:/Program Files/.../x.exe），或换一个更常见的名字。"
    }
    #[cfg(target_os = "linux")]
    {
        "可以改传可执行文件完整路径或 .desktop 文件路径（如 /usr/bin/firefox），或换一个更常见的名字。"
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        "可以改传完整路径，或换一个更常见的名字。"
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
            "没能打开「{}」：找不到这个应用（试过：{}）。{}",
            raw,
            tried,
            app_path_hint()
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
        #[cfg(windows)]
        {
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
        #[cfg(target_os = "linux")]
        {
            assert_eq!(lookup_alias("文件管理器"), Some("nautilus"));
            assert_eq!(lookup_alias("终端"), Some("gnome-terminal"));
            let w = WindowInfo {
                hwnd: 1,
                exe: "firefox-esr".into(),
                title: "Mozilla Firefox".into(),
            };
            assert!(window_match(&w, &name_keys("firefox")));
            assert!(window_match(&w, &name_keys("浏览器")));
            assert!(!window_match(&w, &name_keys("calculator")));
        }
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
