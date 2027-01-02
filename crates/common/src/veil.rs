//! The bar lets the live picture of a window fly, and hides the window itself meanwhile. Windows allows that from outside only for
//! a program with no more rights than the bar has, and our task manager is often started as administrator. So our own windows do it
//! themselves when they are told to, whoever they run as.
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::{Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*};
use windows_sys::core::{PCWSTR, w};

/// A window with this does as it is told by `message`.
pub const DOES: PCWSTR = w!("SmoothVeil");
/// On a window that is hidden: what it was like, see below. The bar marks those of others with it, too.
pub const MARK: PCWSTR = w!("SmoothUnseen");
/// With `message`: be seen as much as the lowest byte says. Without it the window is as it was before.
pub const HIDE: usize = 0x100;
/// In `MARK`: it is one, over what was seen of the window.
const MARKED: usize = 0x200;
const ID: usize = 0x5356;
/// If the bar forgets about it, the window comes back by itself after this, in milliseconds.
const LONGEST: u32 = 2500;

pub fn message() -> u32 {
    static M: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *M.get_or_init(|| unsafe { RegisterWindowMessageW(w!("SmoothVeil")) })
}
/// What the bar is called, the window of it that hears about everything.
pub const BAR: PCWSTR = w!("SmoothShellHost");
/// Says to the bar that `h` is about to be minimised, and looks now as it is to look on its way: a picture of it that was taken up
/// before that has another glass in it for good. Comes back when the bar has one.
pub fn leaves(h: HWND) {
    unsafe {
        let mut bar = null_mut();
        for _ in 0..4 {
            bar = FindWindowExW(null_mut(), bar, BAR, std::ptr::null());
            if bar.is_null() { return; }
            SendMessageTimeoutW(bar, message(), 0, h as LPARAM, SMTO_ABORTIFHUNG, 120, null_mut());
        }
    }
}
/// From now on `h` can be hidden by the bar.
pub fn ready(h: HWND) {
    unsafe {
        if message() == 0 || SetWindowSubclass(h, Some(proc), ID, 0) == 0 { return; }
        ChangeWindowMessageFilterEx(h, message(), MSGFLT_ALLOW, null_mut());
        SetPropW(h, DOES, 1 as _);
    }
}
unsafe fn layer(h: HWND, on: bool) {
    unsafe {
        let old = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let new = if on { old | WS_EX_LAYERED } else { old & !WS_EX_LAYERED };
        if new != old { SetWindowLongW(h, GWL_EXSTYLE, new as i32); }
    }
}
unsafe fn over(h: HWND) {
    unsafe {
        KillTimer(h, ID);
        if GetPropW(h, MARK).is_null() { return; }
        SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        layer(h, false);
        RemovePropW(h, MARK);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match m {
            _ if m == message() => {
                if w & HIDE == 0 { over(h); return 1; }
                if GetPropW(h, MARK).is_null() {
                    // one that fades in by itself is a layer for that time
                    if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 { return 0; }
                    SetPropW(h, MARK, (MARKED | 255) as _);
                    layer(h, true);
                }
                SetLayeredWindowAttributes(h, 0, w as u8, LWA_ALPHA);
                SetTimer(h, ID, LONGEST, None);
                1
            }
            WM_TIMER if w == ID => {
                // as long as nobody could see it anyway there is no hurry
                if IsWindowVisible(h) != 0 && IsIconic(h) == 0 { over(h); }
                0
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(h, Some(proc), ID);
                for p in [DOES, MARK] { RemovePropW(h, p); }
                DefSubclassProc(h, m, w, l)
            }
            _ => DefSubclassProc(h, m, w, l),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn it_hides_when_it_is_told_to_and_is_as_before_after_that() {
        unsafe {
            let h = CreateWindowExW(0, w!("STATIC"), w!(""), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, null_mut(), null_mut(), null_mut(), null_mut());
            let layered = || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0;
            let seen = || { let (mut c, mut a, mut f) = (0, 0u8, 0); GetLayeredWindowAttributes(h, &mut c, &mut a, &mut f); a };
            ready(h);
            assert!(!GetPropW(h, DOES).is_null());
            assert_eq!(SendMessageW(h, message(), HIDE | 1, 0), 1);
            assert_eq!((layered(), seen(), GetPropW(h, MARK) as usize), (true, 1, 0x2FF));
            SendMessageW(h, message(), HIDE | 128, 0);
            assert_eq!(seen(), 128);
            assert_eq!(SendMessageW(h, message(), 0, 0), 1);
            assert!(!layered() && GetPropW(h, MARK).is_null());
            // one that is fading in is left alone
            layer(h, true);
            assert_eq!(SendMessageW(h, message(), HIDE | 1, 0), 0);
            DestroyWindow(h);
        }
    }
}
