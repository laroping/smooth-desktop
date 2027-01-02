//! What the terminal and the notepad draw with: areas with round corners, a line of text, and signs made of lines.
#![allow(clippy::missing_safety_doc)] // every `dc` is a valid one
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

pub unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    unsafe {
        SetBkColor(dc, c);
        ExtTextOutW(dc, 0, 0, ETO_OPAQUE, &r, null(), 0, null());
    }
}

/// A smooth rounded rectangle.
pub unsafe fn round(dc: HDC, r: RECT, c: u32, radius: i32) {
    unsafe {
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
            return fill(dc, r, c);
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        // From edge to edge of its pixels: otherwise it lies half a pixel beside the sign in it.
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let mut path: *mut GpPath = null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        let (wide, tall) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let d = (crate::home::rounded(wide, tall, radius as f32, GetDeviceCaps(dc, LOGPIXELSY as i32) as f32 / 96.0) * 2.0).min(wide).min(tall);
        if d < 1.0 {
            GdipDeletePath(path);
            GdipDeleteGraphics(g);
            return fill(dc, r, c);
        }
        let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        let mut brush: *mut GpSolidFill = null_mut();
        let argb = 0xFF00_0000 | (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF);
        GdipCreateSolidFill(argb, &mut brush);
        GdipFillPath(g, brush as *mut GpBrush, path);
        GdipDeleteBrush(brush as *mut GpBrush);
        GdipDeletePath(path);
        GdipDeleteGraphics(g);
    }
}

/// The light on such a rectangle that is filled already, where there is glass.
pub unsafe fn ice(dc: HDC, r: RECT, radius: i32, much: f32, scale: f32) {
    let across = crate::home::rounded((r.right - r.left) as f32, (r.bottom - r.top) as f32, radius as f32, scale) * 2.0;
    unsafe { crate::ice::shine(dc, r, across.round() as i32, much, scale) };
}

pub unsafe fn label(dc: HDC, s: &str, mut r: RECT, font: HFONT, c: u32, how: u32) {
    unsafe {
        let text: Vec<u16> = s.encode_utf16().collect();
        SelectObject(dc, font);
        SetTextColor(dc, c);
        SetBkMode(dc, TRANSPARENT as i32);
        DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut r, how | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    }
}

/// Lines through `points`, with round ends, around the middle of `r`. Signs drawn like this are in the middle to the pixel, which
/// those of a font are not.
pub unsafe fn strokes(dc: HDC, r: RECT, scale: f32, points: &[[(f32, f32); 2]], c: u32) {
    unsafe {
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
            return;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let argb = 0xFF00_0000 | (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF);
        let mut pen: *mut GpPen = null_mut();
        GdipCreatePen1(argb, 1.25 * scale, UnitPixel, &mut pen);
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        let (x, y) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
        for [a, b] in points {
            GdipDrawLine(g, pen, x + a.0 * scale, y + a.1 * scale, x + b.0 * scale, y + b.1 * scale);
        }
        GdipDeletePen(pen);
        GdipDeleteGraphics(g);
    }
}
/// As high as a tab is in every window of ours that has some.
pub fn tab_height(scale: f32) -> i32 {
    (28.0 * scale).round() as i32 | 1
}
/// How wide the button for another tab is: smaller than the tab beside it, which comes first.
pub fn plus_width(scale: f32) -> i32 {
    (22.0 * scale).round() as i32 | 1
}
/// The button for another tab, on glass: a round tile that is always there, in the middle of `cell`. The same in all of our windows.
/// `lit`: how far the pointer is on it.
pub unsafe fn plus(dc: HDC, cell: RECT, scale: f32, ground: u32, lit: f32) {
    let text = crate::style::pal().text;
    let mix = crate::style::mix;
    let side = plus_width(scale);
    let (left, top) = ((cell.left + cell.right - side) / 2, (cell.top + cell.bottom - side) / 2);
    let r = RECT { left, top, right: left + side, bottom: top + side };
    unsafe {
        round(dc, r, mix(ground, text, 0.12 + 0.07 * lit), side);
        ice(dc, r, side, 0.85 + 0.15 * lit, scale);
        strokes(dc, r, scale, &PLUS.map(|l| l.map(|p| (p.0 * 0.85, p.1 * 0.85))), mix(mix(ground, text, 0.9), text, lit));
    }
}
pub const CROSS: [[(f32, f32); 2]; 2] = [[(-3.5, -3.5), (3.5, 3.5)], [(-3.5, 3.5), (3.5, -3.5)]];
pub const PLUS: [[(f32, f32); 2]; 2] = [[(-5.0, 0.0), (5.0, 0.0)], [(0.0, -5.0), (0.0, 5.0)]];
