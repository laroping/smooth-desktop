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

const WIPE: f32 = 420.0;
/// How wide the edge of the old picture is while it goes, in units of the interface: it has none that one could see.
const SOFT: f32 = 200.0;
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
/// The same where a window gets a second half, or loses it: what is new comes over it from the right, or goes back there.
/// # Safety
/// As `over`.
pub unsafe fn divides(h: HWND, comes: bool) { lay(h, Some(comes)) }
unsafe fn lay(h: HWND, wipe: Option<bool>) {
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
    if let Some(comes) = wipe {
        let Some(new) = Wipe::new(picture, w, t, comes, SOFT * GetDpiForWindow(h).max(96) as f32 / 96.0) else { DestroyWindow(o); return };
        new.show(o, 0.0);
        WIPES.with_borrow_mut(|all| all.push((o as isize, new)));
    } else {
        SendMessageW(o, STM_SETIMAGE, IMAGE_BITMAP as usize, picture as isize);
    }
    if IsZoomed(h) == 0 {
        let d = (16 * GetDpiForWindow(h).max(96) / 96) as i32;
        SetWindowRgn(o, CreateRoundRectRgn(0, 0, w + 1, t + 1, d, d), 0);
    }
    SetPropW(o, SINCE, (GetTickCount64() + if wipe.is_some() { WAITS } else { 0 } | 1) as _);
    SetPropW(h, ON_IT, o);
    if wipe.is_none() { SetLayeredWindowAttributes(o, 0, 255, LWA_ALPHA); }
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

/// Nothing lies on the window, as far as some points of it tell.
unsafe fn uncovered(h: HWND, r: &RECT) -> bool {
    let (w, t) = (r.right - r.left, r.bottom - r.top);
    (0..25).all(|i| {
        let at = POINT { x: r.left + w * (2 * (i % 5) + 1) / 10, y: r.top + t * (2 * (i / 5) + 1) / 10 };
        GetAncestor(WindowFromPoint(at), GA_ROOT) == h && !MonitorFromPoint(at, MONITOR_DEFAULTTONULL).is_null()
    })
}
/// The part of the window that is seen, without the invisible border around it.
unsafe fn shoot(h: HWND, all: &RECT, seen: &RECT) -> Option<HBITMAP> {
    const FULL: u32 = 2; // PW_RENDERFULLCONTENT
    let screen = GetDC(ptr::null_mut());
    // What is behind glass is not in the picture a window gives of itself. In front of all others it is taken as it is seen.
    let on_glass = crate::frost::on(h);
    let glass = on_glass && (GetForegroundWindow() == h || uncovered(h, seen));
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
        // Of one on glass Windows at times gives a picture with nothing on it: then there is no fading, and no black either.
        let nothing = |at: i32| GetPixel(b, w * (at % 9 + 1) / 10, t * (at / 9 + 1) / 10) == 0;
        if done && on_glass && !glass && (0..81).all(nothing) { done = false; }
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
    let wipe = WIPES.with_borrow(|all| all.iter().find(|w| w.0 == o as isize).map(|(_, w)| {
        let t = ms as f32 / WIPE;
        if t < 1.0 { w.show(o, t); }
        t < 1.0
    }));
    if !wipe.unwrap_or((ms as f32) < TIME) { return end(o); }
    if wipe.is_none() { SetLayeredWindowAttributes(o, 0, (left(ms) * 255.0) as u8, LWA_ALPHA); }
    crate::frames::next(o, 1);
}

thread_local!(static WIPES: std::cell::RefCell<Vec<(isize, Wipe)>> = const { std::cell::RefCell::new(vec![]) });
/// The old picture of a window that gets a second half, or loses it, and what is left of it in this moment.
struct Wipe { old: Vec<u32>, size: (i32, i32), comes: bool, soft: f32, dc: HDC, bmp: HBITMAP, was: HGDIOBJ, bits: *mut u32 }
impl Wipe {
    /// It takes `picture`.
    unsafe fn new(picture: HBITMAP, w: i32, h: i32, comes: bool, soft: f32) -> Option<Self> {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut old = vec![0u32; (w * h) as usize];
        let (dc, mut bits) = (CreateCompatibleDC(ptr::null_mut()), ptr::null_mut());
        let read = GetDIBits(dc, picture, 0, h as u32, old.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) == h;
        DeleteObject(picture);
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if !read || bmp.is_null() {
            if !bmp.is_null() { DeleteObject(bmp); }
            DeleteDC(dc);
            return None;
        }
        let was = SelectObject(dc, bmp);
        Some(Wipe { old, size: (w, h), comes, soft, dc, bmp, was, bits: bits.cast() })
    }
    unsafe fn show(&self, o: HWND, t: f32) {
        let (w, h) = self.size;
        let kept: Vec<u32> = (0..w).map(|x| (stays(x, w, self.soft, t, self.comes) * 256.0).round() as u32).collect();
        GdiFlush();
        let out = std::slice::from_raw_parts_mut(self.bits, self.old.len());
        for (to, from) in out.chunks_exact_mut(w as usize).zip(self.old.chunks_exact(w as usize)) {
            for ((to, from), k) in to.iter_mut().zip(from).zip(&kept) {
                let (two, one) = ((from & 0x00FF_00FF) * k >> 8 & 0x00FF_00FF, (from >> 8 & 0xFF) * k & 0xFF00);
                *to = (255 * k >> 8) << 24 | two | one;
            }
        }
        let (size, from) = (SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(o, ptr::null_mut(), ptr::null(), &size, self.dc, &from, 0, &blend, ULW_ALPHA);
    }
}
impl Drop for Wipe {
    fn drop(&mut self) { unsafe { SelectObject(self.dc, self.was); DeleteObject(self.bmp); DeleteDC(self.dc); } }
}
/// How much of the old picture is left in the column `x` of `w`. What is new comes over the whole window from the right, like a light that
/// moves over it, and goes the way it came: so nowhere but in that light two texts lie on each other.
fn stays(x: i32, w: i32, soft: f32, t: f32, comes: bool) -> f32 {
    let smooth = |v: f32| { let v = v.clamp(0.0, 1.0); v * v * (3.0 - 2.0 * v) };
    // off gently, and long in coming to rest
    let t = 1.0 - (1.0 - smooth(t)).powf(1.5);
    let (x, far) = (x as f32, w as f32 + soft);
    if comes { smooth((far * (1.0 - t) - x) / soft) } else { smooth((x + soft - far * t) / soft) }
}
unsafe fn end(o: HWND) {
    KillTimer(o, 1);
    let h = GetWindow(o, GW_OWNER);
    if !h.is_null() { RemovePropW(h, ON_IT); }
    RemovePropW(o, SINCE);
    WIPES.with_borrow_mut(|all| all.retain(|w| w.0 != o as isize));
    let picture = SendMessageW(o, STM_SETIMAGE, IMAGE_BITMAP as usize, 0);
    DestroyWindow(o);
    if picture != 0 { DeleteObject(picture as _); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_half_comes_from_the_right_without_an_edge_and_goes_there_again() {
        for comes in [true, false] {
            let at = |x, t| stays(x, 1000, 200.0, t, comes);
            for x in [0, 499, 500, 999] { assert_eq!((at(x, 0.0), at(x, 1.0)), (1.0, 0.0), "{x} {comes}"); }
            assert!((0..998).all(|x| (at(x, 0.5) - at(x + 1, 0.5)).abs() < 0.02), "no edge");
            assert!((0..50).all(|i| (0..1000).step_by(50).all(|x| at(x, i as f32 / 50.0) >= at(x, (i + 1) as f32 / 50.0))));
            assert!(at(960, 0.4) < at(40, 0.4) || !comes);
            assert!(at(960, 0.4) > at(40, 0.4) || comes);
        }
    }
    #[test]
    fn it_dissolves_evenly_and_ends() {
        assert_eq!((left(0), left(TIME as u64), left(9999)), (1.0, 0.0, 0.0));
        assert!((left(130) - 0.5).abs() < 0.01);
        assert!((0..26).all(|i| left(i * 10) >= left(i * 10 + 10)));
    }
}
