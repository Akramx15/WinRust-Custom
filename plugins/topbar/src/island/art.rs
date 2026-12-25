//! topbar: Dynamic Island twin-pill placement and cached SMTC album art rendering.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    CombineModeReplace, GdipCreateBitmapFromStream, GdipDisposeImage, GdipDrawImageRectRectI,
    GdipGetImageHeight, GdipGetImageWidth, GdipResetClip, GdipSetClipPath,
    GdipSetInterpolationMode, GpBitmap, GpImage, InterpolationModeHighQualityBicubic, UnitPixel,
};

/// Place the island beside the Minimal Pill when active, otherwise centered on the bar's monitor.
pub(crate) fn compute_island_x_beside_pill(
    mon_left: i32,
    mon_w: i32,
    island_w: i32,
    pill_rect: Option<(i32, i32, i32, i32)>,
    gap: i32,
    min_left: i32,
) -> i32 {
    if let Some((px, _py, _pw, _ph)) = pill_rect {
        return (px - gap - island_w).max(mon_left + min_left);
    }
    mon_left + (mon_w - island_w) / 2
}

/// Center-cropped aspect-fill source rectangle `(sx, sy, sw, sh)` inside `(src_w, src_h)` for `(dst_w, dst_h)`.
pub(crate) fn cover_crop(src_w: i32, src_h: i32, dst_w: i32, dst_h: i32) -> (i32, i32, i32, i32) {
    if src_w <= 0 || src_h <= 0 || dst_w <= 0 || dst_h <= 0 {
        return (0, 0, src_w.max(1), src_h.max(1));
    }
    let lhs = src_w as i64 * dst_h as i64;
    let rhs = dst_w as i64 * src_h as i64;
    if lhs > rhs {
        let cw = ((rhs / dst_h as i64) as i32).clamp(1, src_w);
        ((src_w - cw) / 2, 0, cw, src_h)
    } else if lhs < rhs {
        let ch = ((lhs / dst_w as i64) as i32).clamp(1, src_h);
        (0, (src_h - ch) / 2, src_w, ch)
    } else {
        (0, 0, src_w, src_h)
    }
}

thread_local! {
    static ART_CACHE: RefCell<Option<(u64, *mut GpBitmap, i32, i32)>> = const { RefCell::new(None) };
}

fn art_key(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (bytes.as_ptr() as u64);
    let mut mix_u64 = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x1000_0000_01b3);
    };
    mix_u64(bytes.len() as u64);
    for &b in bytes.iter().take(256) {
        mix_u64(b as u64);
    }
    if bytes.len() > 256 {
        for &b in &bytes[bytes.len() - 256..] {
            mix_u64(b as u64);
        }
    }
    h
}

unsafe fn cached_art(bytes: &[u8]) -> Option<(*mut GpBitmap, i32, i32)> {
    if bytes.is_empty() {
        return None;
    }
    let key = art_key(bytes);
    if let Some(hit) = ART_CACHE.with_borrow(|c| {
        c.filter(|&(k, bmp, w, h)| k == key && !bmp.is_null() && w > 0 && h > 0)
            .map(|(_, bmp, w, h)| (bmp, w, h))
    }) {
        return Some(hit);
    }
    let stream = windows::Win32::UI::Shell::SHCreateMemStream(Some(bytes))?;
    let mut bmp: *mut GpBitmap = null_mut();
    let raw = windows::core::Interface::as_raw(&stream);
    if GdipCreateBitmapFromStream(raw, &mut bmp) != 0 || bmp.is_null() {
        return None;
    }
    let (mut iw, mut ih) = (0u32, 0u32);
    if GdipGetImageWidth(bmp as *mut GpImage, &mut iw) != 0
        || GdipGetImageHeight(bmp as *mut GpImage, &mut ih) != 0
        || iw == 0
        || ih == 0
    {
        GdipDisposeImage(bmp as *mut GpImage);
        return None;
    }
    let (iw, ih) = (iw as i32, ih as i32);
    ART_CACHE.with_borrow_mut(|c| {
        if let Some((_, old, _, _)) = c.take() {
            if !old.is_null() {
                GdipDisposeImage(old as *mut GpImage);
            }
        }
        *c = Some((key, bmp, iw, ih));
    });
    Some((bmp, iw, ih))
}

pub(super) unsafe fn draw_rounded_art(dc: HDC, r: RECT, d: f32, bytes: &[u8]) -> bool {
    let Some((bmp, iw, ih)) = cached_art(bytes) else {
        return false;
    };
    let (dw, dh) = (r.right - r.left, r.bottom - r.top);
    if dw <= 0 || dh <= 0 {
        return false;
    }
    let (sx, sy, sw, sh) = cover_crop(iw, ih, dw, dh);
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return false;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
    let (x, y, w, h) = (r.left as f32, r.top as f32, dw as f32, dh as f32);
    let d = d.min(w).min(h).max(1.0);
    let mut path: *mut GpPath = null_mut();
    if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
        GdipDeleteGraphics(g);
        return false;
    }
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    GdipSetClipPath(g, path, CombineModeReplace);
    GdipDrawImageRectRectI(
        g,
        bmp as *mut GpImage,
        r.left,
        r.top,
        dw,
        dh,
        sx,
        sy,
        sw,
        sh,
        UnitPixel,
        null_mut(),
        0,
        null_mut(),
    );
    GdipResetClip(g);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twin_pill_sits_flush_left_of_minimal_pill_or_centered() {
        assert_eq!(compute_island_x_beside_pill(0, 1920, 172, None, 8, 12), 874);
        assert_eq!(compute_island_x_beside_pill(0, 1920, 172, Some((1335, 3, 420, 30)), 8, 12), 1155);
        assert_eq!(compute_island_x_beside_pill(1920, 1920, 304, Some((2100, 3, 420, 30)), 8, 12), 1932);
    }

    #[test]
    fn cover_crop_preserves_center_aspect_ratio() {
        assert_eq!(cover_crop(100, 100, 36, 36), (0, 0, 100, 100));
        assert_eq!(cover_crop(200, 100, 36, 36), (50, 0, 100, 100));
        assert_eq!(cover_crop(100, 200, 36, 36), (0, 50, 100, 100));
        assert_eq!(cover_crop(0, 0, 36, 36), (0, 0, 1, 1));
    }
}
