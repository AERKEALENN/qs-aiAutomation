use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size, State,
    WebviewWindow,
};

/// 顶栏距屏幕边缘的间距与顶栏高度（逻辑像素，与 ui/style.css 的 --hud-* 变量保持一致）。
const HUD_EDGE: f64 = 8.0;
/// 紧凑顶栏贴近屏幕上沿，避免遮住浏览器标签栏下方的地址栏与网页内容。
const HUD_TOP_EDGE: f64 = 4.0;
const HUD_TOP_HEIGHT: f64 = 36.0;
/// 前端完成首次区域同步前的顶栏近似宽度，避免整段屏幕顶部暂时拦截点击。
const HUD_INITIAL_BAR_WIDTH: f64 = 320.0;
/// 顶栏收起后蓝色细线窗口的尺寸（逻辑像素，与 ui/style.css 的 .hud-top-line 一致）。
const HUD_LINE_W: f64 = 200.0;
const HUD_LINE_H: f64 = 2.0;
/// 语音字幕独立浮层窗口的尺寸与垂直偏移（逻辑像素，与 ui/style.css 的 .voice-panel 对齐）。
const VOICE_OVERLAY_W: f64 = 560.0;
const VOICE_OVERLAY_H: f64 = 300.0;
const VOICE_OVERLAY_TOP: f64 = 132.0;

/// 临时最小化标志：仅当模型动作同时覆盖屏幕左右两侧时短暂置位，
/// 防止“禁止最小化”守护逻辑误恢复窗口。
static TEMP_MINIMIZE: AtomicBool = AtomicBool::new(false);
/// 主窗口 HWND（isize），用于不抢焦点、不被系统最小化，以及本程序截图时临时排除 HUD。
static OUR_HWND: AtomicIsize = AtomicIsize::new(0);
/// 语音字幕浮层 HWND（isize），截图时同样需要临时排除。
static VOICE_HWND: AtomicIsize = AtomicIsize::new(0);
/// 最近一个非本程序的顶层前台窗口（isize），用于把焦点还给被操作的应用。
static LAST_FOREGROUND: AtomicIsize = AtomicIsize::new(0);
/// 鼠标是否靠近屏幕上方中央的顶栏唤出区（用于顶栏自动收起/展开）。
static POINTER_NEAR_TOP: AtomicBool = AtomicBool::new(false);
/// 顶栏唤出区宽度的一半（逻辑像素）：覆盖展开后的全部顶栏按钮并留出少量余量。
const HUD_REVEAL_HALF_W: f64 = 165.0;
/// 顶栏唤出区向下延伸的高度（逻辑像素，自工作区上沿算起）：覆盖整条顶栏（4+36px）。
const HUD_REVEAL_BOTTOM: f64 = 44.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    fn right(&self) -> i32 {
        self.x + self.w
    }

    fn bottom(&self) -> i32 {
        self.y + self.h
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    fn intersect(&self, other: &Rect) -> Option<Rect> {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = self.right().min(other.right());
        let y2 = self.bottom().min(other.bottom());
        if x2 > x1 && y2 > y1 {
            Some(Rect {
                x: x1,
                y: y1,
                w: x2 - x1,
                h: y2 - y1,
            })
        } else {
            None
        }
    }
}

/// 前端同步过来的逻辑像素矩形（视口 CSS 像素，原点为窗口左上角）。
#[derive(Clone, Copy, Debug, Deserialize)]
pub struct HudRectInput {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Default, Clone)]
struct HudLayout {
    /// 可见分区矩形（物理像素，相对窗口左上角），决定窗口的可见与可点击区域；
    /// 分区之外的透明区域不在窗口区域内，鼠标会直接穿透到桌面。
    hit: Vec<Rect>,
    /// 任务执行时的“当前决策”卡片（物理像素，屏幕坐标）。
    panel: Option<Rect>,
    /// 顶栏（物理像素，屏幕坐标）。
    bar: Option<Rect>,
}

struct DockInner {
    /// 当前决策卡片实际贴边位置："right" | "left"
    side: String,
    /// 用户默认贴边位置；任务结束回到这里。
    preferred: String,
    /// 当前 side 是否由模型操作自动切换而来。
    auto_moved: bool,
    /// "dock"（顶栏 + 左右分区）| "rail"（仅顶栏极简模式）
    mode: String,
    layout: HudLayout,
    /// 上一次固定的主屏工作区（物理像素）。
    work: (i32, i32, i32, i32),
    /// 主屏缩放比例（逻辑像素 → 物理像素）。
    scale: f64,
    /// 顶栏收起时主窗口是否已真正缩成屏幕顶端居中的 200×2 蓝色细线小窗。
    compact: bool,
}

impl Default for DockInner {
    fn default() -> Self {
        DockInner {
            side: "right".to_string(),
            preferred: "right".to_string(),
            auto_moved: false,
            mode: "dock".to_string(),
            layout: HudLayout::default(),
            work: (0, 0, 0, 0),
            scale: 1.0,
            compact: false,
        }
    }
}

#[derive(Default)]
pub struct DockState {
    inner: Mutex<DockInner>,
}

impl DockState {
    fn snapshot(&self) -> (String, String, bool, String) {
        let g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        (
            g.side.clone(),
            g.preferred.clone(),
            g.auto_moved,
            g.mode.clone(),
        )
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct DockInfo {
    pub side: String,
    pub mode: String,
    pub pinned: bool,
}

/// 主屏工作区（不含任务栏），物理像素。进程已开启 Per-Monitor DPI 感知。
#[cfg(windows)]
fn work_area() -> (i32, i32, i32, i32) {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut rect as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }
    .is_ok();
    if ok && rect.right > rect.left && rect.bottom > rect.top {
        (rect.left, rect.top, rect.right, rect.bottom)
    } else {
        let (w, h) = crate::screen::screen_size();
        (0, 0, w, h)
    }
}

#[cfg(target_os = "linux")]
fn work_area() -> (i32, i32, i32, i32) {
    crate::x11::work_area()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn work_area() -> (i32, i32, i32, i32) {
    let (w, h) = crate::screen::screen_size();
    (0, 0, w, h)
}

fn monitor_scale(window: &WebviewWindow) -> f64 {
    window
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .or_else(|| window.scale_factor().ok())
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or(1.0)
}

/// 把主窗口固定铺满主屏工作区（窗口本身透明，只有分区可见/可点击）。
fn pin_window(window: &WebviewWindow, work: (i32, i32, i32, i32)) -> Result<(), String> {
    let (left, top, right, bottom) = work;
    let width = (right - left).max(1);
    let height = (bottom - top).max(1);
    #[cfg(target_os = "linux")]
    {
        set_window_bounds(window, left, top, width, height);
        return Ok(());
    }
    #[cfg(not(target_os = "linux"))]
    {
        window
            .set_position(Position::Physical(PhysicalPosition { x: left, y: top }))
            .map_err(|e| format!("调整界面位置失败：{}", e))?;
        window
            .set_size(Size::Physical(PhysicalSize {
                width: width as u32,
                height: height as u32,
            }))
            .map_err(|e| format!("调整界面尺寸失败：{}", e))?;
        Ok(())
    }
}

fn info_of(window: Option<&WebviewWindow>, state: &DockState) -> DockInfo {
    let (side, _preferred, _auto_moved, mode) = state.snapshot();
    DockInfo {
        side,
        mode,
        pinned: window
            .and_then(|w| w.is_always_on_top().ok())
            .unwrap_or(true),
    }
}

// ── 分区窗口区域：只让可见分区接收鼠标，其余区域点击穿透 ──

#[cfg(windows)]
fn apply_region_hwnd(hwnd: windows::Win32::Foundation::HWND, rects: &[Rect]) {
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, HGDIOBJ, HRGN, RGN_OR,
    };
    let mut region: Option<HRGN> = None;
    for r in rects {
        if r.w <= 0 || r.h <= 0 {
            continue;
        }
        let rr = unsafe { CreateRectRgn(r.x, r.y, r.right(), r.bottom()) };
        if rr.0.is_null() {
            continue;
        }
        match region {
            None => region = Some(rr),
            Some(cur) => {
                let _ = unsafe { CombineRgn(Some(cur), Some(cur), Some(rr), RGN_OR) };
                let _ = unsafe { DeleteObject(HGDIOBJ(rr.0)) };
            }
        }
    }
    let region = region.unwrap_or_else(|| unsafe { CreateRectRgn(0, 0, 1, 1) });
    if region.0.is_null() {
        return;
    }
    let ok = unsafe { SetWindowRgn(hwnd, Some(region), true) };
    if ok == 0 {
        let _ = unsafe { DeleteObject(HGDIOBJ(region.0)) };
    }
}

#[cfg(windows)]
fn apply_region_to_window(window: &WebviewWindow, rects: &[Rect]) {
    if let Ok(hwnd) = window.hwnd() {
        apply_region_hwnd(hwnd, rects);
    }
}

#[cfg(target_os = "linux")]
fn current_xid(window: &WebviewWindow) -> Option<u32> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => Some(h.window as u32),
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn apply_region_to_window(window: &WebviewWindow, rects: &[Rect]) {
    let xid = if let Some(xid) = current_xid(window) {
        OUR_HWND.store(xid as isize, Ordering::SeqCst);
        xid
    } else if our_hwnd() > 0 {
        our_hwnd() as u32
    } else {
        return;
    };
    crate::x11::set_window_shape(xid, rects);
}

#[cfg(not(any(windows, target_os = "linux")))]
fn apply_region_to_window(_window: &WebviewWindow, _rects: &[Rect]) {}

/// 收起后的蓝色细线在屏幕上的物理像素矩形（主屏工作区上沿正中）。
fn compact_line_rect(work: (i32, i32, i32, i32), scale: f64) -> Rect {
    let work_w = (work.2 - work.0).max(1);
    let work_h = (work.3 - work.1).max(1);
    let w = ((HUD_LINE_W * scale).round() as i32).clamp(1, work_w);
    let h = ((HUD_LINE_H * scale).round() as i32).clamp(1, work_h);
    Rect {
        x: work.0 + (work_w - w) / 2,
        y: work.1,
        w,
        h,
    }
}

/// 一次性原子地移动并缩放主窗口（不改变 Z 序、不激活窗口）。
#[cfg(windows)]
fn set_window_bounds(window: &WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOZORDER,
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            x,
            y,
            w.max(1),
            h.max(1),
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        );
    }
}

/// Linux X11：通过 Tauri 调整窗口位置与尺寸（tauri.conf 已将最小尺寸放宽到 1×1，
/// 以便收起为 200×2 蓝线小窗）。
#[cfg(target_os = "linux")]
fn set_window_bounds(window: &WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
    // 主窗口配置为 resizable=false（避免用户拖拽边框），但 GTK 对不可缩放窗口的
    // 程序化 resize 可能无效；HUD 需要频繁在整屏与 200×2 细线间切换，所以在 Linux 上
    // 允许程序调整尺寸（无边框，用户没有可拖拽的窗口边缘）。
    let _ = window.set_resizable(true);
    let _ = window.set_size(Size::Physical(PhysicalSize {
        width: w.max(1) as u32,
        height: h.max(1) as u32,
    }));
    let _ = window.set_position(Position::Physical(PhysicalPosition { x, y }));
}

#[cfg(not(any(windows, target_os = "linux")))]
fn set_window_bounds(_window: &WebviewWindow, _x: i32, _y: i32, _w: i32, _h: i32) {}

/// 切换 HUD 窗口形态：
/// - `compact=true`：把主窗口真正缩成屏幕顶端居中的 200×2 蓝色细线小窗，
///   此时屏幕上不再有覆盖整个工作区的置顶透明窗口，浏览器网页不会再被整屏
///   透明窗影响（Chromium 的遮挡判定/输入/滚动等）；
/// - `compact=false`：恢复铺满工作区，窗口区域先清成 1×1 占位，随后由前端
///   `sync_hud_regions` 写入当前可见控件矩形。
fn apply_hud_window_mode(
    window: &WebviewWindow,
    work: (i32, i32, i32, i32),
    scale: f64,
    compact: bool,
) {
    if compact {
        let line = compact_line_rect(work, scale);
        set_window_bounds(window, line.x, line.y, line.w, line.h);
        apply_region_to_window(
            window,
            &[Rect {
                x: 0,
                y: 0,
                w: line.w,
                h: line.h,
            }],
        );
    } else {
        let w = (work.2 - work.0).max(1);
        let h = (work.3 - work.1).max(1);
        set_window_bounds(window, work.0, work.1, w, h);
        // 恢复整屏尺寸后先清成 1×1 占位区域，避免整屏透明窗在区域同步完成前拦截鼠标。
        apply_region_to_window(window, &[]);
    }
}

/// 前端顶栏收起/展开时调用：把主窗口在“200×2 蓝色细线小窗”和“铺满工作区”之间切换。
/// 收起后窗口不再覆盖整个屏幕，彻底避免整屏置顶透明窗影响浏览器网页。
#[tauri::command]
pub async fn set_hud_compact(
    app: AppHandle,
    state: State<'_, DockState>,
    compact: bool,
) -> Result<(), String> {
    let work = work_area();
    let scale = app
        .get_webview_window("main")
        .and_then(|w| w.scale_factor().ok())
        .map(|s| s as f64)
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or_else(|| {
            let g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
            if g.scale > 0.0 {
                g.scale
            } else {
                1.0
            }
        });
    {
        let mut g = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.work = work;
        g.scale = scale;
        g.compact = compact;
        if compact {
            let line = compact_line_rect(work, scale);
            g.layout = HudLayout {
                hit: vec![Rect {
                    x: 0,
                    y: 0,
                    w: line.w,
                    h: line.h,
                }],
                panel: None,
                bar: None,
            };
        }
    }
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let app2 = app.clone();
    app.run_on_main_thread(move || {
        if let Some(w) = app2.get_webview_window("main") {
            apply_hud_window_mode(&w, work, scale, compact);
        }
        let _ = tx.send(());
    })
    .map_err(|e| format!("切换 HUD 窗口形态失败：{}", e))?;
    let _ = rx.await;
    Ok(())
}

/// 在主线程更新窗口区域（SetWindowRgn 必须在窗口所属线程调用）。
/// 窗口本身透明且铺满工作区，只有分区矩形接收鼠标，其余区域原生点击穿透。
/// 始终以矩形并集设置窗口区域（无可见分区时用一个 1x1 占位区域），
/// 不展开整窗，避免透明 WebView 拦截下层应用的点击。
fn queue_region_update(app: &AppHandle, rects: Vec<Rect>) {
    let app2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = app2.get_webview_window("main") {
            apply_region_to_window(&w, &rects);
        }
    });
}

/// 前端在布局变化时调用：同步可见分区（含打开的设置对话框）、当前决策卡片与顶栏的几何。
#[tauri::command]
pub fn sync_hud_regions(
    app: AppHandle,
    state: State<'_, DockState>,
    hit: Vec<HudRectInput>,
    panel: Option<HudRectInput>,
    bar: Option<HudRectInput>,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window("main") else {
        return Ok(());
    };
    let scale = window.scale_factor().map(|s| s as f64).unwrap_or(1.0);
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let work = work_area();
    let work_w = (work.2 - work.0).max(1);
    let work_h = (work.3 - work.1).max(1);
    let bounds = Rect {
        x: 0,
        y: 0,
        w: work_w,
        h: work_h,
    };
    let to_local = |r: &HudRectInput| -> Option<Rect> {
        let x = (r.x * scale).round() as i32;
        let y = (r.y * scale).round() as i32;
        let w = (r.w * scale).round() as i32;
        let h = (r.h * scale).round() as i32;
        if w <= 0 || h <= 0 {
            return None;
        }
        Rect { x, y, w, h }.intersect(&bounds)
    };
    let local_hit: Vec<Rect> = hit.iter().filter_map(to_local).collect();
    let to_screen = |local: Rect| Rect {
        x: work.0 + local.x,
        y: work.1 + local.y,
        w: local.w,
        h: local.h,
    };
    let panel_rect = panel.as_ref().and_then(to_local).map(to_screen);
    let bar_rect = bar.as_ref().and_then(to_local).map(to_screen);
    let (need_pin, compact) = {
        let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let pin = inner.work != work;
        inner.scale = scale;
        inner.layout = HudLayout {
            hit: local_hit.clone(),
            panel: panel_rect,
            bar: bar_rect,
        };
        (pin, inner.compact)
    };
    if need_pin {
        if compact {
            // 收起态下工作区变化：保持 200×2 小窗形态，只把它挪到新工作区顶端正中。
            let app_pin = app.clone();
            let _ = app.run_on_main_thread(move || {
                if let Some(w) = app_pin.get_webview_window("main") {
                    apply_hud_window_mode(&w, work, scale, true);
                }
            });
        } else {
            let _ = pin_window(&window, work);
        }
        let mut inner = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        inner.work = work;
    }
    queue_region_update(&app, local_hit);
    Ok(())
}

// ── 本程序截图时临时隐藏 HUD：使用 DWM 遮盖而非 WDA，避免触发 NVIDIA 录屏保护 ──

/// 本程序自己截图期间的临时保护：Drop 时取消遮盖，窗口恢复显示。
pub struct OwnCaptureGuard {
    #[cfg(windows)]
    cloaked: [isize; 2],
    #[cfg(target_os = "linux")]
    hidden: Vec<u32>,
}

#[cfg(windows)]
fn set_window_cloaked(raw: isize, cloak: bool) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
    if raw == 0 {
        return false;
    }
    let flag: i32 = if cloak { 1 } else { 0 };
    unsafe {
        DwmSetWindowAttribute(
            HWND(raw as *mut core::ffi::c_void),
            DWMWA_CLOAK,
            &flag as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        )
    }
    .is_ok()
}

#[cfg(windows)]
impl Drop for OwnCaptureGuard {
    fn drop(&mut self) {
        for raw in self.cloaked {
            if raw != 0 {
                let _ = set_window_cloaked(raw, false);
            }
        }
    }
}

#[cfg(target_os = "linux")]
impl Drop for OwnCaptureGuard {
    fn drop(&mut self) {
        crate::x11::restore_windows_after_capture(&self.hidden);
    }
}

/// 在 `screen::capture_screen()` 截图前调用：仅在这几毫秒内用 DWM `DWMWA_CLOAK`
/// 遮盖主窗口与语音字幕浮层，使 GDI 屏幕截图不包含 HUD，截图结束后立即取消遮盖。
/// 不使用 `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE/WDA_MONITOR)`：
/// 该标志会被 NVIDIA 录屏识别为受保护内容并中止录制，导致任务运行时无法录屏。
/// DWM 遮盖不改变焦点或窗口状态，也不触发 NVIDIA 的保护检测，显示器上也不会出现闪烁。
pub fn exclude_hud_from_own_capture() -> OwnCaptureGuard {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
        let raws = [our_hwnd(), VOICE_HWND.load(Ordering::SeqCst)];
        let mut cloaked = [0isize; 2];
        for i in 0..raws.len() {
            if raws[i] == 0 {
                continue;
            }
            let hwnd = HWND(raws[i] as *mut core::ffi::c_void);
            if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
                continue;
            }
            if set_window_cloaked(raws[i], true) {
                cloaked[i] = raws[i];
            }
        }
        OwnCaptureGuard { cloaked }
    }
    #[cfg(target_os = "linux")]
    {
        let raws = [our_hwnd(), VOICE_HWND.load(Ordering::SeqCst)];
        let xids: Vec<u32> = raws
            .iter()
            .filter(|&&raw| raw > 0)
            .map(|&raw| raw as u32)
            .collect();
        let hidden = crate::x11::hide_windows_for_capture(&xids);
        // 等合成器把被隐藏的 HUD 区域重绘为下层桌面内容后再截图。
        if !hidden.is_empty() {
            std::thread::sleep(Duration::from_millis(40));
        }
        OwnCaptureGuard { hidden }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        OwnCaptureGuard {}
    }
}

/// 当前 HUD 在屏幕上可见区域的物理像素矩形（主窗口点击分区、收起蓝线、语音字幕浮层）。
/// 供自动稳定等待在保留 HUD 显示的截图中屏蔽 HUD 区域（避免频繁遮盖造成闪烁）。
pub fn hud_screen_rects(app: &AppHandle) -> Vec<Rect> {
    let mut out = Vec::new();
    if let Some(st) = app.try_state::<DockState>() {
        let (compact, hit, work, scale) = {
            let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
            (g.compact, g.layout.hit.clone(), g.work, g.scale)
        };
        if compact {
            if work.2 > work.0 && work.3 > work.1 && scale > 0.0 {
                out.push(compact_line_rect(work, scale));
            }
        } else if work.2 > work.0 && work.3 > work.1 {
            for r in hit {
                if r.w > 0 && r.h > 0 {
                    out.push(Rect {
                        x: work.0 + r.x,
                        y: work.1 + r.y,
                        w: r.w,
                        h: r.h,
                    });
                }
            }
        }
    }
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible};
        let vraw = VOICE_HWND.load(Ordering::SeqCst);
        if vraw != 0 {
            let hwnd = HWND(vraw as *mut core::ffi::c_void);
            if unsafe { IsWindowVisible(hwnd) }.as_bool() {
                let mut rc = RECT::default();
                if unsafe { GetWindowRect(hwnd, &mut rc) }.is_ok() {
                    let w = rc.right - rc.left;
                    let h = rc.bottom - rc.top;
                    if w > 0 && h > 0 {
                        out.push(Rect {
                            x: rc.left,
                            y: rc.top,
                            w,
                            h,
                        });
                    }
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        let vraw = VOICE_HWND.load(Ordering::SeqCst);
        if vraw > 0 {
            if let Some((x, y, w, h)) = crate::x11::visible_window_rect(vraw as u32) {
                if w > 0 && h > 0 {
                    out.push(Rect { x, y, w, h });
                }
            }
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = app;
    }
    out
}

// ── 前台窗口跟踪与焦点让渡 ─────────────────────────────

#[cfg(windows)]
fn foreground_hwnd() -> isize {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    unsafe { GetForegroundWindow().0 as isize }
}

#[cfg(target_os = "linux")]
fn foreground_hwnd() -> isize {
    crate::x11::foreground_window()
        .map(|w| w as isize)
        .unwrap_or(0)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn foreground_hwnd() -> isize {
    0
}

fn our_hwnd() -> isize {
    OUR_HWND.load(Ordering::SeqCst)
}

fn remember_our_hwnd(window: &WebviewWindow) -> isize {
    #[cfg(windows)]
    {
        if let Ok(hwnd) = window.hwnd() {
            let raw = hwnd.0 as isize;
            OUR_HWND.store(raw, Ordering::SeqCst);
            return raw;
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(xid) = current_xid(window) {
            let raw = xid as isize;
            OUR_HWND.store(raw, Ordering::SeqCst);
            return raw;
        }
    }
    let _ = window;
    0
}

#[cfg(windows)]
fn window_pid(hwnd: windows::Win32::Foundation::HWND) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

#[cfg(target_os = "linux")]
fn window_pid(raw: isize) -> u32 {
    if raw <= 0 {
        return 0;
    }
    crate::x11::window_pid(raw as u32).unwrap_or(0)
}

#[cfg(windows)]
fn is_usable_window(raw: isize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindow, IsWindowVisible};
    if raw == 0 {
        return false;
    }
    let hwnd = windows::Win32::Foundation::HWND(raw as *mut core::ffi::c_void);
    unsafe {
        IsWindow(Some(hwnd)).as_bool()
            && IsWindowVisible(hwnd).as_bool()
            && !IsIconic(hwnd).as_bool()
    }
}

#[cfg(target_os = "linux")]
fn is_usable_window(raw: isize) -> bool {
    raw > 0 && crate::x11::window_visible(raw as u32)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn is_usable_window(raw: isize) -> bool {
    raw != 0
}

#[cfg(windows)]
fn focus_hwnd(raw: isize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
    if !is_usable_window(raw) || raw == our_hwnd() {
        return false;
    }
    let hwnd = windows::Win32::Foundation::HWND(raw as *mut core::ffi::c_void);
    unsafe {
        if SetForegroundWindow(hwnd).as_bool() {
            return true;
        }
    }
    crate::input::tap_alt_key();
    unsafe { SetForegroundWindow(hwnd).as_bool() }
}

#[cfg(target_os = "linux")]
fn focus_hwnd(raw: isize) -> bool {
    if !is_usable_window(raw) || raw == our_hwnd() {
        return false;
    }
    crate::x11::activate_window(raw as u32)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn focus_hwnd(_raw: isize) -> bool {
    false
}

/// 当前前台窗口不是本程序时记录它，任务开始或键盘动作前可把焦点还回去。
pub fn track_foreground() {
    let fg = foreground_hwnd();
    if fg == 0 || fg == our_hwnd() || fg == VOICE_HWND.load(Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::GetCurrentProcessId;
        let hwnd = windows::Win32::Foundation::HWND(fg as *mut core::ffi::c_void);
        if window_pid(hwnd) == unsafe { GetCurrentProcessId() } {
            return;
        }
    }
    #[cfg(target_os = "linux")]
    {
        if window_pid(fg) == std::process::id() {
            return;
        }
    }
    LAST_FOREGROUND.store(fg, Ordering::SeqCst);
}

fn focus_last_foreground() -> bool {
    let last = LAST_FOREGROUND.load(Ordering::SeqCst);
    if last != 0 && last != our_hwnd() && is_usable_window(last) {
        return focus_hwnd(last);
    }
    false
}

#[cfg(windows)]
fn next_window_behind(our: isize) -> Option<isize> {
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowTextLengthW, IsIconic, IsWindowVisible, GW_HWNDNEXT,
    };
    if our == 0 {
        return None;
    }
    let me = unsafe { GetCurrentProcessId() };
    let mut cur = unsafe {
        GetWindow(
            windows::Win32::Foundation::HWND(our as *mut core::ffi::c_void),
            GW_HWNDNEXT,
        )
    }
    .ok()?;
    for _ in 0..256 {
        if cur.0.is_null() {
            break;
        }
        let pid = window_pid(cur);
        let usable = unsafe {
            IsWindowVisible(cur).as_bool()
                && !IsIconic(cur).as_bool()
                && GetWindowTextLengthW(cur) > 0
        };
        if pid != 0 && pid != me && usable {
            return Some(cur.0 as isize);
        }
        cur = match unsafe { GetWindow(cur, GW_HWNDNEXT) } {
            Ok(h) => h,
            Err(_) => break,
        };
    }
    None
}

#[cfg(target_os = "linux")]
fn next_window_behind(our: isize) -> Option<isize> {
    if our <= 0 {
        return None;
    }
    let our_xid = our as u32;
    let me = std::process::id();
    let list = crate::x11::client_list_top_first();
    let idx = list.iter().position(|&w| w == our_xid)?;
    for &w in list.iter().skip(idx + 1) {
        if w == VOICE_HWND.load(Ordering::SeqCst) as u32 {
            continue;
        }
        if let Some(pid) = crate::x11::window_pid(w) {
            if pid == me {
                continue;
            }
        }
        if crate::x11::window_visible(w) && !crate::x11::window_title(w).is_empty() {
            return Some(w as isize);
        }
    }
    None
}

#[cfg(not(any(windows, target_os = "linux")))]
fn next_window_behind(_our: isize) -> Option<isize> {
    None
}

/// 任务开始时把前台焦点从本界面让给之前的应用，等价于旧版最小化后的焦点去向。
pub fn yield_focus(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let our = {
        let cached = our_hwnd();
        if cached != 0 {
            cached
        } else {
            // 仅 Windows 允许在任意线程通过 hwnd() 取窗口句柄；Linux 的 XID 已在主线程预先缓存。
            #[cfg(windows)]
            {
                remember_our_hwnd(&window)
            }
            #[cfg(not(windows))]
            {
                let _ = &window;
                0
            }
        }
    };
    if our == 0 || foreground_hwnd() != our {
        return;
    }
    let ok = focus_last_foreground() || next_window_behind(our).map(focus_hwnd).unwrap_or(false);
    if ok {
        std::thread::sleep(Duration::from_millis(35));
    }
}

/// 发送键盘类动作前调用：若焦点在本界面上（例如用户运行中点过顶栏），先还给之前的应用。
pub fn ensure_not_our_foreground(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let our = {
        let cached = our_hwnd();
        if cached != 0 {
            cached
        } else {
            #[cfg(windows)]
            {
                remember_our_hwnd(&window)
            }
            #[cfg(not(windows))]
            {
                let _ = &window;
                0
            }
        }
    };
    if our == 0 || foreground_hwnd() != our {
        return;
    }
    let ok = focus_last_foreground() || next_window_behind(our).map(focus_hwnd).unwrap_or(false);
    if ok {
        std::thread::sleep(Duration::from_millis(40));
    }
}

// ── 模型动作避让：遮住操作点就躲开，左右都碰到才临时最小化 ──

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionPlacement {
    /// 操作点没有被界面分区遮挡。
    Clear,
    /// 只被顶栏遮挡：动作执行期间临时隐藏顶栏。
    HideBar,
    /// 被当前决策卡片遮挡：把卡片移到另一侧（同时可能还要隐藏顶栏）。
    MoveSide { hide_bar: bool },
    /// 换到哪一侧都会遮挡（同时碰到左右两边），需要临时最小化。
    TempMinimize,
}

/// 以工作区中线为轴水平镜像矩形（把右侧面板位置映射到左侧）。
fn mirror_horizontal(rect: Rect, work_left: i32, work_right: i32) -> Rect {
    Rect {
        x: work_left + work_right - rect.right(),
        y: rect.y,
        w: rect.w,
        h: rect.h,
    }
}

fn plan_action(
    points: &[(i32, i32)],
    panel: Option<Rect>,
    bar: Option<Rect>,
    work: (i32, i32, i32, i32),
) -> ActionPlacement {
    if points.is_empty() {
        return ActionPlacement::Clear;
    }
    let hit_panel = panel
        .map(|p| points.iter().any(|&(x, y)| p.contains(x, y)))
        .unwrap_or(false);
    let hit_other = panel
        .map(|p| {
            let other = mirror_horizontal(p, work.0, work.2);
            points.iter().any(|&(x, y)| other.contains(x, y))
        })
        .unwrap_or(false);
    let hit_bar = bar
        .map(|b| points.iter().any(|&(x, y)| b.contains(x, y)))
        .unwrap_or(false);
    if hit_panel && hit_other {
        return ActionPlacement::TempMinimize;
    }
    if hit_panel {
        return ActionPlacement::MoveSide { hide_bar: hit_bar };
    }
    if hit_bar {
        return ActionPlacement::HideBar;
    }
    ActionPlacement::Clear
}

#[derive(Default)]
pub struct ActionGuard {
    temp_minimized: bool,
    bar_tucked: bool,
    prev_foreground: isize,
}

async fn wait_panel_flip(app: &AppHandle, old_panel: Option<Rect>, work: (i32, i32, i32, i32)) {
    let Some(old) = old_panel else {
        tokio::time::sleep(Duration::from_millis(120)).await;
        return;
    };
    let expected = mirror_horizontal(old, work.0, work.2);
    let deadline = Instant::now() + Duration::from_millis(900);
    loop {
        let cur = {
            let st = app.state::<DockState>();
            let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.layout.panel
        };
        if let Some(c) = cur {
            if (c.x - expected.x).abs() <= 3 && (c.w - expected.w).abs() <= 3 {
                break;
            }
        }
        if Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    // 位置同步后稍等一帧，避免点击落在旧位置。
    tokio::time::sleep(Duration::from_millis(70)).await;
}

async fn tuck_bar(app: &AppHandle, guard: &mut ActionGuard) {
    let _ = app.emit("hud-tuck", serde_json::json!({ "bar": true }));
    guard.bar_tucked = true;
    let deadline = Instant::now() + Duration::from_millis(700);
    loop {
        let hidden = {
            let st = app.state::<DockState>();
            let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.layout.bar.is_none()
        };
        if hidden || Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    tokio::time::sleep(Duration::from_millis(60)).await;
}

/// 模型执行带坐标的动作前调用：必要时自动换边、隐藏顶栏或短暂最小化。
pub async fn precede_action(app: &AppHandle, points: &[(i32, i32)]) -> ActionGuard {
    let mut guard = ActionGuard::default();
    if points.is_empty() {
        return guard;
    }
    let Some(window) = app.get_webview_window("main") else {
        return guard;
    };
    let work = work_area();
    let (panel, bar, side) = {
        let st = app.state::<DockState>();
        let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.layout.panel, g.layout.bar, g.side.clone())
    };
    match plan_action(points, panel, bar, work) {
        ActionPlacement::Clear => {}
        ActionPlacement::HideBar => {
            crate::state::emit_log(app, "[界面] 模型操作位置被顶栏遮挡，顶栏临时隐藏让位");
            tuck_bar(app, &mut guard).await;
        }
        ActionPlacement::MoveSide { hide_bar } => {
            let other_side = if side == "left" {
                "right".to_string()
            } else {
                "left".to_string()
            };
            {
                let st = app.state::<DockState>();
                let mut g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
                g.side = other_side.clone();
                g.auto_moved = true;
            }
            let info = {
                let st = app.state::<DockState>();
                info_of(Some(&window), &st)
            };
            let _ = app.emit("dock-info", &info);
            let side_cn = if other_side == "left" {
                "左侧"
            } else {
                "右侧"
            };
            crate::state::emit_log(
                app,
                &format!(
                    "[界面] 模型操作位置被决策卡片遮挡，卡片已自动移至屏幕{}",
                    side_cn
                ),
            );
            wait_panel_flip(app, panel, work).await;
            if hide_bar {
                tuck_bar(app, &mut guard).await;
            }
        }
        ActionPlacement::TempMinimize => {
            guard.prev_foreground = foreground_hwnd();
            TEMP_MINIMIZE.store(true, Ordering::SeqCst);
            match window.minimize() {
                Ok(()) => {
                    guard.temp_minimized = true;
                    // 等最小化动画结束，避免动作落在界面原位置。
                    tokio::time::sleep(Duration::from_millis(380)).await;
                    crate::state::emit_log(
                        app,
                        "[界面] 模型操作同时涉及屏幕左右两侧，临时最小化界面",
                    );
                }
                Err(e) => {
                    TEMP_MINIMIZE.store(false, Ordering::SeqCst);
                    crate::state::emit_log(
                        app,
                        &format!("[警告] 临时最小化界面失败（{}），将继续执行操作", e),
                    );
                }
            }
        }
    }
    guard
}

/// 动作执行完成后调用：恢复顶栏 / 临时最小化的窗口并归还焦点。
pub async fn finish_action(app: &AppHandle, guard: ActionGuard) {
    if guard.temp_minimized {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            reapply(app);
            if guard.prev_foreground != 0 && guard.prev_foreground != our_hwnd() {
                focus_hwnd(guard.prev_foreground);
            }
        }
        tokio::time::sleep(Duration::from_millis(220)).await;
        TEMP_MINIMIZE.store(false, Ordering::SeqCst);
        crate::state::emit_log(app, "[界面] 界面已恢复显示");
    }
    if guard.bar_tucked {
        let _ = app.emit("hud-tuck", serde_json::json!({ "bar": false }));
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
}

/// 任务结束后把自动换边的当前决策卡片移回默认贴边位置，并确保顶栏展开。
pub fn restore_auto_side(app: &AppHandle) {
    let changed = {
        let st = app.state::<DockState>();
        let mut g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.auto_moved {
            g.side = g.preferred.clone();
            g.auto_moved = false;
            true
        } else {
            false
        }
    };
    if changed {
        let window = app.get_webview_window("main");
        let info = {
            let st = app.state::<DockState>();
            info_of(window.as_ref(), &st)
        };
        let _ = app.emit("dock-info", &info);
        crate::state::emit_log(app, "[界面] 任务结束，决策卡片已回到默认贴边位置");
    }
    let _ = app.emit("hud-tuck", serde_json::json!({ "bar": false }));
}

// ── 窗口激活策略：顶栏不抢焦点，二级窗口才激活主窗口 ─────────

/// 给主窗口加上/移除 `WS_EX_NOACTIVATE`：开启后点击顶栏不会激活窗口，
/// 键盘焦点和前台窗口继续留在浏览器等正在操作的应用里。
#[cfg(windows)]
fn set_no_activate(window: &WebviewWindow, no_activate: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_NOACTIVATE,
    };
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let flag = WS_EX_NOACTIVATE.0 as isize;
    let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let next = if no_activate { ex | flag } else { ex & !flag };
    if next != ex {
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        }
    }
}

#[cfg(target_os = "linux")]
fn set_no_activate(window: &WebviewWindow, no_activate: bool) {
    // Linux GTK：不接收键盘焦点，但窗口仍可接收鼠标点击。
    let _ = window.set_focusable(!no_activate);
}

#[cfg(not(any(windows, target_os = "linux")))]
fn set_no_activate(_window: &WebviewWindow, _no_activate: bool) {}

/// 打开二级窗口时激活主窗口，让输入框/快捷键正常工作。
#[cfg(windows)]
fn activate_hud(window: &WebviewWindow) {
    use windows::Win32::UI::WindowsAndMessaging::{SetForegroundWindow, ShowWindow, SW_SHOW};
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    set_no_activate(window, false);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    if !unsafe { SetForegroundWindow(hwnd).as_bool() } {
        crate::input::tap_alt_key();
        let _ = unsafe { SetForegroundWindow(hwnd) };
    }
    let _ = window.set_focus();
}

#[cfg(target_os = "linux")]
fn activate_hud(window: &WebviewWindow) {
    let _ = window.set_focusable(true);
    let _ = window.unminimize();
    let _ = window.set_focus();
}

#[cfg(not(any(windows, target_os = "linux")))]
fn activate_hud(window: &WebviewWindow) {
    let _ = window.set_focus();
}

/// 前端在二级窗口打开/全部关闭时调用：打开时允许激活以支持输入，
/// 关闭后恢复不抢焦点并尽量把前台焦点还给之前的应用。
#[tauri::command]
pub fn set_hud_interactive(app: AppHandle, interactive: bool) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if interactive {
        activate_hud(&window);
    } else {
        set_no_activate(&window, true);
        yield_focus(&app);
    }
}

// ── 窗口启动/守护与命令 ────────────────────────────────

/// 首次区域同步前的居中顶栏矩形（物理像素，相对主窗口左上角）。
fn initial_bar_rect(work_w: i32, work_h: i32, scale: f64) -> Rect {
    let work_w = work_w.max(1);
    let work_h = work_h.max(1);
    let edge = (HUD_EDGE * scale).round() as i32;
    let max_bar_w = (work_w - edge * 2).max(1);
    let bar_w = ((HUD_INITIAL_BAR_WIDTH * scale).round() as i32).clamp(1, max_bar_w);
    Rect {
        x: (work_w - bar_w).max(0) / 2,
        y: (HUD_TOP_EDGE * scale).round() as i32,
        w: bar_w,
        h: ((HUD_TOP_HEIGHT * scale).round() as i32).clamp(1, work_h),
    }
}

/// 启动时铺满主屏工作区并显示主窗口。
/// 初始窗口区域只包含上方居中的顶栏近似矩形，前端完成布局同步后按实际分区更新。
pub fn init_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    remember_our_hwnd(&window);
    // 记录启动前的前台窗口，用户点击“开始执行”或关闭二级窗口后把焦点还给之前的应用。
    let fg = foreground_hwnd();
    if fg != 0 && fg != our_hwnd() {
        LAST_FOREGROUND.store(fg, Ordering::SeqCst);
    }
    // 常态不激活：显示顶栏时不把前台焦点从正在使用的应用抢走。
    set_no_activate(&window, true);
    let work = work_area();
    let _ = pin_window(&window, work);
    let scale = monitor_scale(&window);
    let work_w = (work.2 - work.0).max(1);
    let work_h = (work.3 - work.1).max(1);
    let initial = initial_bar_rect(work_w, work_h, scale);
    {
        let st = app.state::<DockState>();
        let mut g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.work = work;
        g.scale = scale;
        g.compact = false;
        g.layout = HudLayout {
            hit: vec![initial],
            panel: None,
            bar: None,
        };
    }
    apply_region_to_window(&window, &[initial]);
    let _ = window.show();
    #[cfg(target_os = "linux")]
    {
        // 窗口在 show 之后才真正创建 X11 窗口；尽快在主线程上补取 XID 并应用初始点击区域，
        // 避免前端首次 sync 之前整屏透明窗口拦截鼠标。
        let app_sched = app.clone();
        std::thread::spawn(move || {
            for _ in 0..60 {
                std::thread::sleep(Duration::from_millis(12));
                let (tx, rx) = std::sync::mpsc::channel();
                let app_main = app_sched.clone();
                if app_sched
                    .run_on_main_thread(move || {
                        let ok = refresh_main_xid_and_region(&app_main);
                        let _ = tx.send(ok);
                    })
                    .is_err()
                {
                    break;
                }
                if rx.recv_timeout(Duration::from_millis(300)).unwrap_or(false) {
                    break;
                }
            }
        });
    }
    if foreground_hwnd() == our_hwnd() {
        yield_focus(app);
    }
}

#[cfg(target_os = "linux")]
fn refresh_main_xid_and_region(app: &AppHandle) -> bool {
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    let Some(xid) = current_xid(&window) else {
        return false;
    };
    OUR_HWND.store(xid as isize, Ordering::SeqCst);
    set_no_activate(&window, true);
    let snapshot = app.try_state::<DockState>().map(|st| {
        let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.compact, g.layout.hit.clone(), g.work, g.scale)
    });
    let Some((compact, hit, work, scale)) = snapshot else {
        return true;
    };
    if work.2 <= work.0 || work.3 <= work.1 {
        return true;
    }
    if compact {
        apply_hud_window_mode(&window, work, scale, true);
    } else {
        let _ = pin_window(&window, work);
        apply_region_to_window(&window, &hit);
    }
    if foreground_hwnd() == our_hwnd() {
        yield_focus(app);
    }
    true
}

#[cfg(target_os = "linux")]
fn refresh_voice_xid(app: &AppHandle) -> bool {
    let Some(window) = app.get_webview_window("voice") else {
        return false;
    };
    if let Some(xid) = current_xid(&window) {
        VOICE_HWND.store(xid as isize, Ordering::SeqCst);
        set_no_activate(&window, true);
        true
    } else {
        false
    }
}

#[cfg(target_os = "linux")]
fn schedule_voice_xid_refresh(app: &AppHandle) {
    let app_sched = app.clone();
    std::thread::spawn(move || {
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(15));
            let (tx, rx) = std::sync::mpsc::channel();
            let app_main = app_sched.clone();
            if app_sched
                .run_on_main_thread(move || {
                    let ok = refresh_voice_xid(&app_main);
                    let _ = tx.send(ok);
                })
                .is_err()
            {
                break;
            }
            if rx.recv_timeout(Duration::from_millis(300)).unwrap_or(false) {
                break;
            }
        }
    });
}

/// 语音字幕浮层的位置与缩放：位于屏幕上方居中、顶栏下方，宽度 560 逻辑像素。
fn voice_overlay_scale(app: &AppHandle, window: &WebviewWindow) -> f64 {
    if let Some(st) = app.try_state::<DockState>() {
        let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.scale.is_finite() && g.scale > 0.0 {
            return g.scale;
        }
    }
    monitor_scale(window)
}

fn position_voice_overlay(app: &AppHandle, window: &WebviewWindow) {
    let work = work_area();
    let scale = voice_overlay_scale(app, window);
    let w = (VOICE_OVERLAY_W * scale).round().max(1.0) as i32;
    let h = (VOICE_OVERLAY_H * scale).round().max(1.0) as i32;
    let work_w = (work.2 - work.0).max(1);
    let x = work.0 + (work_w - w) / 2;
    let y = work.1 + (VOICE_OVERLAY_TOP * scale).round() as i32;
    set_window_bounds(window, x, y, w, h);
}

/// 初始化语音字幕独立浮层窗口：完全点击穿透、不抢焦点，平时隐藏。
/// 主窗口使用 `SetWindowRgn` 只保留可点击区域，因此非点击的语音字幕不能画在主窗口里。
pub fn init_voice_overlay(app: &AppHandle) {
    let Some(window) = app.get_webview_window("voice") else {
        return;
    };
    #[cfg(windows)]
    if let Ok(hwnd) = window.hwnd() {
        VOICE_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
    }
    #[cfg(target_os = "linux")]
    if let Some(xid) = current_xid(&window) {
        VOICE_HWND.store(xid as isize, Ordering::SeqCst);
    }
    set_no_activate(&window, true);
    let _ = window.set_ignore_cursor_events(true);
    position_voice_overlay(app, &window);
    let _ = window.hide();
}

/// 前端同步语音字幕内容并显示/隐藏字幕浮层窗口（窗口本身始终点击穿透）。
#[tauri::command]
pub fn set_voice_overlay(
    app: AppHandle,
    visible: bool,
    tone: String,
    status: String,
    hint: String,
    text: String,
    detail: String,
) -> Result<(), String> {
    let Some(window) = app.get_webview_window("voice") else {
        return Ok(());
    };
    let payload = serde_json::json!({
        "visible": visible,
        "tone": tone,
        "status": status,
        "hint": hint,
        "text": text,
        "detail": detail,
    });
    let _ = window.emit("voice-overlay", payload);
    if visible {
        position_voice_overlay(&app, &window);
        set_no_activate(&window, true);
        let _ = window.set_ignore_cursor_events(true);
        window
            .show()
            .map_err(|e| format!("显示语音字幕浮层失败：{}", e))?;
        #[cfg(target_os = "linux")]
        {
            // show 之后才创建 X11 窗口；立即取一次 XID，未就绪时后台短轮询补取。
            if !refresh_voice_xid(&app) {
                schedule_voice_xid_refresh(&app);
            }
        }
    } else {
        window
            .hide()
            .map_err(|e| format!("隐藏语音字幕浮层失败：{}", e))?;
    }
    Ok(())
}

/// 强制恢复工作区铺满并应用当前窗口区域（从临时最小化恢复后调用）。
/// 若此时顶栏处于收起态，则保持 200×2 细线小窗，不把整屏透明窗口重新铺开。
pub fn reapply(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let work = work_area();
    let scale = monitor_scale(&window);
    let (compact, hit) = {
        let st = app.state::<DockState>();
        let mut g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.work = work;
        g.scale = scale;
        (g.compact, g.layout.hit.clone())
    };
    if compact {
        let app2 = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(w) = app2.get_webview_window("main") {
                apply_hud_window_mode(&w, work, scale, true);
            }
        });
    } else {
        let _ = pin_window(&window, work);
        queue_region_update(app, hit);
    }
}

/// 全局守护线程调用：主屏分辨率/工作区变化时修正 HUD 窗口。
/// 顶栏收起为 200×2 小窗时前端可能收不到窗口尺寸变化事件，这里主动把细线小窗
/// 重新居中到新工作区；展开状态下重新铺满新工作区并通知前端同步最新点击区域。
pub fn sync_display_work_area(app: &AppHandle) {
    let work = work_area();
    if work.2 <= work.0 || work.3 <= work.1 {
        return;
    }
    let Some(st) = app.try_state::<DockState>() else {
        return;
    };
    let (changed, compact) = {
        let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
        (g.work != work && g.work != (0, 0, 0, 0), g.compact)
    };
    if !changed {
        return;
    }
    if compact {
        {
            let mut g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
            g.work = work;
        }
        let app2 = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(w) = app2.get_webview_window("main") {
                let work = work_area();
                let scale = monitor_scale(&w);
                if let Some(st) = app2.try_state::<DockState>() {
                    let mut g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
                    g.work = work;
                    g.scale = scale;
                }
                apply_hud_window_mode(&w, work, scale, true);
            }
            if let Some(v) = app2.get_webview_window("voice") {
                position_voice_overlay(&app2, &v);
            }
        });
    } else {
        reapply(app);
        if let Some(v) = app.get_webview_window("voice") {
            position_voice_overlay(app, &v);
        }
        let _ = app.emit("hud-layout-refresh", serde_json::json!({}));
    }
}

/// 守护：界面永远不应最小化。若被系统快捷键等最小化，立即恢复。
/// 仅在“模型动作同时覆盖左右两侧”的临时最小化期间跳过。
pub fn guard_not_minimized(app: &AppHandle) {
    if TEMP_MINIMIZE.load(Ordering::SeqCst) {
        return;
    }
    #[cfg(windows)]
    {
        let our = our_hwnd();
        if our == 0 {
            return;
        }
        let hwnd = windows::Win32::Foundation::HWND(our as *mut core::ffi::c_void);
        if !unsafe { windows::Win32::UI::WindowsAndMessaging::IsIconic(hwnd) }.as_bool() {
            return;
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            reapply(app);
            let last = LAST_FOREGROUND.load(Ordering::SeqCst);
            if last != 0 && last != our {
                focus_hwnd(last);
            }
            eprintln!("[警告] 界面被系统最小化，已自动恢复");
        }
    }
    #[cfg(target_os = "linux")]
    {
        let our = our_hwnd();
        if our <= 0 || crate::x11::window_visible(our as u32) {
            return;
        }
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            reapply(app);
            let last = LAST_FOREGROUND.load(Ordering::SeqCst);
            if last != 0 && last != our {
                focus_hwnd(last);
            }
            eprintln!("[警告] 界面被系统最小化，已自动恢复");
        }
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = app;
    }
}

#[tauri::command]
pub fn get_dock_info(app: AppHandle, state: State<'_, DockState>) -> DockInfo {
    let window = app.get_webview_window("main");
    info_of(window.as_ref(), &state)
}

// ── 顶栏自动收起：收起后鼠标只有移到 2px 蓝线本身才展开，离开后收起 ──

/// 判断鼠标是否处于顶栏唤出区：
/// - 收起态（200×2 蓝色细线小窗）：只认细线本身，不再用大范围唤出区；
/// - 展开态：覆盖整条顶栏及少量余量，鼠标在顶栏上时保持展开。
fn in_reveal_zone(work: (i32, i32, i32, i32), scale: f64, compact: bool, x: i32, y: i32) -> bool {
    if compact {
        return compact_line_rect(work, scale).contains(x, y);
    }
    let cx = work.0 as f64 + (work.2 - work.0) as f64 / 2.0;
    let half_w = HUD_REVEAL_HALF_W * scale;
    let top = work.1 as f64 - 2.0 * scale;
    let bottom = work.1 as f64 + HUD_REVEAL_BOTTOM * scale;
    let xf = x as f64;
    let yf = y as f64;
    xf >= cx - half_w && xf <= cx + half_w && yf >= top && yf <= bottom
}

/// 以当前主屏工作区与缩放比例判断鼠标是否处于顶栏唤出区。
pub fn pointer_in_reveal_zone(app: &AppHandle, x: i32, y: i32) -> bool {
    let (work, scale, compact) = match app.try_state::<DockState>() {
        Some(st) => {
            let g = st.inner.lock().unwrap_or_else(|e| e.into_inner());
            (g.work, g.scale, g.compact)
        }
        None => return false,
    };
    let (work, scale) = if work.2 > work.0 && work.3 > work.1 {
        (work, scale)
    } else {
        (work_area(), scale.max(1.0))
    };
    in_reveal_zone(work, scale, compact, x, y)
}

/// 由全局鼠标监听线程调用：靠近状态变化时通知前端展开/自动收起顶栏。
pub fn update_pointer_near_top(app: &AppHandle, near: bool) {
    if POINTER_NEAR_TOP.swap(near, Ordering::SeqCst) == near {
        return;
    }
    let _ = app.emit("hud-bar-proximity", serde_json::json!({ "near": near }));
}

#[tauri::command]
pub fn get_pointer_near_top() -> bool {
    POINTER_NEAR_TOP.load(Ordering::SeqCst)
}

// 窗口始终置顶（由 tauri.conf.json 的 alwaysOnTop 固定），不再提供置顶开关；
// 本程序无任务栏图标，若允许取消置顶，用户可能再也找不到窗口。

#[tauri::command]
pub fn close_app(app: AppHandle) {
    // 运行中关闭窗口前先强制停止，确保释放鼠标按键并取消在途请求；同时关闭语音监听。
    if let Some(vs) = app.try_state::<crate::voice::VoiceState>() {
        crate::voice::stop(&app, &vs);
    }
    if crate::state::is_run_active(&app) {
        crate::state::trigger_stop(&app, "关闭窗口");
    }
    crate::cursor::set_ai_cursor(false);
    // 语音字幕浮层是独立窗口，一并关闭后主窗口关闭才能正常退出进程。
    if let Some(voice) = app.get_webview_window("voice") {
        let _ = voice.close();
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: (i32, i32, i32, i32) = (0, 0, 1920, 1040);

    fn right_panel() -> Rect {
        Rect {
            x: 1520,
            y: 60,
            w: 392,
            h: 972,
        }
    }

    fn top_bar() -> Rect {
        Rect {
            x: 8,
            y: 8,
            w: 1904,
            h: 52,
        }
    }

    #[test]
    fn mirror_horizontal_flips_panel_to_other_side() {
        let right = right_panel();
        let left = mirror_horizontal(right, WORK.0, WORK.2);
        assert_eq!(
            left,
            Rect {
                x: 8,
                y: 60,
                w: 392,
                h: 972
            }
        );
        assert_eq!(mirror_horizontal(left, WORK.0, WORK.2), right);
    }

    #[test]
    fn rect_contains_and_intersect_respect_edges() {
        let r = Rect {
            x: 10,
            y: 20,
            w: 30,
            h: 40,
        };
        assert!(r.contains(10, 20));
        assert!(r.contains(39, 59));
        assert!(!r.contains(40, 59));
        assert!(!r.contains(39, 60));
        let clipped = r.intersect(&Rect {
            x: 0,
            y: 0,
            w: 25,
            h: 100,
        });
        assert_eq!(
            clipped,
            Some(Rect {
                x: 10,
                y: 20,
                w: 15,
                h: 40
            })
        );
        assert_eq!(
            r.intersect(&Rect {
                x: 50,
                y: 20,
                w: 10,
                h: 10
            }),
            None
        );
    }

    #[test]
    fn plan_action_clears_when_nothing_overlaps() {
        assert_eq!(
            plan_action(&[(960, 540)], Some(right_panel()), Some(top_bar()), WORK),
            ActionPlacement::Clear
        );
        // 执行面板在右侧时，左侧空位不算被挡（面板现在不在那里）
        assert_eq!(
            plan_action(&[(100, 500)], Some(right_panel()), Some(top_bar()), WORK),
            ActionPlacement::Clear
        );
        // 没有坐标的动作不触发避让
        assert_eq!(
            plan_action(&[], Some(right_panel()), Some(top_bar()), WORK),
            ActionPlacement::Clear
        );
    }

    #[test]
    fn plan_action_moves_side_when_only_current_panel_is_hit() {
        assert_eq!(
            plan_action(&[(1700, 500)], Some(right_panel()), Some(top_bar()), WORK),
            ActionPlacement::MoveSide { hide_bar: false }
        );
        // 右侧面板内的两个点仍然只需换边
        assert_eq!(
            plan_action(
                &[(1600, 200), (1800, 900)],
                Some(right_panel()),
                Some(top_bar()),
                WORK
            ),
            ActionPlacement::MoveSide { hide_bar: false }
        );
        // 面板左边界的点算遮挡，左边一点不算
        assert_eq!(
            plan_action(&[(1520, 500)], Some(right_panel()), Some(top_bar()), WORK),
            ActionPlacement::MoveSide { hide_bar: false }
        );
        assert_eq!(
            plan_action(&[(1519, 500)], Some(right_panel()), Some(top_bar()), WORK),
            ActionPlacement::Clear
        );
    }

    #[test]
    fn plan_action_hides_bar_when_bar_is_hit() {
        assert_eq!(
            plan_action(&[(500, 30)], Some(right_panel()), Some(top_bar()), WORK),
            ActionPlacement::HideBar
        );
        // 同时碰到卡片与顶栏：移卡片并隐藏顶栏
        assert_eq!(
            plan_action(
                &[(1700, 500), (500, 30)],
                Some(right_panel()),
                Some(top_bar()),
                WORK
            ),
            ActionPlacement::MoveSide { hide_bar: true }
        );
    }

    #[test]
    fn plan_action_temp_minimizes_only_when_both_sides_are_hit() {
        // 拖拽起止分别落在左、右两侧，换哪边都会挡：临时最小化
        assert_eq!(
            plan_action(
                &[(100, 500), (1700, 500)],
                Some(right_panel()),
                Some(top_bar()),
                WORK
            ),
            ActionPlacement::TempMinimize
        );
        // 再叠加顶栏也一样
        assert_eq!(
            plan_action(
                &[(100, 500), (1700, 500), (500, 30)],
                Some(right_panel()),
                Some(top_bar()),
                WORK
            ),
            ActionPlacement::TempMinimize
        );
        // 面板当前在左侧时，右侧点属于“另一侧”
        let left_panel = mirror_horizontal(right_panel(), WORK.0, WORK.2);
        assert_eq!(
            plan_action(
                &[(100, 500), (1700, 500)],
                Some(left_panel),
                Some(top_bar()),
                WORK
            ),
            ActionPlacement::TempMinimize
        );
    }

    #[test]
    fn plan_action_without_bar_still_works() {
        assert_eq!(
            plan_action(&[(500, 30)], Some(right_panel()), None, WORK),
            ActionPlacement::Clear
        );
        assert_eq!(
            plan_action(&[(1700, 500)], Some(right_panel()), None, WORK),
            ActionPlacement::MoveSide { hide_bar: false }
        );
    }

    #[test]
    fn initial_bar_is_narrow_and_horizontally_centered() {
        let bar = initial_bar_rect(1920, 1032, 1.0);
        assert_eq!(
            bar,
            Rect {
                x: 800,
                y: 4,
                w: 320,
                h: 36
            }
        );
        assert_eq!(bar.x * 2 + bar.w, 1920);

        let scaled = initial_bar_rect(1920, 1032, 1.5);
        assert_eq!(
            scaled,
            Rect {
                x: 720,
                y: 6,
                w: 480,
                h: 54
            }
        );
        assert_eq!(scaled.x * 2 + scaled.w, 1920);

        let narrow = initial_bar_rect(240, 400, 1.0);
        assert_eq!(
            narrow,
            Rect {
                x: 8,
                y: 4,
                w: 224,
                h: 36
            }
        );
    }

    #[test]
    fn compact_reveal_zone_only_covers_blue_line() {
        let work = (0, 0, 1920, 1040);
        let line = compact_line_rect(work, 1.0);
        assert_eq!(
            line,
            Rect {
                x: 860,
                y: 0,
                w: 200,
                h: 2
            }
        );
        // 蓝线内触发
        assert!(in_reveal_zone(work, 1.0, true, 860, 0));
        assert!(in_reveal_zone(work, 1.0, true, 1059, 1));
        // 蓝线外即使靠近屏幕上方中央也不触发
        assert!(!in_reveal_zone(work, 1.0, true, 859, 0));
        assert!(!in_reveal_zone(work, 1.0, true, 1060, 0));
        assert!(!in_reveal_zone(work, 1.0, true, 960, 2));
        assert!(!in_reveal_zone(work, 1.0, true, 960, 20));
        assert!(!in_reveal_zone(work, 1.0, true, 700, 0));
        // 展开态仍保留顶栏附近唤出区，便于鼠标停在顶栏上
        assert!(in_reveal_zone(work, 1.0, false, 960, 20));
        assert!(in_reveal_zone(work, 1.0, false, 800, 4));
        assert!(!in_reveal_zone(work, 1.0, false, 960, 60));
    }

    #[test]
    fn compact_reveal_zone_scales_with_dpi() {
        let work = (0, 0, 2880, 1560);
        let line = compact_line_rect(work, 1.5);
        assert!(in_reveal_zone(work, 1.5, true, line.x, line.y));
        assert!(in_reveal_zone(
            work,
            1.5,
            true,
            line.right() - 1,
            line.bottom() - 1
        ));
        assert!(!in_reveal_zone(work, 1.5, true, line.x - 1, line.y));
        assert!(!in_reveal_zone(work, 1.5, true, line.x, line.bottom()));
    }

    #[test]
    fn work_area_is_valid() {
        let (l, t, r, b) = work_area();
        assert!(r > l);
        assert!(b > t);
    }
}
