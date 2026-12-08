//! Local exe icon extraction (no network): the large icon of an exe as a PNG.
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, PrivateExtractIconsW, ICONINFO};

/// Writes the 256 px (else largest available) icon of `exe` to `out` as PNG; false on any failure.
pub fn extract_exe_icon(exe: &Path, out: &Path) -> bool {
    match extract(exe) {
        Some(img) => img.save_with_format(out, image::ImageFormat::Png).is_ok(),
        None => false,
    }
}

fn extract(exe: &Path) -> Option<image::RgbaImage> {
    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: plain Win32 calls on handles created and released in this function.
    unsafe {
        let mut icon = std::ptr::null_mut();
        if PrivateExtractIconsW(wide.as_ptr(), 0, 256, 256, &mut icon, std::ptr::null_mut(), 1, 0) != 1 || icon.is_null() {
            return None;
        }
        let mut info: ICONINFO = std::mem::zeroed();
        let img = (GetIconInfo(icon, &mut info) != 0).then(|| {
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(info.hbmColor, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut _);
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut px = vec![0u8; (w.max(0) * h.max(0) * 4) as usize];
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let rows = GetDIBits(dc, info.hbmColor, 0, h as u32, px.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
            DeleteDC(dc);
            (rows != 0 && w > 0 && h > 0).then(|| {
                for p in px.as_chunks_mut::<4>().0 {
                    p.swap(0, 2); // BGRA -> RGBA
                }
                // shortcut: icons without an alpha channel (old 24-bit) are shown fully opaque, not mask-cut.
                if px.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
                    px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
                }
                image::RgbaImage::from_raw(w as u32, h as u32, px)
            })
        });
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);
        DestroyIcon(icon);
        img.flatten().flatten()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn exe_icon_extracted() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("icon.png");
        assert!(super::extract_exe_icon(std::path::Path::new(r"C:\Windows\System32\notepad.exe"), &out));
        let img = image::open(&out).unwrap().to_rgba8();
        assert!(img.width() >= 32 && img.pixels().any(|p| p.0[3] > 0));
    }
}
