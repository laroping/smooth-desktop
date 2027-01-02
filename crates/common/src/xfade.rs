//! A window that takes other colours fades over to them: a picture of how it was lies on it for a moment and dissolves.
//! There is nothing here before and after that.
#![allow(unsafe_op_in_unsafe_fn)]
use std::ptr;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::Xps::PrintWindow;
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIME: f32 = 260.0;
const SINCE: *const u16 = windows_sys::core::w!("SmoothFadeSince");
const ON_IT: *const u16 = windows_sys::core::w!("SmoothFade");

/// Where the window is divided, for `divides`: twice that, and one more if it comes together again.
const AT: *const u16 = windows_sys::core::w!("SmoothFadeAt");
const WIPE: f32 = 340.0;
/// Until a new half has something to show.
const WAITS: u64 = 50;

/// How much of the old picture is left.
fn left(ms: u64) -> f32 {
    let t = (ms as f32 / TIME).min(1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Call it before the window takes its new colours.
/// # Safety
/// `h` is a window of the calling thread, which runs a message loop.
pub unsafe fn over(h: HWND) { lay(h, None) }
/// The same where a window gets a second half, from `at` (in its client area) to its right edge, or loses it: the half is uncovered from the
/// right, or covered again, while the rest dissolves.
/// # Safety
/// As `over`.
pub unsafe fn divides(h: HWND, at: i32, comes: bool) { lay(h, Some((at, comes))) }
unsafe fn lay(h: HWND, wipe: Option<(i32, bool)>) {
    // One is on its way already: the picture on it is the right one.
    if !crate::motion::enabled() || IsWindowVisible(h) == 0 || IsIconic(h) != 0 || !GetPropW(h, ON_IT).is_null() { return; }
    let (mut all, mut seen) = (RECT::default(), RECT::default());
    GetWindowRect(h, &mut all);
    if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&mut seen as *mut RECT).cast(), size_of::<RECT>() as u32) != 0 || seen.left < all.left || seen.right > all.right { seen = all; }
    let (w, t) = (seen.right - seen.left, seen.bottom - seen.top);
    if w <= 0 || t <= 0 { return; }
    let Some(picture) = shoot(h, &all, &seen) else { return };
    const SS_BITMAP: u32 = 0xE;
    let o = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, windows_sys::core::w!("STATIC"), ptr::null(), WS_POPUP | SS_BITMAP, seen.left, seen.top, w, t, h, ptr::null_mut(), ptr::null_mut(), ptr::null());
    if o.is_null() { DeleteObject(picture); return; }
    SendMessageW(o, STM_SETIMAGE, IMAGE_BITMAP as usize, picture as isize);
    if IsZoomed(h) == 0 {
        let d = (16 * GetDpiForWindow(h).max(96) / 96) as i32;
        SetWindowRgn(o, CreateRoundRectRgn(0, 0, w + 1, t + 1, d, d), 0);
    }
    SetPropW(o, SINCE, (GetTickCount64() + if wipe.is_some() { WAITS } else { 0 } | 1) as _);
    if let Some((at, comes)) = wipe { SetPropW(o, AT, (at.max(1) as usize * 2 + usize::from(!comes)) as _); }
    SetPropW(h, ON_IT, o);
    SetLayeredWindowAttributes(o, 0, 255, LWA_ALPHA);
    ShowWindow(o, SW_SHOWNOACTIVATE);
    UpdateWindow(o);
    if SetWindowSubclass(o, Some(steps), 1, 0) == 0 { return end(o); }
    crate::frames::next(o, 1);
}
unsafe extern "system" fn steps(o: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(o, Some(steps), 1); }
    if m == WM_TIMER && w == 1 { step(o); return 0; }
    DefSubclassProc(o, m, w, l)
}

/// The part of the window that is seen, without the invisible border around it.
unsafe fn shoot(h: HWND, all: &RECT, seen: &RECT) -> Option<HBITMAP> {
    const FULL: u32 = 2; // PW_RENDERFULLCONTENT
    let screen = GetDC(ptr::null_mut());
    // What is behind glass is not in the picture a window gives of itself. In front of all others it is taken as it is seen.
    let glass = crate::frost::on(h) && GetForegroundWindow() == h;
    let make = |w: i32, t: i32| {
        // Without transparency, or the picture would be mixed with what it holds there.
        let mut i: BITMAPINFO = std::mem::zeroed();
        i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -t, biPlanes: 1, biBitCount: 24, ..std::mem::zeroed() };
        CreateDIBSection(screen, &i, DIB_RGB_COLORS, &mut ptr::null_mut(), ptr::null_mut(), 0)
    };
    let (a, b) = (CreateCompatibleDC(screen), CreateCompatibleDC(screen));
    let (w, t) = (seen.right - seen.left, seen.bottom - seen.top);
    let (whole, part) = (make(all.right - all.left, all.bottom - all.top), make(w, t));
    let mut done = false;
    if !whole.is_null() && !part.is_null() {
        let (x, y) = (SelectObject(a, whole), SelectObject(b, part));
        done = if glass { BitBlt(b, 0, 0, w, t, screen, seen.left, seen.top, SRCCOPY) != 0 } else { PrintWindow(h, a, FULL) != 0 && BitBlt(b, 0, 0, w, t, a, seen.left - all.left, seen.top - all.top, SRCCOPY) != 0 };
        SelectObject(a, x);
        SelectObject(b, y);
    }
    DeleteDC(a);
    DeleteDC(b);
    ReleaseDC(ptr::null_mut(), screen);
    if !whole.is_null() { DeleteObject(whole); }
    if !done && !part.is_null() { DeleteObject(part); }
    done.then_some(part)
}

unsafe fn step(o: HWND) {
    KillTimer(o, 1);
    let ms = GetTickCount64().saturating_sub(GetPropW(o, SINCE) as u64);
    let at = GetPropW(o, AT) as usize;
    if ms as f32 >= if at > 0 { WIPE } else { TIME } { return end(o); }
    if at > 0 {
        let (mut r, t) = (RECT::default(), ms as f32 / WIPE);
        GetClientRect(o, &mut r);
        let (from, comes) = ((at / 2) as i32, at & 1 == 0);
        let far = from + ((r.right - from) as f32 * uncovered(t, comes)).round() as i32;
        let d = (16 * GetDpiForWindow(o).max(96) / 96) as i32;
        let (all, part) = (CreateRoundRectRgn(0, 0, r.right + 1, r.bottom + 1, d, d), if comes { CreateRectRgn(0, 0, far, r.bottom) } else { CreateRectRgn(0, 0, from, r.bottom) });
        if !comes {
            let rest = CreateRectRgn(far, 0, r.right, r.bottom);
            CombineRgn(part, part, rest, RGN_OR);
            DeleteObject(rest);
        }
        CombineRgn(all, all, part, RGN_AND);
        DeleteObject(part);
        SetWindowRgn(o, all, 1);
        SetLayeredWindowAttributes(o, 0, (((1.0 - t) / 0.55).min(1.0) * 255.0) as u8, LWA_ALPHA);
    } else {
        SetLayeredWindowAttributes(o, 0, (left(ms) * 255.0) as u8, LWA_ALPHA);
    }
    crate::frames::next(o, 1);
}
/// How far from where the window is divided the old picture reaches: all of it at 1.
fn uncovered(t: f32, comes: bool) -> f32 {
    let far = 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3);
    if comes { 1.0 - far } else { far }
}
unsafe fn end(o: HWND) {
    KillTimer(o, 1);
    let h = GetWindow(o, GW_OWNER);
    if !h.is_null() { RemovePropW(h, ON_IT); }
    RemovePropW(o, SINCE);
    RemovePropW(o, AT);
    let picture = SendMessageW(o, STM_SETIMAGE, IMAGE_BITMAP as usize, 0);
    DestroyWindow(o);
    if picture != 0 { DeleteObject(picture as _); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_is_uncovered_from_the_right_and_covered_again() {
        assert_eq!((uncovered(0.0, true), uncovered(1.0, true), uncovered(0.0, false), uncovered(1.0, false)), (1.0, 0.0, 0.0, 1.0));
        assert!(uncovered(0.3, true) > uncovered(0.5, true));
    }
    #[test]
    fn it_dissolves_evenly_and_ends() {
        assert_eq!((left(0), left(TIME as u64), left(9999)), (1.0, 0.0, 0.0));
        assert!((left(130) - 0.5).abs() < 0.01);
        assert!((0..26).all(|i| left(i * 10) >= left(i * 10 + 10)));
    }
}
