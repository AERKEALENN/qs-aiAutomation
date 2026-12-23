//! AI 操作电脑期间的系统鼠标指针。
//!
//! 应用图标、安装包与 AI 运行时的系统光标共用同一枚蓝色简约鼠标指针：
//! 无尾巴的高挑圆角箭头、加粗空心描边，整体倾斜 12°。
//! 任务开始时把常见的系统光标（箭头、文本、链接、忙碌、调整大小等）
//! 全部替换为内嵌的蓝色指针光标（热点在箭头尖端）；停止、结束或退出时通过
//! `SPI_SETCURSORS` 重新加载用户当前的光标方案，恢复原样。

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;

static AI_CURSOR_ACTIVE: AtomicBool = AtomicBool::new(false);
static CURSOR_LOCK: Mutex<()> = Mutex::new(());
/// AI 光标启用前的系统指针阴影开关：0=原本关闭，1=原本开启，2=未知/未保存。
/// AI 蓝色光标运行期间临时关闭系统“鼠标指针阴影”，停止/恢复原光标时再还原用户原来的设置。
#[cfg_attr(not(windows), allow(dead_code))]
static AI_SHADOW_SAVED: AtomicU8 = AtomicU8::new(2);

/// 由 `ui` 同款图标生成的 Windows 光标文件，包含 32/48/64 像素三种尺寸。
#[cfg_attr(not(windows), allow(dead_code))]
const AI_CURSOR_BYTES: &[u8] = include_bytes!("../assets/ai-cursor.cur");

#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CurEntry {
    width: u32,
    height: u32,
    hotspot_x: u16,
    hotspot_y: u16,
    offset: usize,
    size: usize,
}

/// 解析 .cur：ICONDIR + 多个 ICONDIRENTRY（热点在目录项中）。
#[cfg_attr(not(windows), allow(dead_code))]
fn parse_cur(data: &[u8]) -> Option<Vec<CurEntry>> {
    if data.len() < 6 {
        return None;
    }
    let reserved = u16::from_le_bytes([data[0], data[1]]);
    let kind = u16::from_le_bytes([data[2], data[3]]);
    let count = u16::from_le_bytes([data[4], data[5]]) as usize;
    if reserved != 0 || kind != 2 || count == 0 || data.len() < 6 + count * 16 {
        return None;
    }
    let mut entries = Vec::with_capacity(count);
    for i in 0..count {
        let b = 6 + i * 16;
        let width = if data[b] == 0 { 256 } else { data[b] as u32 };
        let height = if data[b + 1] == 0 {
            256
        } else {
            data[b + 1] as u32
        };
        let hotspot_x = u16::from_le_bytes([data[b + 4], data[b + 5]]);
        let hotspot_y = u16::from_le_bytes([data[b + 6], data[b + 7]]);
        let size =
            u32::from_le_bytes([data[b + 8], data[b + 9], data[b + 10], data[b + 11]]) as usize;
        let offset =
            u32::from_le_bytes([data[b + 12], data[b + 13], data[b + 14], data[b + 15]]) as usize;
        if size == 0 || offset.checked_add(size)? > data.len() {
            return None;
        }
        entries.push(CurEntry {
            width,
            height,
            hotspot_x,
            hotspot_y,
            offset,
            size,
        });
    }
    Some(entries)
}

/// 选择与当前系统光标尺寸最接近的一档，避免缩放发虚。
#[cfg_attr(not(windows), allow(dead_code))]
fn choose_entry(entries: &[CurEntry], desired: u32) -> Option<CurEntry> {
    entries
        .iter()
        .copied()
        .min_by_key(|e| (e.width.max(e.height) as i64 - desired as i64).abs())
}

/// `CreateIconFromResourceEx` 的 RT_CURSOR 资源格式以 LOCALHEADER（热点 x、y）开头，
/// 随后是 .cur 中的 DIB 数据。
#[cfg_attr(not(windows), allow(dead_code))]
fn cursor_bits(data: &[u8], entry: &CurEntry) -> Vec<u8> {
    let mut bits = Vec::with_capacity(4 + entry.size);
    bits.extend_from_slice(&entry.hotspot_x.to_le_bytes());
    bits.extend_from_slice(&entry.hotspot_y.to_le_bytes());
    bits.extend_from_slice(&data[entry.offset..entry.offset + entry.size]);
    bits
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, DestroyCursor, GetSystemMetrics, SetSystemCursor,
        SystemParametersInfoW, HCURSOR, HICON, LR_DEFAULTCOLOR, OCR_APPSTARTING, OCR_CROSS,
        OCR_HAND, OCR_HELP, OCR_IBEAM, OCR_NO, OCR_NORMAL, OCR_SIZEALL, OCR_SIZENESW, OCR_SIZENS,
        OCR_SIZENWSE, OCR_SIZEWE, OCR_UP, OCR_WAIT, SM_CXCURSOR, SM_CYCURSOR, SPI_GETCURSORSHADOW,
        SPI_SETCURSORS, SPI_SETCURSORSHADOW, SYSTEM_CURSOR_ID, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };

    /// 替换全部常见系统光标形态，保证 AI 操作时指针落在任何控件上都显示蓝色鼠标指针。
    const CURSOR_IDS: [SYSTEM_CURSOR_ID; 14] = [
        OCR_NORMAL,
        OCR_IBEAM,
        OCR_WAIT,
        OCR_CROSS,
        OCR_UP,
        OCR_SIZENWSE,
        OCR_SIZENESW,
        OCR_SIZEWE,
        OCR_SIZENS,
        OCR_SIZEALL,
        OCR_NO,
        OCR_HAND,
        OCR_APPSTARTING,
        OCR_HELP,
    ];
    const FUNC_VER: u32 = 0x0003_0000;

    pub fn restore_raw() {
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_SETCURSORS,
                0,
                None,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
        }
    }

    fn get_cursor_shadow() -> Option<bool> {
        let mut value: i32 = 0;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCURSORSHADOW,
                0,
                Some(&mut value as *mut i32 as *mut core::ffi::c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        }
        .is_ok();
        if ok {
            Some(value != 0)
        } else {
            None
        }
    }

    fn set_cursor_shadow(on: bool) -> bool {
        // SPI_SETCURSORSHADOW 的行为：pvParam 非空指针开启阴影，pvParam 为 NULL 关闭阴影。
        let mut value: i32 = 1;
        let pv = if on {
            Some(&mut value as *mut i32 as *mut core::ffi::c_void)
        } else {
            None
        };
        unsafe {
            SystemParametersInfoW(
                SPI_SETCURSORSHADOW,
                0,
                pv,
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        }
        .is_ok()
    }

    /// 进入 AI 光标前调用：记住用户原来的指针阴影开关，并临时关闭系统指针阴影（不改注册表）。
    pub fn disable_shadow_for_ai() {
        let cur = get_cursor_shadow().unwrap_or(false);
        AI_SHADOW_SAVED.store(if cur { 1 } else { 0 }, Ordering::SeqCst);
        if cur {
            let _ = set_cursor_shadow(false);
        }
    }

    /// 恢复用户原光标时调用：如果之前指针阴影是开启的，重新开启并还原设置。
    pub fn restore_shadow_after_ai() {
        let saved = AI_SHADOW_SAVED.swap(2, Ordering::SeqCst);
        if saved == 1 {
            let _ = set_cursor_shadow(true);
        }
    }

    fn create_cursor(entry: &CurEntry, desired_w: i32, desired_h: i32) -> Option<HICON> {
        let bits = cursor_bits(AI_CURSOR_BYTES, entry);
        unsafe {
            CreateIconFromResourceEx(
                &bits,
                false,
                FUNC_VER,
                desired_w,
                desired_h,
                LR_DEFAULTCOLOR,
            )
            .ok()
        }
    }

    pub fn apply() -> Result<(), String> {
        let entries =
            parse_cur(AI_CURSOR_BYTES).ok_or_else(|| "内嵌光标文件格式无效".to_string())?;
        let (sys_w, sys_h) =
            unsafe { (GetSystemMetrics(SM_CXCURSOR), GetSystemMetrics(SM_CYCURSOR)) };
        let desired_w = if sys_w > 0 { sys_w } else { 32 };
        let desired_h = if sys_h > 0 { sys_h } else { 32 };
        let entry = choose_entry(&entries, desired_w.max(desired_h) as u32)
            .ok_or_else(|| "内嵌光标没有可用尺寸".to_string())?;
        // 先清掉可能上次异常退出残留的自定义光标，再逐项安装。
        restore_raw();
        let mut applied = 0usize;
        let mut last_err = String::new();
        for id in CURSOR_IDS {
            let Some(hicon) = create_cursor(&entry, desired_w, desired_h) else {
                last_err = std::io::Error::last_os_error().to_string();
                continue;
            };
            // SetSystemCursor 成功时会接管并销毁 hcur，失败时需要自行销毁。
            match unsafe { SetSystemCursor(HCURSOR(hicon.0), id) } {
                Ok(()) => applied += 1,
                Err(e) => {
                    last_err = e.to_string();
                    let _ = unsafe { DestroyCursor(HCURSOR(hicon.0)) };
                }
            }
        }
        if applied == 0 {
            Err(if last_err.is_empty() {
                "SetSystemCursor 未替换任何系统光标".to_string()
            } else {
                last_err
            })
        } else {
            Ok(())
        }
    }

    #[cfg(test)]
    pub fn inspect(entry: &CurEntry, desired_w: i32, desired_h: i32) -> Option<(u32, u32, bool)> {
        use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};
        let hicon = create_cursor(entry, desired_w, desired_h)?;
        let mut info = ICONINFO::default();
        let ok = unsafe { GetIconInfo(hicon, &mut info) }.is_ok();
        let result = if ok {
            Some((
                info.xHotspot,
                info.yHotspot,
                !info.hbmColor.is_invalid() && !info.fIcon.as_bool(),
            ))
        } else {
            None
        };
        unsafe {
            if !info.hbmColor.is_invalid() {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(info.hbmColor.into());
            }
            if !info.hbmMask.is_invalid() {
                let _ = windows::Win32::Graphics::Gdi::DeleteObject(info.hbmMask.into());
            }
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(hicon);
        }
        result
    }
}

/// 切换 AI 运行光标。重复调用安全；未激活时关闭不会触碰系统光标。
pub fn set_ai_cursor(active: bool) {
    let _guard = CURSOR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    #[cfg(windows)]
    {
        if active {
            if AI_CURSOR_ACTIVE.load(Ordering::SeqCst) {
                return;
            }
            // AI 蓝色光标不显示系统指针阴影；先记录原设置，恢复原光标时再还原。
            win::disable_shadow_for_ai();
            match win::apply() {
                Ok(()) => {
                    AI_CURSOR_ACTIVE.store(true, Ordering::SeqCst);
                }
                Err(e) => {
                    win::restore_shadow_after_ai();
                    eprintln!("[光标] 切换 AI 鼠标光标失败：{}", e);
                }
            }
        } else if AI_CURSOR_ACTIVE.swap(false, Ordering::SeqCst) {
            win::restore_raw();
            win::restore_shadow_after_ai();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = active;
    }
}

/// 启动与退出时调用：清理可能残留的自定义系统光标，恢复用户当前光标方案。
pub fn restore_system_cursors() {
    let _guard = CURSOR_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    AI_CURSOR_ACTIVE.store(false, Ordering::SeqCst);
    #[cfg(windows)]
    {
        win::restore_raw();
        win::restore_shadow_after_ai();
    }
}

/// 作用域守卫：即使任务线程提前退出/异常展开，也不会把系统光标留在蓝色鼠标指针。
pub struct AiCursorGuard;

impl Drop for AiCursorGuard {
    fn drop(&mut self) {
        set_ai_cursor(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_cursor_has_three_sizes_and_tip_hotspots() {
        let entries = parse_cur(AI_CURSOR_BYTES).expect("cursor parses");
        let sizes: Vec<u32> = entries.iter().map(|e| e.width).collect();
        assert_eq!(sizes, vec![32, 48, 64]);
        for e in &entries {
            assert_eq!(e.width, e.height);
            // 指针热点在指针尖端（左上方），而不是中心
            assert!((e.hotspot_x as u32) * 3 <= e.width && (e.hotspot_y as u32) * 3 <= e.height);
        }
        assert_eq!(
            entries
                .iter()
                .map(|e| (e.hotspot_x, e.hotspot_y))
                .collect::<Vec<_>>(),
            vec![(6, 6), (10, 8), (13, 11)]
        );
    }

    #[test]
    fn choose_entry_picks_nearest_size() {
        let entries = parse_cur(AI_CURSOR_BYTES).expect("cursor parses");
        assert_eq!(choose_entry(&entries, 32).unwrap().width, 32);
        assert_eq!(choose_entry(&entries, 48).unwrap().width, 48);
        assert_eq!(choose_entry(&entries, 64).unwrap().width, 64);
        assert_eq!(choose_entry(&entries, 40).unwrap().width, 32);
        assert_eq!(choose_entry(&entries, 62).unwrap().width, 64);
    }

    #[test]
    fn cursor_resource_bits_start_with_local_header_hotspot() {
        let entries = parse_cur(AI_CURSOR_BYTES).expect("cursor parses");
        let e = choose_entry(&entries, 32).unwrap();
        let bits = cursor_bits(AI_CURSOR_BYTES, &e);
        assert_eq!(bits.len(), 4 + e.size);
        assert_eq!(u16::from_le_bytes([bits[0], bits[1]]), e.hotspot_x);
        assert_eq!(u16::from_le_bytes([bits[2], bits[3]]), e.hotspot_y);
        // 后面紧跟 BITMAPINFOHEADER (biSize = 40)
        assert_eq!(u32::from_le_bytes([bits[4], bits[5], bits[6], bits[7]]), 40);
    }

    #[cfg(windows)]
    #[test]
    fn creates_color_cursor_with_expected_hotspot() {
        let entries = parse_cur(AI_CURSOR_BYTES).expect("cursor parses");
        let e = choose_entry(&entries, 32).unwrap();
        let (hx, hy, color) = win::inspect(&e, 32, 32).expect("cursor created");
        assert_eq!((hx, hy), (e.hotspot_x as u32, e.hotspot_y as u32));
        assert_eq!((hx, hy), (6, 6));
        assert!(color, "cursor has a color bitmap");
    }
}
