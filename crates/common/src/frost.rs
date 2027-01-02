//! Acrylic behind a window of ours. DWM shows its blur wherever a pixel's alpha says so.
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DwmEnableBlurBehindWindow, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::{Controls::MARGINS, Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*};

/// How much of a background colour stays over the blur, of 255.
const KEPT: u8 = 138;
/// The same of a list of files: names are to be read.
const LIST: u8 = 190;
/// The tint of the bar from which these are meant. Darker glass there is darker here, and clearer glass clearer.
const USUAL: f32 = 0.62;

/// `kept` of 255 as the tint of the bar wants it.
pub fn tinted(kept: u8) -> u8 {
    by(kept, crate::home::look().map_or(USUAL, |l| l.tint))
}
fn by(kept: u8, tint: f32) -> u8 {
    let more = if tint > USUAL { 1.0 - 0.95 * ((tint - USUAL) / (0.95 - USUAL)).min(1.0) } else { 1.0 + 0.35 * ((USUAL - tint) / (USUAL - 0.3)).min(1.0) };
    (255.0 - (255.0 - f32::from(kept)) * more).round() as u8
}
/// How much of their background colours the bars of the file manager keep over the blur, of 255.
pub fn bars() -> u32 { tinted(KEPT).into() }
/// The same of a list of files.
pub fn list() -> u8 { tinted(LIST) }
const MARK: [u16; 12] = [b'S' as u16, b'm' as u16, b'o' as u16, b'o' as u16, b't' as u16, b'h' as u16, b'F' as u16, b'r' as u16, b'o' as u16, b's' as u16, b't' as u16, 0];

/// Glass belongs to a window of its own. What lies in it, also of another process, shows that one's.
fn root(h: HWND) -> HWND { unsafe { GetAncestor(h, GA_ROOT) } }

/// Whether the window of `h` has glass now.
pub fn on(h: HWND) -> bool { unsafe { !GetPropW(root(h), MARK.as_ptr()).is_null() } }

/// Gives all of `h` glass: wherever a pixel says so with its alpha. Does nothing unless that was chosen, for a window inside
/// of another, or before Windows 11 22H2, which has no such backdrop.
///
/// Extending the frame into the window gives glass too, but then Windows paints a title bar with buttons of its own there,
/// under ours and a pixel beside them. An empty region for its old blur only makes it look at the alpha.
pub fn frame(h: HWND) {
    let (wanted, was) = (crate::home::look().is_some_and(|l| l.clear), on(h));
    if wanted == was || root(h) != h { return; }
    unsafe {
        let glass = tell(h, wanted);
        if glass { SetPropW(h, MARK.as_ptr(), 1 as _); } else { RemovePropW(h, MARK.as_ptr()); }
        if glass != was {
            let none = if glass { -2i32 } else { -1 }; // no line around it, or that of Windows
            DwmSetWindowAttribute(h, 34, (&raw const none).cast(), 4);
            // The glass reaches the edges now, or not any more, see `caption`. Whoever is laying out the window does so once more.
            SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            PostMessageW(h, WM_SIZE, if IsZoomed(h) != 0 { SIZE_MAXIMIZED } else { SIZE_RESTORED } as usize, ((r.bottom as isize) << 16) | (r.right as isize & 0xFFFF));
        }
        // in the half beside this folder, too
        if glass != was { RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN); }
    }
}

/// Tells Windows whether there is to be glass behind `h`. False: there is none.
unsafe fn tell(h: HWND, wanted: bool) -> bool {
    unsafe {
        let kind: i32 = if wanted { 3 } else { 1 }; // acrylic, or none
        let done = DwmSetWindowAttribute(h, 38, &kind as *const _ as _, 4) >= 0;
        let empty = CreateRectRgn(0, 0, -1, -1);
        let how = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: i32::from(wanted && done), hRgnBlur: empty, fTransitionOnMaximized: 0 };
        let glass = DwmEnableBlurBehindWindow(h, &how) >= 0 && wanted && done;
        DeleteObject(empty as _);
        glass
    }
}
/// Once more, for a window that has glass: Windows can lose it, when a window stops being a layer or the screens change, and
/// does not say so. What lies on it would then be seen on black.
pub fn again(h: HWND) {
    if on(h) && root(h) == h { unsafe { tell(h, true); } }
}

/// How much of its ground a small window asking something keeps: its title bar, which Windows paints, is nothing but glass.
pub const ASKS: u32 = 0;

/// Glass for a small window that keeps the title bar of Windows: that one, too, and all of it the same. Paint it with
/// `retouch` and `ASKS`. Call it before the window is shown.
pub fn ask(h: HWND) {
    if !crate::home::look().is_some_and(|l| l.clear) || root(h) != h { return; }
    unsafe {
        let set = |what: u32, to: i32| DwmSetWindowAttribute(h, what, (&raw const to).cast(), 4) >= 0;
        if !set(38, 3) { return; }
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        if DwmExtendFrameIntoClientArea(h, &all) < 0 { set(38, 1); return; }
        set(35, -1); // no colour of its own for the title bar
        set(34, -2); // and no line around it
        SetPropW(h, MARK.as_ptr(), 1 as _);
        SetWindowSubclass(h, Some(asking), 0x5346, 0);
        // The fields in it are layers, and what is under them is painted by the window.
        SetWindowLongW(h, GWL_STYLE, (GetWindowLongW(h, GWL_STYLE) as u32 & !WS_CLIPCHILDREN) as i32);
    }
}
unsafe extern "system" fn asking(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match m {
            WM_NCDESTROY => { RemoveWindowSubclass(h, Some(asking), 0x5346); RemovePropW(h, MARK.as_ptr()); DefSubclassProc(h, m, w, l) }
            WM_NCACTIVATE => DefSubclassProc(h, m, 1, l), // the glass stays when another window is in front
            _ => DefSubclassProc(h, m, w, l),
        }
    }
}

/// A window of Windows inside of one with glass paints nothing but solid pixels without an alpha. As a layer it lies over the
/// glass with `kept` of 255, and what has the colour `gone` is not there at all.
pub fn sheer(child: HWND, glass: bool, kept: u8, gone: Option<u32>) {
    unsafe {
        let ex = GetWindowLongW(child, GWL_EXSTYLE) as u32;
        if (ex & WS_EX_LAYERED != 0) != glass {
            SetWindowLongW(child, GWL_EXSTYLE, if glass { ex | WS_EX_LAYERED } else { ex & !WS_EX_LAYERED } as i32);
            RedrawWindow(child, null(), null_mut(), RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
        }
        if !glass { return; }
        // Said once more, the same makes the window vanish for a frame.
        let to = (gone.unwrap_or(0), kept, LWA_ALPHA | if gone.is_some() { LWA_COLORKEY } else { 0 });
        let mut is = (0, 0, 0);
        if GetLayeredWindowAttributes(child, &mut is.0, &mut is.1, &mut is.2) == 0 || is != to { SetLayeredWindowAttributes(child, to.0, to.1, to.2); }
    }
}
/// Takes away what lies under such a layer: only the glass is to be seen through it. `r` is in the client area of `h`.
pub fn clear(h: HWND, r: RECT) {
    unsafe {
        let dc = GetDCEx(h, null_mut(), DCX_CACHE); // not without its children, as usually
        PatBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, BLACKNESS);
        ReleaseDC(h, dc);
    }
}

const KEPT_MARK: [u16; 11] = [b'S' as u16, b'm' as u16, b'o' as u16, b'o' as u16, b't' as u16, b'h' as u16, b'K' as u16, b'e' as u16, b'p' as u16, b't' as u16, 0];

/// How much of its background colours `h` keeps over the blur, of 255.
pub fn kept(h: HWND) -> u32 {
    match unsafe { GetPropW(h, KEPT_MARK.as_ptr()) } as usize {
        0 => bars(),
        n => tinted(n.min(255) as u8).into(),
    }
}

/// A window that is read for long wants less of what is behind it.
pub fn set_kept(h: HWND, kept: u8) {
    unsafe { SetPropW(h, KEPT_MARK.as_ptr(), usize::from(kept) as _) };
}

/// Lets what is behind through where pixels have one of the `through` colours (COLORREF), as premultiplied BGRA. The further a
/// pixel is from them, the more solid it is: text has no fringes that way, and what is marked lies on the glass as a tint.
/// GDI leaves alpha at zero, so every pixel has to be set.
pub fn alpha(pixels: &mut [u32], through: &[u32], kept: u32) {
    /// Colours this far apart have nothing to do with each other: about as far as a text is from its ground. Nearer, and the
    /// edges of letters would be solid while they are still dark, which is seen as a rough seam around them.
    const FAR: u32 = 200;
    let bgra = |c: u32| (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF);
    let part = |c: u32, s: u32| c >> s & 0xFF;
    let apart = |a: u32, b: u32| [16, 8, 0].into_iter().map(|s| part(a, s).abs_diff(part(b, s))).max().unwrap_or(0);
    let one = |rgb: u32| {
        let (near, far) = through.iter().map(|&c| (bgra(c), apart(bgra(c), rgb))).min_by_key(|c| c.1).unwrap_or((0, FAR));
        // how much is missing for a solid pixel, of 255
        let open = (255 - kept.min(255)) * FAR.saturating_sub(far) / FAR;
        let a = 255 - open;
        let mixed = |s: u32| part(rgb, s).saturating_sub(part(near, s) * open / 255).min(a) << s;
        a << 24 | mixed(16) | mixed(8) | mixed(0)
    };
    // whole areas have one colour
    let mut last = (0, one(0));
    for p in pixels {
        let rgb = *p & 0x00FF_FFFF;
        if rgb != last.0 { last = (rgb, one(rgb)); }
        *p = last.1;
    }
}

/// `alpha` for what is already drawn in `r` of `dc`, a window with glass.
///
/// # Safety
/// `dc` is a valid DC.
pub unsafe fn retouch(dc: HDC, r: RECT, through: &[u32], kept: u32) {
    let (w, tall) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || tall <= 0 { return; }
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let mem = CreateCompatibleDC(dc);
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() {
            let old = SelectObject(mem, bmp as HGDIOBJ);
            BitBlt(mem, 0, 0, w, tall, dc, r.left, r.top, SRCCOPY);
            GdiFlush();
            alpha(std::slice::from_raw_parts_mut(bits as *mut u32, (w * tall) as usize), through, kept);
            BitBlt(dc, r.left, r.top, w, tall, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp as HGDIOBJ);
        }
        DeleteDC(mem);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_ground_is_see_through_and_text_is_not() {
        let ground = 0x0030_2010; // as COLORREF
        let mut p = [0x0010_2030, 0x00FF_FFFF, 0x0018_2838, 0x0000_0000];
        alpha(&mut p, &[ground], 176);
        assert_eq!(p[0] >> 24, 176);
        assert_eq!(p[1], 0xFFFF_FFFF);
        let tint = p[2] >> 24;
        assert!(tint > 176 && tint < 255, "a tint lies on the glass: {tint}");
        // premultiplied: no channel is above the alpha
        for v in p { assert!([16, 8, 0].iter().all(|s| (v >> s & 255) <= v >> 24), "{v:x}"); }
    }
    #[test]
    fn the_tint_makes_it_clearer_or_darker() {
        for kept in [KEPT, LIST, 234] {
            assert_eq!(by(kept, USUAL), kept);
            let all: Vec<u8> = [0.3, 0.45, 0.62, 0.8, 0.95].map(|t| by(kept, t)).into();
            assert!(all.windows(2).all(|w| w[0] < w[1]), "{all:?}");
            assert!(all[4] >= 249 && all[0] > kept / 2, "{all:?}");
        }
    }
    #[test]
    fn white_ground_does_not_overflow() {
        let mut p = [0x00FA_FAFC, 0x00FF_FFFF, 0x0016_161A];
        alpha(&mut p, &[0x00FC_FAFA], 176);
        for v in p { assert!([16, 8, 0].iter().all(|s| (v >> s & 255) <= v >> 24), "{v:x}"); }
        assert_eq!(p[2], 0xFF16_161A);
    }
}
