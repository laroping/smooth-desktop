//! The smooth edge and the shadow of a menu. Windows cuts a menu out along whole pixels, and throws a hard shadow down
//! and to the right. So the menu keeps only the pixels that are its own entirely, and a window right behind it draws
//! the rest: the edge in between, and a soft shadow, the same on every side. It is there only while the menu is.
use super::*;
use std::time::Instant;

const TICK: u32 = 15;
const COME_MS: f32 = 110.0;
const DARK: f32 = 0.11; // of black, right at the edge
fn spread() -> i32 { sc(20) }

struct Halo { menu: HWND, win: HWND, edge: [HWND; STEPS], size: (i32, i32), by: i32, shown: Option<Instant>, full: bool }
thread_local! { static HALOS: RefCell<Vec<Halo>> = const { RefCell::new(Vec::new()) }; }

/// How far the middle of pixel `x`, `y` is outside of a `w` by `h` box with corners of radius `r` (negative: inside).
pub(super) fn outside(x: i32, y: i32, w: i32, h: i32, r: f32) -> f32 {
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    let (qx, qy) = ((x as f32 + 0.5 - hw).abs() - hw + r, (y as f32 + 0.5 - hh).abs() - hh + r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}
/// Is the pixel entirely the menu's own? With glass also one that is so nearly: each belongs to one of the windows, see `corners`.
fn own(d: f32) -> bool { if chrome::glassy() { step(d) > STEPS } else { d <= -0.5 } }
/// To which of the windows a pixel belongs by how much of it is in the menu: 0 to none, more than `STEPS` to the menu itself.
fn step(d: f32) -> usize { ((0.5 - d).clamp(0.0, 1.0) * (STEPS + 1) as f32).round() as usize }

/// First pixel of row `y` that is entirely the box's own; None: not one is.
fn first(y: i32, w: i32, h: i32, r: f32) -> Option<i32> { (0..=(r.ceil() as i32).min(w / 2)).find(|x| own(outside(*x, y, w, h, r))) }

/// What is left of a `w` by `h` menu whose rim of `inset` goes. The rows begin at `pad` and stay whole: Windows fades the
/// picked one out from a copy of it, in which whatever was cut off is white.
pub(super) unsafe fn region(w: i32, h: i32, inset: i32, r: i32, pad: i32) -> HRGN {
    let (bw, bh, r) = (w - 2 * inset, h - 2 * inset, r as f32);
    let round = (r.ceil() as i32).min(bh / 2);
    let all = CreateRectRgn(inset, inset + round, w - inset, h - inset - round);
    for y in (0..round).chain(bh - round..bh) {
        let Some(x) = (if (pad..bh - pad).contains(&y) { Some(0) } else { first(y, bw, bh, r) }) else { continue };
        let row = CreateRectRgn(inset + x, inset + y, w - inset - x, inset + y + 1);
        CombineRgn(all, all, row, RGN_OR);
        DeleteObject(row);
    }
    all
}

/// The picture behind a `w` by `h` box, `by` wider on every side: premultiplied, nothing where the menu itself is.
fn picture(w: i32, h: i32, r: f32, by: i32, bg: u32, glass: bool, out: &mut [u32]) {
    let full = w + 2 * by;
    let (br, bgn, bb) = ((bg & 255) as f32, (bg >> 8 & 255) as f32, (bg >> 16 & 255) as f32);
    for (i, p) in out.iter_mut().enumerate() {
        let (x, y) = (i as i32 % full - by, i as i32 / full - by);
        let d = outside(x, y, w, h, r);
        *p = if own(d) { 0 } else {
            let edge = (0.5 - d).clamp(0.0, 1.0);
            let t = (1.0 - d.max(0.0) / by as f32).max(0.0);
            let a = edge + DARK * t * t * t * (1.0 - edge);
            // The edge of a menu of glass is glass too, see `corners`. Only the shadow is missing.
            let (edge, a) = if glass { (0.0, DARK * 0.8 * t * t * t * (1.0 - edge)) } else { (edge, a) };
            let c = |v: f32| (v * edge).round() as u32;
            ((a * 255.0).round() as u32) << 24 | c(br) << 16 | c(bgn) << 8 | c(bb)
        };
    }
}

/// In how many steps a corner fades out.
const STEPS: usize = 5;
/// Windows cuts glass out along whole pixels only. The pixels of the corners that are only partly in the menu belong to
/// further windows of the same glass, each as thin as its pixels are far in.
unsafe fn corners(w: i32, h: i32, inset: i32, r: i32) -> [HWND; STEPS] {
    let (bw, bh) = (w - 2 * inset, h - 2 * inset);
    std::array::from_fn(|i| {
        let all = CreateRectRgn(0, 0, 0, 0);
        for y in (0..=r).chain(bh - r - 1..bh) {
            for x in (0..=r).chain(bw - r - 1..bw) {
                let d = outside(x, y, bw, bh, r as f32);
                if step(d) != i + 1 { continue; }
                let one = CreateRectRgn(inset + x, inset + y, inset + x + 1, inset + y + 1);
                CombineRgn(all, all, one, RGN_OR);
                DeleteObject(one);
            }
        }
        let win = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, crate::w("SmoothHalo").as_ptr(), ptr::null(),
            WS_POPUP, 0, 0, w, h, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null());
        if win.is_null() { DeleteObject(all); return win; }
        let (off, none) = (1i32, -2i32); // no frame and no line from Windows
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(win, 2, (&raw const off).cast(), 4);
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(win, 34, (&raw const none).cast(), 4);
        SetLayeredWindowAttributes(win, 0, ((i + 1) * 255 / (STEPS + 1)) as u8, LWA_ALPHA);
        SetWindowRgn(win, all, 0);
        winrust_common::style::set_glass(win, chrome::tint(), Some(winrust_common::frost::tinted(chrome::DENSE)));
        win
    })
}

/// Menus of this process no longer get the shadow of Windows.
pub(super) unsafe fn no_system_shadow() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let class = crate::w("#32768");
        let h = CreateWindowExW(0, class.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null());
        if h.is_null() { return; }
        SetClassLongPtrW(h, GCL_STYLE, (GetClassLongPtrW(h, GCL_STYLE) & !(CS_DROPSHADOW as usize)) as isize);
        DestroyWindow(h);
    });
}

/// Sees to it that the menu `menu`, of which `region` is left, has its edge.
pub(super) unsafe fn behind(menu: HWND, w: i32, h: i32, inset: i32, r: i32) {
    let old = HALOS.with_borrow_mut(|v| match v.iter().position(|x| x.menu == menu) {
        Some(i) if v[i].size == (w, h) => Err(()),
        Some(i) => { let old = v.swap_remove(i); old.edge.iter().for_each(|e| _ = DestroyWindow(*e)); Ok(Some(old.win)) }
        None => Ok(None),
    });
    let Ok(old) = old else { return };
    if let Some(old) = old { DestroyWindow(old); }
    let (by, class) = (spread(), crate::w("SmoothHalo"));
    static CLASS: std::sync::Once = std::sync::Once::new();
    CLASS.call_once(|| {
        let c = WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class.as_ptr(), ..std::mem::zeroed() };
        RegisterClassW(&c);
    });
    let win = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, class.as_ptr(), ptr::null(),
        WS_POPUP, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null());
    if win.is_null() { return; }
    let (bw, bh) = (w - 2 * inset, h - 2 * inset);
    let size = SIZE { cx: bw + 2 * by, cy: bh + 2 * by };
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
    let dc = CreateCompatibleDC(ptr::null_mut());
    let mut bits = ptr::null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    if !bmp.is_null() {
        picture(bw, bh, r as f32, by, pal().bg, chrome::glassy(), std::slice::from_raw_parts_mut(bits.cast(), (size.cx * size.cy) as usize));
        let old = SelectObject(dc, bmp);
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 0, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(win, ptr::null_mut(), &POINT { x: 0, y: 0 }, &size, dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA);
        SelectObject(dc, old);
        DeleteObject(bmp);
    }
    DeleteDC(dc);
    HALOS.with_borrow_mut(|v| v.push(Halo { menu, win, edge: if chrome::glassy() && r > 0 { corners(w, h, inset, r) } else { [ptr::null_mut(); STEPS] }, size: (w, h), by: by - inset, shown: None, full: false }));
    SetTimer(win, 1, TICK, None);
}

/// Follows the menu: there with it, gone with it, right behind it.
unsafe fn follow(win: HWND) {
    let Some((menu, by, shown, full, edge)) = HALOS.with_borrow(|v| v.iter().find(|h| h.win == win).map(|h| (h.menu, h.by, h.shown, h.full, h.edge))) else { return };
    if IsWindowVisible(menu) == 0 {
        if shown.is_some() {
            ShowWindow(win, SW_HIDE);
            edge.iter().for_each(|e| _ = ShowWindow(*e, SW_HIDE));
            HALOS.with_borrow_mut(|v| if let Some(h) = v.iter_mut().find(|h| h.win == win) { (h.shown, h.full) = (None, false) });
        }
        return;
    }
    let mut r = RECT::default();
    GetWindowRect(menu, &mut r);
    let mut at = RECT::default();
    GetWindowRect(win, &mut at);
    if shown.is_none() || (at.left, at.top) != (r.left - by, r.top - by) {
        SetWindowPos(win, menu, r.left - by, r.top - by, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        for e in edge.iter().filter(|e| !e.is_null()) { SetWindowPos(*e, menu, r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
    }
    if full { return; }
    let since = shown.unwrap_or_else(Instant::now);
    let t = if winrust_common::motion::enabled() { (since.elapsed().as_secs_f32() * 1000.0 / COME_MS).min(1.0) } else { 1.0 };
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (t * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(win, ptr::null_mut(), ptr::null(), ptr::null(), ptr::null_mut(), ptr::null(), 0, &blend, ULW_ALPHA);
    HALOS.with_borrow_mut(|v| if let Some(h) = v.iter_mut().find(|h| h.win == win) { (h.shown, h.full) = (Some(since), t >= 1.0) });
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_TIMER => { follow(h); 0 }
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// The menu is closed, before anything is done about what was picked.
pub(crate) fn over() {
    for h in HALOS.with_borrow_mut(std::mem::take) { unsafe { DestroyWindow(h.win); h.edge.iter().for_each(|e| _ = DestroyWindow(*e)); } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_pixel_of_a_corner_has_one_window() {
        for i in 0..=400 {
            let d = i as f32 / 200.0 - 1.0;
            let (part, step) = ((0.5 - d).clamp(0.0, 1.0), step(d));
            // what is shown is never more than half a step beside what it should be
            let shown = step.min(STEPS + 1) as f32 / (STEPS + 1) as f32;
            assert!((shown - part).abs() <= 0.5 / (STEPS + 1) as f32 + 1e-4, "{d}: {part} {shown}");
        }
    }

    #[test]
    fn the_menu_and_what_is_behind_it_meet_without_a_gap() {
        let (w, h, r, by) = (60, 40, 8.0, 20);
        let mut p = vec![0u32; ((w + 2 * by) * (h + 2 * by)) as usize];
        picture(w, h, r, by, 0x00181818, false, &mut p);
        let at = |x: i32, y: i32| p[((y + by) * (w + 2 * by) + x + by) as usize];
        for y in 0..h {
            let x = first(y, w, h, r).unwrap_or(w / 2);
            for i in 0..w { assert_eq!(at(i, y) == 0, i >= x && i < w - x, "{i} {y}"); }
        }
        let a = |x, y| at(x, y) >> 24;
        assert!(a(-1, 20) > 15 && a(-10, 20) > 0 && a(-10, 20) < a(-1, 20) && a(-20, 20) == 0);
        // the same on every side
        assert_eq!([a(-5, 20), a(w + 4, 20)], [a(30, -5); 2]);
        assert_eq!(a(30, h + 4), a(30, -5));
    }
}
