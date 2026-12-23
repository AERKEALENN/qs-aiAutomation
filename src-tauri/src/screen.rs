use base64::Engine;
use chrono::Local;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::RgbImage;
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HDC, HGDIOBJ,
    SRCCOPY,
};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SetProcessDPIAware, SM_CXSCREEN, SM_CYSCREEN,
};

use crate::config::Config;

pub const SETTLE_MAX: f64 = 1.2;
pub const SETTLE_POLL: f64 = 0.15;
pub const HIST_AGE_SCALE: f64 = 0.5;
pub const HIST_AGE_QUALITY: u8 = 40;

/// Windows DPI 感知：让截图坐标与鼠标坐标处于同一物理像素坐标系。
/// 必须在创建任何窗口/截图之前调用。
pub fn init_dpi_awareness() {
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_err() {
            let _ = SetProcessDPIAware();
        }
    }
}

pub fn screen_size() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

/// 串行化本进程截图，避免两次截图重叠时前一次恢复 WDA_NONE 影响后一次排除 HUD。
static CAPTURE_LOCK: Mutex<()> = Mutex::new(());

/// 全屏截图（GDI BitBlt，主屏物理像素），返回 RGB 图像。
/// 仅在本程序截图期间临时排除主窗口（HUD 顶栏、二级窗口、当前决策卡片不会进入画面）；
/// 平时窗口是普通的 `WDA_NONE`，其他截图软件/录屏/远程控制都能正常截到完整界面。
pub fn capture_screen() -> Result<RgbImage, String> {
    let _serial = CAPTURE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _hide_hud = crate::dock::exclude_hud_from_own_capture();
    let (w, h) = screen_size();
    if w <= 0 || h <= 0 {
        return Err(format!("屏幕尺寸异常：{}x{}", w, h));
    }
    unsafe {
        let screen_dc: HDC = GetDC(None);
        if screen_dc.0.is_null() {
            return Err("GetDC 失败".to_string());
        }
        let mem_dc = CreateCompatibleDC(Some(screen_dc));
        if mem_dc.0.is_null() {
            ReleaseDC(None, screen_dc);
            return Err("CreateCompatibleDC 失败".to_string());
        }
        let bmp = CreateCompatibleBitmap(screen_dc, w, h);
        if bmp.0.is_null() {
            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
            return Err("CreateCompatibleBitmap 失败".to_string());
        }
        let old = SelectObject(mem_dc, HGDIOBJ(bmp.0));
        let blt = BitBlt(mem_dc, 0, 0, w, h, Some(screen_dc), 0, 0, SRCCOPY);

        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // 负数 = top-down 行序
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let mut bgra = vec![0u8; (w as usize) * (h as usize) * 4];
        let lines = if blt.is_ok() {
            GetDIBits(
                mem_dc,
                bmp,
                0,
                h as u32,
                Some(bgra.as_mut_ptr() as *mut core::ffi::c_void),
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(mem_dc, old);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(mem_dc);
        ReleaseDC(None, screen_dc);

        if blt.is_err() {
            return Err("BitBlt 截屏失败".to_string());
        }
        if lines == 0 {
            return Err("GetDIBits 读取像素失败".to_string());
        }

        let mut rgb = vec![0u8; (w as usize) * (h as usize) * 3];
        for (i, px) in bgra.chunks_exact(4).enumerate() {
            // GDI 32 位 DIB 内存顺序为 B,G,R,X
            rgb[i * 3] = px[2];
            rgb[i * 3 + 1] = px[1];
            rgb[i * 3 + 2] = px[0];
        }
        RgbImage::from_raw(w as u32, h as u32, rgb).ok_or_else(|| "构建 RGB 图像失败".to_string())
    }
}

/// 缩放图像（scale=1.0 时返回克隆）。
pub fn resize_image(img: &RgbImage, scale: f64) -> RgbImage {
    if scale >= 1.0 {
        return img.clone();
    }
    let (w, h) = img.dimensions();
    let nw = ((w as f64 * scale) as u32).max(1);
    let nh = ((h as f64 * scale) as u32).max(1);
    image::imageops::resize(img, nw, nh, FilterType::Lanczos3)
}

pub fn encode_jpeg(img: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut buf: Vec<u8> = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
    enc.encode_image(img)
        .map_err(|e| format!("JPEG 编码失败：{}", e))?;
    Ok(buf)
}

pub fn b64_encode(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub fn data_url_from_b64(b64: &str) -> String {
    format!("data:image/jpeg;base64,{}", b64)
}

/// 缩放并编码为 JPEG base64。scale/quality 缺省用 Config / 默认值参数。
/// 返回 (base64, 缩放后宽, 缩放后高, 字节数)。
pub fn to_model_image(
    img: &RgbImage,
    cfg: &Config,
    save_path: Option<&Path>,
    scale: Option<f64>,
    quality: Option<u8>,
) -> Result<(String, u32, u32, usize), String> {
    let scale = scale.unwrap_or(cfg.img_scale);
    let quality = quality.unwrap_or(cfg.img_quality);
    let resized = resize_image(img, scale);
    let bytes = encode_jpeg(&resized, quality)?;
    if let Some(p) = save_path {
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(p, &bytes).map_err(|e| format!("保存截图失败 {}：{}", p.display(), e))?;
    }
    let (mw, mh) = resized.dimensions();
    let b64 = b64_encode(&bytes);
    Ok((b64, mw, mh, bytes.len()))
}

/// 截图粗签名（32x18 灰度字节）：两帧签名一致 ≈ 画面已稳定。
pub fn shot_sig(img: &RgbImage) -> Vec<u8> {
    let small = image::imageops::resize(img, 32, 18, FilterType::Triangle);
    let mut out = Vec::with_capacity(32 * 18);
    for p in small.pixels() {
        let r = p[0] as f64;
        let g = p[1] as f64;
        let b = p[2] as f64;
        out.push((0.299 * r + 0.587 * g + 0.114 * b) as u8);
    }
    out
}

/// 更新画面稳定判断：只有“至少观察到一次画面变化，且变化后连续两帧一致”才算稳定。
/// 画面始终未变化时返回 false，由调用方继续等到 SETTLE_MAX 上限。
fn settle_reached_stable(prev: &[u8], cur: &[u8], seen_change: &mut bool) -> bool {
    if cur != prev {
        *seen_change = true;
        false
    } else {
        *seen_change
    }
}

/// 动作后的自适应等待：至少出现一次画面变化后，连续两帧一致才继续；
/// 画面始终未变化时最多等到 SETTLE_MAX 秒；可被取消打断。
pub async fn wait_settle(cancel: &CancellationToken) {
    let Ok(first) = capture_screen() else {
        return;
    };
    let mut prev = shot_sig(&first);
    let mut seen_change = false;
    let deadline = Instant::now() + Duration::from_secs_f64(SETTLE_MAX);
    loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let step = (deadline - now).min(Duration::from_secs_f64(SETTLE_POLL));
        tokio::select! {
            _ = cancel.cancelled() => return,
            _ = tokio::time::sleep(step) => {}
        }
        if cancel.is_cancelled() || Instant::now() >= deadline {
            return;
        }
        let Ok(img) = capture_screen() else {
            continue;
        };
        let cur = shot_sig(&img);
        if settle_reached_stable(&prev, &cur, &mut seen_change) {
            return;
        }
        prev = cur;
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct SavedScreenshot {
    pub path: String,
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

/// “仅截图”模式：保存缩到 70%、JPEG q68 的缩略图到 photos/。
pub fn capture_single(cfg: &Config) -> Result<SavedScreenshot, String> {
    let raw = capture_screen()?;
    let (w, h) = raw.dimensions();
    let dir: PathBuf = cfg.base_dir.join("photos");
    fs::create_dir_all(&dir).map_err(|e| format!("创建 photos 目录失败：{}", e))?;
    let timestamp = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let filepath = dir.join(format!("screenshot_{}.jpg", timestamp));
    let nw = ((w as f64 * 0.70) as u32).max(1);
    let nh = ((h as f64 * 0.70) as u32).max(1);
    let thumb = image::imageops::resize(&raw, nw, nh, FilterType::Lanczos3);
    let bytes = encode_jpeg(&thumb, 68)?;
    fs::write(&filepath, &bytes)
        .map_err(|e| format!("保存截图失败 {}：{}", filepath.display(), e))?;
    let b64 = b64_encode(&bytes);
    Ok(SavedScreenshot {
        path: filepath.display().to_string(),
        data_url: data_url_from_b64(&b64),
        width: w,
        height: h,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg_roundtrip_and_resize() {
        let img = RgbImage::from_pixel(64, 48, image::Rgb([30, 120, 200]));
        let bytes = encode_jpeg(&img, 80).unwrap();
        assert!(bytes.len() > 100);
        assert_eq!(&bytes[..2], &[0xFF, 0xD8]);
        let small = resize_image(&img, 0.5);
        assert_eq!(small.dimensions(), (32, 24));
        assert_eq!(shot_sig(&img).len(), 32 * 18);
    }

    #[test]
    fn settle_requires_change_then_identical_frames() {
        let a = vec![1u8, 2, 3];
        let b = vec![1u8, 2, 4];
        let mut seen = false;
        // 画面未变化：不能结束，继续等到上限。
        assert!(!settle_reached_stable(&a, &a, &mut seen));
        assert!(!seen);
        assert!(!settle_reached_stable(&a, &a, &mut seen));
        // 首次变化：记录已变化，但仍需等待后续稳定帧。
        assert!(!settle_reached_stable(&a, &b, &mut seen));
        assert!(seen);
        // 变化后连续两帧一致：可以继续下一步。
        assert!(settle_reached_stable(&b, &b, &mut seen));
    }

    #[test]
    fn screen_size_is_positive_and_capture_works() {
        init_dpi_awareness();
        let (w, h) = screen_size();
        assert!(w > 0 && h > 0);
        let img = capture_screen().unwrap();
        assert_eq!(img.dimensions(), (w as u32, h as u32));
    }
}
