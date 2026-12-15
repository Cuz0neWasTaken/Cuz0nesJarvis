//! Native Win32 GDI screen capture & webcam capture for Gemini Vision.

use std::io::Cursor;
use std::process::Command;

use image::{DynamicImage, ImageFormat, RgbaImage};

use crate::core::paths::configure_hidden;

/// Capture primary screen as raw RGBA `DynamicImage`.
pub fn capture_screen_image() -> anyhow::Result<DynamicImage> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::Graphics::Gdi::{
            BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
            GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
            DIB_RGB_COLORS, SRCCOPY,
        };
        use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

        let w = GetSystemMetrics(SM_CXSCREEN).max(1);
        let h = GetSystemMetrics(SM_CYSCREEN).max(1);
        let hdc_screen = GetDC(None);
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
        let old = SelectObject(hdc_mem, hbm);

        let mut ps_err = false;
        let blt_res = BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, 0, 0, SRCCOPY);

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bgra = vec![0u8; (w * h * 4) as usize];
        if blt_res.is_ok() {
            let lines = GetDIBits(
                hdc_mem,
                hbm,
                0,
                h as u32,
                Some(bgra.as_mut_ptr() as *mut _),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            if lines == 0 {
                ps_err = true;
            }
        }

        // Always restore and release GDI handles even when BitBlt or GetDIBits fails.
        SelectObject(hdc_mem, old);
        let _ = DeleteObject(hbm);
        let _ = DeleteDC(hdc_mem);
        ReleaseDC(None, hdc_screen);

        blt_res?;
        if ps_err {
            anyhow::bail!("GetDIBits failed capturing screen pixels");
        }

        // Convert BGRA -> RGBA
        for px in bgra.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        let img = RgbaImage::from_raw(w as u32, h as u32, bgra)
            .ok_or_else(|| anyhow::anyhow!("Failed constructing screen image"))?;
        Ok(DynamicImage::ImageRgba8(img))
    }
    #[cfg(not(windows))]
    {
        anyhow::bail!("Screen capture supported on Windows")
    }
}

/// Capture screen as full-res PNG bytes plus `(width, height)`.
pub fn capture_screen_png_with_size() -> anyhow::Result<(Vec<u8>, u32, u32)> {
    let img = capture_screen_image()?;
    let (w, h) = (img.width(), img.height());
    let mut out = Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png)?;
    Ok((out.into_inner(), w, h))
}

/// Capture screen resized to max 1280x720 JPEG (quality 82) for Gemini Live vision.
pub fn capture_screen_jpeg() -> anyhow::Result<Vec<u8>> {
    let img = capture_screen_image()?;
    let thumb = img.thumbnail(1280, 720).to_rgb8();
    let mut out = Cursor::new(Vec::new());
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 82);
    enc.encode_image(&thumb)?;
    Ok(out.into_inner())
}

/// Capture a single webcam frame as JPEG (uses ffmpeg DirectShow if available,
/// falling back to a screen capture if no webcam CLI is present).
pub fn capture_camera_jpeg() -> anyhow::Result<Vec<u8>> {
    let uniq = chrono::Local::now().timestamp_nanos_opt().unwrap_or(0);
    let tmp = std::env::temp_dir().join(format!("jarvis_cam_{}_{uniq}.jpg", std::process::id()));
    let _ = std::fs::remove_file(&tmp);

    // Try ffmpeg dshow capture if ffmpeg is installed
    let mut list_cmd = Command::new("ffmpeg");
    configure_hidden(&mut list_cmd);
    if let Ok(out) = list_cmd
        .args(["-list_devices", "true", "-f", "dshow", "-i", "dummy"])
        .output()
    {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let re = regex::Regex::new(r#""([^"]+)"\s*\(video\)"#).unwrap();
        if let Some(cap) = re.captures(&stderr) {
            let dev = &cap[1];
            let mut cap_cmd = Command::new("ffmpeg");
            configure_hidden(&mut cap_cmd);
            let _ = cap_cmd
                .args([
                    "-y",
                    "-f",
                    "dshow",
                    "-i",
                    &format!("video={dev}"),
                    "-frames:v",
                    "1",
                    "-q:v",
                    "4",
                    tmp.to_str().unwrap_or("cam.jpg"),
                ])
                .output();
            if tmp.is_file() {
                let bytes = std::fs::read(&tmp)?;
                let _ = std::fs::remove_file(&tmp);
                return Ok(bytes);
            }
        }
    }
    anyhow::bail!("No webcam capture backend available (install ffmpeg or check camera permissions)")
}
