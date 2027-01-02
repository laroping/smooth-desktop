//! How strong the blur behind a window of glass is. Windows knows only one strength. Another one is made of more of the same: a window
//! with nothing but that blur, right below the one of glass, lets some of what is behind it through as it is, or blurs it once
//! more, and then again. In the middle there is none of these, and everything is as Windows has it.
use std::cell::RefCell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*};
use windows_sys::core::w;

/// At most so many below a window.
const MOST: usize = 3;

struct Deep {
    of: HWND,
    panes: Vec<(HWND, u8)>,
    size: (i32, i32),
    /// The part of the window that is not seen, on each side, and what it was measured for.
    edge: ([i32; 4], (i32, u32, u32)),
    moves: bool,
}
thread_local!(static ALL: RefCell<Vec<Deep>> = const { RefCell::new(vec![]) });

/// The strength that was chosen, where there is one to choose: 0 to 1.
fn strength() -> f32 {
    crate::home::look().filter(|l| l.blur == 1).map_or(0.5, |l| l.strength)
}
/// How much of each window below is seen, from the top.
pub fn panes(strength: f32) -> Vec<u8> {
    let s = strength.clamp(0.0, 1.0);
    let part = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let all: Vec<u8> = if (s - 0.5).abs() < 0.01 { vec![] } else if s < 0.5 { vec![part(s * 2.0)] } else { (0..MOST).map(|i| part((s - 0.5) * 2.0 * MOST as f32 - i as f32)).collect() };
    all.into_iter().filter(|a| *a > 0).collect()
}
/// What the window of glass does itself: nothing, if a blur below it is to be weaker than its own.
pub(crate) fn own() -> u32 { if strength() < 0.49 { 2 } else { 3 } }
/// To be known again: with another strength there is something to do.
pub(crate) fn mark() -> usize { (strength() * 100.0).round() as usize }

fn message() -> u32 {
    static M: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *M.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SmoothDepth")) })
}
/// `h` may be seen from now on, or otherwise than before. From any thread.
pub fn soon(h: HWND) { unsafe { PostMessageW(h, message(), 0, 0); } }

unsafe fn seen(h: HWND) -> bool {
    unsafe {
        if IsWindowVisible(h) == 0 || IsIconic(h) != 0 { return false; }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
        let (mut c, mut a, mut how) = (0, 255u8, 0);
        let layer = GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0;
        if layer && (GetLayeredWindowAttributes(h, &mut c, &mut a, &mut how) == 0 || how & LWA_ALPHA == 0) { a = 255; }
        cloaked == 0 && a >= 250
    }
}
unsafe fn pane() -> HWND {
    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_ERASEBKGND => 1,
            WM_NCHITTEST => HTTRANSPARENT as LRESULT,
            _ => unsafe { DefWindowProcW(h, m, w, l) },
        }
    }
    unsafe {
        let class = w!("SmoothDepth");
        let inst = GetModuleHandleW(std::ptr::null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class, ..std::mem::zeroed() });
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED, class, std::ptr::null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), inst, std::ptr::null());
        if h.is_null() { return h; }
        let (plain, none) = (1i32, -2i32);
        DwmSetWindowAttribute(h, 2, (&raw const plain).cast(), 4); // no frame
        DwmSetWindowAttribute(h, 3, (&raw const plain).cast(), 4); // it does not come and go by degrees
        DwmSetWindowAttribute(h, 34, (&raw const none).cast(), 4);
        crate::frost::blur(h, 3);
        h
    }
}
/// None of it is seen now.
pub(crate) fn hide(h: HWND) {
    ALL.with(|a| {
        let Ok(a) = a.try_borrow() else { return };
        for (p, _) in a.iter().filter(|d| d.of == h).flat_map(|d| &d.panes) { unsafe { ShowWindow(*p, SW_HIDE); } }
    });
}
/// Puts all of it where the window is.
unsafe fn follow(h: HWND) {
    unsafe {
        let want = if crate::frost::on(h) { panes(strength()) } else { vec![] };
        ALL.with(|a| {
            let Ok(mut a) = a.try_borrow_mut() else { return };
            let at = a.iter().position(|d| d.of == h);
            if want.is_empty() {
                if let Some(d) = at.map(|i| a.remove(i)) { d.panes.iter().for_each(|p| { DestroyWindow(p.0); }); }
                return;
            }
            let at = at.unwrap_or_else(|| { a.push(Deep { of: h, panes: vec![], size: (0, 0), edge: ([0; 4], (-1, 0, 0)), moves: false }); a.len() - 1 });
            let d = &mut a[at];
            if !seen(h) { return d.panes.iter().for_each(|p| { ShowWindow(p.0, SW_HIDE); }); }
            while d.panes.len() > want.len() { if let Some(p) = d.panes.pop() { DestroyWindow(p.0); } }
            while d.panes.len() < want.len() {
                let p = pane();
                if p.is_null() { return; }
                d.panes.push((p, 0));
                d.size = (0, 0);
            }
            let (mut r, mut out): (RECT, RECT) = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            let key = (IsZoomed(h), GetDpiForWindow(h), GetWindowLongW(h, GWL_STYLE) as u32 & (WS_THICKFRAME | WS_CAPTION));
            // While it moves Windows may still say where it was.
            if d.edge.1 != key || !d.moves {
                let now = if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut out).cast(), size_of::<RECT>() as u32) >= 0 { [out.left - r.left, out.top - r.top, r.right - out.right, r.bottom - out.bottom] } else { [0; 4] };
                if now.iter().all(|e| (0..=(key.1 as i32 / 4)).contains(e)) { d.edge = (now, key); }
            }
            let e = d.edge.0;
            // A hair inside of it: its corners are smooth, and those of a region are not.
            let inside = i32::from(key.0 == 0);
            let (x, y) = (r.left + e[0] + inside, r.top + e[1] + inside);
            let size = (r.right - e[2] - inside - x, r.bottom - e[3] - inside - y);
            if size.0 <= 0 || size.1 <= 0 { return; }
            let cut = d.size != size;
            d.size = size;
            let round = if key.0 != 0 || crate::style::style().square() { 0 } else { (16 * key.1 / 96) as i32 };
            let mut below = h;
            for ((p, a), want) in d.panes.iter_mut().zip(want) {
                if *a != want { SetLayeredWindowAttributes(*p, 0, want, LWA_ALPHA); *a = want; }
                if cut { SetWindowRgn(*p, CreateRoundRectRgn(0, 0, size.0 + 1, size.1 + 1, round, round), 0); }
                SetWindowPos(*p, below, x, y, size.0, size.1, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING | SWP_NOREDRAW);
                below = *p;
            }
        });
    }
}
/// What the window of glass has just been told.
pub(crate) unsafe fn heard(h: HWND, m: u32) {
    unsafe {
        match m {
            WM_ENTERSIZEMOVE | WM_EXITSIZEMOVE => {
                ALL.with(|a| if let Ok(mut a) = a.try_borrow_mut() { a.iter_mut().filter(|d| d.of == h).for_each(|d| d.moves = m == WM_ENTERSIZEMOVE) });
                follow(h);
            }
            WM_WINDOWPOSCHANGED | WM_DPICHANGED => follow(h),
            WM_NCDESTROY => ALL.with(|a| {
                let gone: Vec<Deep> = a.try_borrow_mut().map_or(vec![], |mut a| { let (gone, rest) = a.drain(..).partition(|d| d.of == h); *a = rest; gone });
                gone.iter().flat_map(|d| &d.panes).for_each(|p| { DestroyWindow(p.0); });
            }),
            _ if m == message() => follow(h),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn in_the_middle_it_is_the_blur_of_windows_and_goes_evenly_from_there() {
        assert!(panes(0.5).is_empty() && panes(0.0).is_empty());
        assert_eq!((panes(0.25), panes(1.0)), (vec![128], vec![255; MOST]));
        let all = |s: f32| panes(s).into_iter().map(u32::from).sum::<u32>();
        assert!((0..49).all(|i| all(i as f32 / 100.0) <= all((i + 1) as f32 / 100.0) || i == 48));
        assert!((51..100).all(|i| all(i as f32 / 100.0) < all((i + 1) as f32 / 100.0)));
    }
}
