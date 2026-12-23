//! Linux X11 后端（Xorg / XWayland 的 X11 会话）。
//!
//! 使用纯 Rust 的 x11rb 连接主屏根窗口，提供窗口几何/工作区、XShape 点击穿透区域、
//! XTest 键鼠注入所需的底层请求，以及根窗口截图。

use std::sync::Mutex;

use image::RgbImage;
use x11rb::connection::Connection;
use x11rb::image::{BitsPerPixel, Image, ImageOrder, PixelLayout, ScanlinePad};
use x11rb::protocol::shape::{self, ConnectionExt as ShapeExt};
use x11rb::protocol::xproto::{self, AtomEnum, ConnectionExt as XprotoExt, EventMask, Window};
use x11rb::protocol::xtest::ConnectionExt as XtestExt;
use x11rb::rust_connection::RustConnection;

use crate::dock::Rect;

struct Atoms {
    net_workarea: u32,
    net_current_desktop: u32,
    net_active_window: u32,
    net_wm_pid: u32,
    net_client_list: u32,
    net_client_list_stacking: u32,
    net_wm_name: u32,
    utf8_string: u32,
}

struct XConn {
    conn: RustConnection,
    screen: usize,
    root: Window,
    atoms: Atoms,
}

static X11: Mutex<Option<XConn>> = Mutex::new(None);
static SHAPES: Mutex<Vec<(u32, Vec<xproto::Rectangle>)>> = Mutex::new(Vec::new());

fn xe(e: impl std::fmt::Display) -> String {
    format!("X11 请求失败：{}", e)
}

fn intern(conn: &RustConnection, name: &str) -> Result<u32, String> {
    Ok(conn
        .intern_atom(false, name.as_bytes())
        .map_err(xe)?
        .reply()
        .map_err(xe)?
        .atom)
}

fn open_conn() -> Result<XConn, String> {
    let (conn, screen) = x11rb::connect(None).map_err(|e| format!("连接 X11 失败：{}", e))?;
    let root = conn.setup().roots[screen].root;
    let atoms = Atoms {
        net_workarea: intern(&conn, "_NET_WORKAREA")?,
        net_current_desktop: intern(&conn, "_NET_CURRENT_DESKTOP")?,
        net_active_window: intern(&conn, "_NET_ACTIVE_WINDOW")?,
        net_wm_pid: intern(&conn, "_NET_WM_PID")?,
        net_client_list: intern(&conn, "_NET_CLIENT_LIST")?,
        net_client_list_stacking: intern(&conn, "_NET_CLIENT_LIST_STACKING")?,
        net_wm_name: intern(&conn, "_NET_WM_NAME")?,
        utf8_string: intern(&conn, "UTF8_STRING")?,
    };
    Ok(XConn {
        conn,
        screen,
        root,
        atoms,
    })
}

fn with_conn<T>(f: impl FnOnce(&XConn) -> Result<T, String>) -> Result<T, String> {
    let mut guard = X11.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(open_conn()?);
    }
    let guard_conn = guard.as_ref().unwrap();
    let res = f(guard_conn);
    if res.is_err() {
        // 连接断开或窗口已销毁导致请求失败时丢弃缓存连接，下次调用自动重连。
        *guard = None;
    }
    res
}

pub fn screen_size() -> (i32, i32) {
    with_conn(|c| {
        let g = c
            .conn
            .get_geometry(c.root)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        Ok((g.width as i32, g.height as i32))
    })
    .unwrap_or((0, 0))
}

/// 主屏工作区（EWMH `_NET_WORKAREA`，不含任务栏/面板），失败时退回整个根窗口。
pub fn work_area() -> (i32, i32, i32, i32) {
    with_conn(|c| {
        let geom = c
            .conn
            .get_geometry(c.root)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        let (sw, sh) = (geom.width as i32, geom.height as i32);
        let reply = c
            .conn
            .get_property(
                false,
                c.root,
                c.atoms.net_workarea,
                AtomEnum::CARDINAL,
                0,
                64,
            )
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        let values: Vec<u32> = reply.value32().map(|it| it.collect()).unwrap_or_default();
        if values.len() >= 4 {
            let desktop = c
                .conn
                .get_property(
                    false,
                    c.root,
                    c.atoms.net_current_desktop,
                    AtomEnum::CARDINAL,
                    0,
                    1,
                )
                .map_err(xe)?
                .reply()
                .map_err(xe)
                .ok()
                .and_then(|r| r.value32().and_then(|mut it| it.next()))
                .unwrap_or(0) as usize;
            let base = if (desktop + 1) * 4 <= values.len() {
                desktop * 4
            } else {
                0
            };
            let (x, y, w, h) = (
                values[base] as i32,
                values[base + 1] as i32,
                values[base + 2] as i32,
                values[base + 3] as i32,
            );
            if w > 0 && h > 0 {
                return Ok((x, y, x + w, y + h));
            }
        }
        Ok((0, 0, sw, sh))
    })
    .unwrap_or((0, 0, 0, 0))
}

// ── 窗口查询 ─────────────────────────────────────────────

fn property_u32s(c: &XConn, win: Window, prop: u32, type_: AtomEnum) -> Vec<u32> {
    c.conn
        .get_property(false, win, prop, type_, 0, 256)
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .and_then(|reply| reply.value32().map(|it| it.collect()))
        .unwrap_or_default()
}

pub fn window_visible(xid: u32) -> bool {
    with_conn(|c| {
        let attr = c
            .conn
            .get_window_attributes(xid)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        Ok(attr.map_state == xproto::MapState::VIEWABLE)
    })
    .unwrap_or(false)
}

pub fn window_pid(xid: u32) -> Option<u32> {
    with_conn(|c| {
        let list = property_u32s(c, xid, c.atoms.net_wm_pid, AtomEnum::CARDINAL);
        Ok(list.first().copied().filter(|p| *p != 0))
    })
    .ok()
    .flatten()
}

pub fn window_title(xid: u32) -> String {
    with_conn(|c| {
        let reply = c
            .conn
            .get_property(false, xid, c.atoms.net_wm_name, c.atoms.utf8_string, 0, 256)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        let mut title = String::from_utf8_lossy(&reply.value).trim().to_string();
        if title.is_empty() {
            let reply = c
                .conn
                .get_property(false, xid, AtomEnum::WM_NAME, AtomEnum::ANY, 0, 256)
                .map_err(xe)?
                .reply()
                .map_err(xe)?;
            title = String::from_utf8_lossy(&reply.value).trim().to_string();
        }
        Ok(title)
    })
    .unwrap_or_default()
}

/// 窗口在根窗口坐标系中的矩形 (x, y, w, h)；隐藏（未映射）窗口返回 None。
pub fn visible_window_rect(xid: u32) -> Option<(i32, i32, i32, i32)> {
    with_conn(|c| {
        let attr = c
            .conn
            .get_window_attributes(xid)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        if attr.map_state != xproto::MapState::VIEWABLE {
            return Ok(None);
        }
        let geom = c.conn.get_geometry(xid).map_err(xe)?.reply().map_err(xe)?;
        let tr = c
            .conn
            .translate_coordinates(xid, c.root, 0, 0)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        Ok(Some((
            tr.dst_x as i32,
            tr.dst_y as i32,
            geom.width as i32,
            geom.height as i32,
        )))
    })
    .ok()
    .flatten()
}

pub fn foreground_window() -> Option<u32> {
    with_conn(|c| {
        if let Some(win) = property_u32s(c, c.root, c.atoms.net_active_window, AtomEnum::WINDOW)
            .into_iter()
            .find(|w| *w != 0)
        {
            return Ok(Some(win));
        }
        // 无 EWMH 时退回输入焦点窗口，并向上找到根窗口的直接子窗口。
        let focus = c
            .conn
            .get_input_focus()
            .map_err(xe)?
            .reply()
            .map_err(xe)?
            .focus;
        let mut cur = focus;
        for _ in 0..32 {
            if cur == 0 || cur == c.root || cur == x11rb::NONE {
                return Ok(None);
            }
            let tree = c.conn.query_tree(cur).map_err(xe)?.reply().map_err(xe)?;
            if tree.parent == c.root {
                return Ok(Some(cur));
            }
            if tree.parent == 0 || tree.parent == cur {
                break;
            }
            cur = tree.parent;
        }
        Ok(None)
    })
    .ok()
    .flatten()
}

/// 顶层客户端窗口列表，最前面的在前（反转 EWMH 自底向上的堆叠顺序）。
pub fn client_list_top_first() -> Vec<u32> {
    with_conn(|c| {
        let mut list = property_u32s(
            c,
            c.root,
            c.atoms.net_client_list_stacking,
            AtomEnum::WINDOW,
        );
        if list.is_empty() {
            list = property_u32s(c, c.root, c.atoms.net_client_list, AtomEnum::WINDOW);
        }
        if list.is_empty() {
            if let Ok(tree) = c.conn.query_tree(c.root) {
                if let Ok(reply) = tree.reply() {
                    list = reply.children;
                }
            }
        }
        list.reverse();
        Ok(list)
    })
    .unwrap_or_default()
}

/// 激活/切到指定窗口（EWMH `_NET_ACTIVE_WINDOW`，兼容最小化窗口恢复）。
pub fn activate_window(xid: u32) -> bool {
    with_conn(|c| {
        let attr = c
            .conn
            .get_window_attributes(xid)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        if attr.class == xproto::WindowClass::INPUT_ONLY {
            return Ok(false);
        }
        let _ = c.conn.map_window(xid);
        let ev = xproto::ClientMessageEvent::new(
            32,
            xid,
            c.atoms.net_active_window,
            [2u32, x11rb::CURRENT_TIME, 0, 0, 0],
        );
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        c.conn.send_event(false, c.root, mask, ev).map_err(xe)?;
        let _ = c
            .conn
            .set_input_focus(xproto::InputFocus::POINTER_ROOT, xid, x11rb::CURRENT_TIME);
        c.conn.flush().map_err(xe)?;
        Ok(true)
    })
    .unwrap_or(false)
}

// ── 窗口形状（XShape）：可见区域 + 点击穿透区域 ─────────────

fn shape_store_set(xid: u32, rects: Vec<xproto::Rectangle>) {
    let mut store = SHAPES.lock().unwrap_or_else(|e| e.into_inner());
    store.retain(|(id, _)| *id != xid);
    store.push((xid, rects));
}

fn shape_store_get(xid: u32) -> Option<Vec<xproto::Rectangle>> {
    let store = SHAPES.lock().unwrap_or_else(|e| e.into_inner());
    store
        .iter()
        .find(|(id, _)| *id == xid)
        .map(|(_, rects)| rects.clone())
}

/// 把矩形统一为有效的 X11 矩形列表；空列表或没有有效矩形时用 1×1 占位：
/// XShape 的空区域会被视作“恢复默认整窗”，用 1×1 才能实现完全点击穿透/隐藏。
fn to_x11_rects(rects: &[Rect]) -> Vec<xproto::Rectangle> {
    let valid: Vec<xproto::Rectangle> = rects
        .iter()
        .filter(|r| r.w > 0 && r.h > 0)
        .map(|r| xproto::Rectangle {
            x: r.x.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            y: r.y.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
            width: r.w.clamp(1, u16::MAX as i32) as u16,
            height: r.h.clamp(1, u16::MAX as i32) as u16,
        })
        .collect();
    if valid.is_empty() {
        vec![xproto::Rectangle {
            x: 0,
            y: 0,
            width: 1,
            height: 1,
        }]
    } else {
        valid
    }
}

/// 设置主窗口的可见区域与输入区域（均为同一组本地坐标矩形）。
/// rects 为空时使用 1×1 占位区域，使整屏透明窗口完全点击穿透。
pub fn set_window_shape(xid: u32, rects: &[Rect]) {
    let display = to_x11_rects(rects);
    shape_store_set(xid, display.clone());
    let _ = with_conn(|c| {
        let ordering = xproto::ClipOrdering::UNSORTED;
        c.conn
            .shape_rectangles(
                shape::SO::SET,
                shape::SK::BOUNDING,
                ordering,
                xid,
                0,
                0,
                &display,
            )
            .map_err(xe)?;
        c.conn
            .shape_rectangles(
                shape::SO::SET,
                shape::SK::INPUT,
                ordering,
                xid,
                0,
                0,
                &display,
            )
            .map_err(xe)?;
        c.conn.flush().map_err(xe)?;
        Ok(())
    });
}

/// 本程序截图瞬间临时隐藏 HUD 窗口：把可见形状收缩为 1×1，保留输入形状不动。
/// 返回实际被隐藏（原本可见）的窗口列表，供截图结束后恢复。
pub fn hide_windows_for_capture(xids: &[u32]) -> Vec<u32> {
    let mut hidden = Vec::new();
    let placeholder = [xproto::Rectangle {
        x: 0,
        y: 0,
        width: 1,
        height: 1,
    }];
    let _ = with_conn(|c| {
        for &xid in xids {
            if !window_visible(xid) {
                continue;
            }
            let ok = c
                .conn
                .shape_rectangles(
                    shape::SO::SET,
                    shape::SK::BOUNDING,
                    xproto::ClipOrdering::UNSORTED,
                    xid,
                    0,
                    0,
                    &placeholder,
                )
                .is_ok();
            // 主窗口同时收缩输入区域，截图瞬间不响应点击；无保存区域的语音浮层保持点击穿透。
            if ok && shape_store_get(xid).is_some() {
                let _ = c.conn.shape_rectangles(
                    shape::SO::SET,
                    shape::SK::INPUT,
                    xproto::ClipOrdering::UNSORTED,
                    xid,
                    0,
                    0,
                    &placeholder,
                );
            }
            if ok {
                hidden.push(xid);
            }
        }
        if !hidden.is_empty() {
            c.conn.flush().map_err(xe)?;
        }
        Ok(())
    });
    hidden
}

/// 恢复被 `hide_windows_for_capture` 临时隐藏的窗口：
/// 主窗口恢复之前保存的可见/输入区域；语音字幕浮层恢复为无形状（整窗）。
pub fn restore_windows_after_capture(hidden: &[u32]) {
    if hidden.is_empty() {
        return;
    }
    let _ = with_conn(|c| {
        for &xid in hidden {
            if let Some(rects) = shape_store_get(xid) {
                let ordering = xproto::ClipOrdering::UNSORTED;
                let _ = c.conn.shape_rectangles(
                    shape::SO::SET,
                    shape::SK::BOUNDING,
                    ordering,
                    xid,
                    0,
                    0,
                    &rects,
                );
                let _ = c.conn.shape_rectangles(
                    shape::SO::SET,
                    shape::SK::INPUT,
                    ordering,
                    xid,
                    0,
                    0,
                    &rects,
                );
            } else {
                // source bitmap 为 None：清除 Bounding 形状，恢复默认整窗区域。
                let _ =
                    c.conn
                        .shape_mask(shape::SO::SET, shape::SK::BOUNDING, xid, 0, 0, x11rb::NONE);
            }
        }
        let _ = c.conn.flush();
        Ok(())
    });
}

// ── 截图 ─────────────────────────────────────────────────

/// 截取主屏根窗口（XGetImage），转为 RGB 图像。
pub fn capture_root() -> Result<RgbImage, String> {
    with_conn(|c| {
        let geom = c
            .conn
            .get_geometry(c.root)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        let w = geom.width as u32;
        let h = geom.height as u32;
        if w == 0 || h == 0 {
            return Err("屏幕尺寸异常".to_string());
        }
        let width: u16 = w
            .try_into()
            .map_err(|_| "屏幕宽度超出 X11 限制".to_string())?;
        let height: u16 = h
            .try_into()
            .map_err(|_| "屏幕高度超出 X11 限制".to_string())?;
        let (image, visual_id) = Image::get(&c.conn, c.root, 0, 0, width, height)
            .map_err(|e| format!("X11 截图失败：{}", e))?;
        let root = &c.conn.setup().roots[c.screen];
        let visual = root
            .allowed_depths
            .iter()
            .flat_map(|d| d.visuals.iter())
            .find(|v| v.visual_id == visual_id)
            .ok_or_else(|| "未找到根窗口像素格式".to_string())?;
        let layout = PixelLayout::from_visual_type(*visual)
            .map_err(|e| format!("不支持的 X11 像素格式：{}", e))?;
        let mut rgb = vec![0u8; (w as usize) * (h as usize) * 3];
        if image.bits_per_pixel() == BitsPerPixel::B32 {
            // 常见 24/32 位真彩色：直接按行读取原始像素，避免逐像素 bounds 检查。
            let pad_bits: usize = match image.scanline_pad() {
                ScanlinePad::Pad8 => 8,
                ScanlinePad::Pad16 => 16,
                _ => 32,
            };
            let row_bits = (width as usize) * 32;
            let stride = ((row_bits + pad_bits - 1) / pad_bits) * (pad_bits / 8);
            let lsb = image.byte_order() == ImageOrder::LsbFirst;
            let data = image.data();
            let mut idx = 0usize;
            for y in 0..height as usize {
                let row = &data[y * stride..];
                for x in 0..width as usize {
                    let b = row[x * 4..x * 4 + 4].try_into().unwrap_or([0; 4]);
                    let pixel = if lsb {
                        u32::from_le_bytes(b)
                    } else {
                        u32::from_be_bytes(b)
                    };
                    let (r, g, b) = layout.decode(pixel);
                    rgb[idx] = (r >> 8) as u8;
                    rgb[idx + 1] = (g >> 8) as u8;
                    rgb[idx + 2] = (b >> 8) as u8;
                    idx += 3;
                }
            }
        } else {
            let mut idx = 0usize;
            for y in 0..height {
                for x in 0..width {
                    let pixel = image.get_pixel(x, y);
                    let (r, g, b) = layout.decode(pixel);
                    rgb[idx] = (r >> 8) as u8;
                    rgb[idx + 1] = (g >> 8) as u8;
                    rgb[idx + 2] = (b >> 8) as u8;
                    idx += 3;
                }
            }
        }
        RgbImage::from_raw(w, h, rgb).ok_or_else(|| "构建 RGB 图像失败".to_string())
    })
}

// ── 键鼠注入（XTest） ─────────────────────────────────────

pub fn move_pointer(x: i32, y: i32) -> Result<(), String> {
    with_conn(|c| {
        c.conn
            .xtest_fake_input(
                xproto::MOTION_NOTIFY_EVENT,
                0, // 0 = 绝对坐标（1 = 相对位移）
                x11rb::CURRENT_TIME,
                c.root,
                x.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                y.clamp(i16::MIN as i32, i16::MAX as i32) as i16,
                0,
            )
            .map_err(xe)?;
        c.conn.flush().map_err(xe)?;
        Ok(())
    })
}

pub fn pointer_pos() -> Option<(i32, i32)> {
    with_conn(|c| {
        let reply = c
            .conn
            .query_pointer(c.root)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        Ok((reply.root_x as i32, reply.root_y as i32))
    })
    .ok()
}

pub fn button_event(press: bool, button: u8) -> Result<(), String> {
    with_conn(|c| {
        let ty = if press {
            xproto::BUTTON_PRESS_EVENT
        } else {
            xproto::BUTTON_RELEASE_EVENT
        };
        c.conn
            .xtest_fake_input(ty, button, x11rb::CURRENT_TIME, c.root, 0, 0, 0)
            .map_err(xe)?;
        c.conn.flush().map_err(xe)?;
        Ok(())
    })
}

pub fn key_event(press: bool, keycode: u8) -> Result<(), String> {
    with_conn(|c| {
        let ty = if press {
            xproto::KEY_PRESS_EVENT
        } else {
            xproto::KEY_RELEASE_EVENT
        };
        c.conn
            .xtest_fake_input(ty, keycode, x11rb::CURRENT_TIME, c.root, 0, 0, 0)
            .map_err(xe)?;
        c.conn.flush().map_err(xe)?;
        Ok(())
    })
}

/// 按 X11 keysym 查找当前键盘映射下的 keycode（任意 shift 层均可）。
pub fn keycode_for_keysym(keysym: u32) -> Option<u8> {
    with_conn(|c| {
        let setup = c.conn.setup();
        let min = setup.min_keycode;
        let max = setup.max_keycode;
        if max < min {
            return Ok(None);
        }
        let count = max - min + 1;
        let reply = c
            .conn
            .get_keyboard_mapping(min, count)
            .map_err(xe)?
            .reply()
            .map_err(xe)?;
        let per = reply.keysyms_per_keycode as usize;
        if per == 0 {
            return Ok(None);
        }
        for (idx, chunk) in reply.keysyms.chunks(per).enumerate() {
            if chunk.iter().any(|&k| k == keysym) {
                return Ok(Some(min + idx as u8));
            }
        }
        Ok(None)
    })
    .ok()
    .flatten()
}

/// 单次 XQueryKeymap 查询多个 keycode 的按下状态。
pub fn keymap_states(keycodes: &[u8]) -> Vec<bool> {
    with_conn(|c| {
        let reply = c.conn.query_keymap().map_err(xe)?.reply().map_err(xe)?;
        Ok(keycodes
            .iter()
            .map(|&kc| {
                let byte = (kc as usize) / 8;
                let bit = (kc as usize) % 8;
                byte < reply.keys.len() && (reply.keys[byte] & (1 << bit)) != 0
            })
            .collect())
    })
    .unwrap_or_default()
}

// ── X11 剪贴板（Selection Owner） ────────────────────────

/// 写入 CLIPBOARD 并在后台线程持续响应其他程序的粘贴请求，直到失去所有权。
pub fn set_clipboard_text(text: &str) -> Result<(), String> {
    use std::thread;
    use x11rb::protocol::Event;

    let (conn, screen) = x11rb::connect(None).map_err(|e| format!("连接 X11 失败：{}", e))?;
    let root = conn.setup().roots[screen].root;
    let win = conn.generate_id().map_err(xe)?;
    conn.create_window(
        0,
        win,
        root,
        0,
        0,
        1,
        1,
        0,
        xproto::WindowClass::INPUT_ONLY,
        0,
        &xproto::CreateWindowAux::new(),
    )
    .map_err(xe)?;
    let clipboard = intern(&conn, "CLIPBOARD")?;
    let targets = intern(&conn, "TARGETS")?;
    let utf8 = intern(&conn, "UTF8_STRING")?;
    let text_atom = intern(&conn, "TEXT")?;
    let string_atom = intern(&conn, "STRING")?;
    let time = x11rb::CURRENT_TIME;
    conn.set_selection_owner(win, clipboard, time).map_err(xe)?;
    conn.flush().map_err(xe)?;
    let owned = text.to_string();
    thread::spawn(move || loop {
        match conn.wait_for_event() {
            Ok(Event::SelectionRequest(req)) => {
                let mut reply_prop = req.property;
                let ok: Result<(), String> = (|| {
                    if req.property == x11rb::NONE {
                        reply_prop = x11rb::NONE;
                        return Ok(());
                    }
                    if req.target == targets {
                        let atoms = [targets, utf8, text_atom, string_atom];
                        let mut data = Vec::with_capacity(atoms.len() * 4);
                        for a in atoms {
                            data.extend_from_slice(&a.to_ne_bytes());
                        }
                        conn.change_property(
                            xproto::PropMode::REPLACE,
                            req.requestor,
                            req.property,
                            AtomEnum::ATOM,
                            32,
                            atoms.len() as u32,
                            &data,
                        )
                        .map_err(xe)?;
                    } else if req.target == utf8
                        || req.target == text_atom
                        || req.target == string_atom
                    {
                        conn.change_property(
                            xproto::PropMode::REPLACE,
                            req.requestor,
                            req.property,
                            req.target,
                            8,
                            owned.len() as u32,
                            owned.as_bytes(),
                        )
                        .map_err(xe)?;
                    } else {
                        reply_prop = x11rb::NONE;
                    }
                    Ok(())
                })();
                if ok.is_err() {
                    reply_prop = x11rb::NONE;
                }
                let notify = xproto::SelectionNotifyEvent {
                    response_type: xproto::SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: req.time,
                    requestor: req.requestor,
                    selection: req.selection,
                    target: req.target,
                    property: reply_prop,
                };
                let _ = conn.send_event(false, req.requestor, EventMask::NO_EVENT, notify);
                let _ = conn.flush();
            }
            Ok(Event::SelectionClear(_)) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    });
    Ok(())
}
