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
/// With `message`: be gone until you are minimised.
pub const LEAVE: usize = 0x400;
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
/// On a window of which a picture is already on its way, until it is minimised itself.
const GONE: PCWSTR = w!("SmoothGone");
/// Two bars with different data are different programs, and so are the windows of each.
pub fn mark_of(apps: &std::path::Path) -> usize {
    let of = |h: u32, b: &u8| (h ^ u32::from(b.to_ascii_lowercase())).wrapping_mul(0x0100_0193);
    (apps.as_os_str().as_encoded_bytes().iter().fold(0x811C_9DC5, of) & 0x3FFF_FFFF | 1) as usize
}
/// Says to the bar that `h` is about to be minimised. If that has sent a picture of it on its way, the window is not seen any more.
pub fn leaves(h: HWND) {
    unsafe {
        let (mut bar, mine) = (null_mut(), GetPropW(h, DOES) as usize);
        for _ in 0..4 {
            bar = FindWindowExW(null_mut(), bar, BAR, std::ptr::null());
            if bar.is_null() { return; }
            let mut flies = 0;
            SendMessageTimeoutW(bar, message(), mine, h as LPARAM, SMTO_ABORTIFHUNG, 120, &mut flies);
            // it has told us by now
            if flies != 0 { return; }
        }
    }
}
unsafe fn gone(h: HWND) -> bool {
    unsafe {
        if layer(h).is_none() { SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_LAYERED as i32); }
        SetPropW(h, GONE, 1 as _);
        SetLayeredWindowAttributes(h, 0, 1, LWA_ALPHA);
        crate::frost::rests(h, false);
        SetTimer(h, ID, 400, None);
        true
    }
}
/// It is minimised, or stays after all: what hid it is not needed any more.
unsafe fn small(h: HWND) {
    unsafe {
        if !RemovePropW(h, GONE).is_null() && GetPropW(h, MARK).is_null() {
            KillTimer(h, ID);
            crate::frost::rests(h, true);
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        }
    }
}
/// From now on `h` can be hidden by the bar.
pub fn ready(h: HWND) {
    unsafe {
        // One inside of another window does not fly, and as a layer of its own it would lose the glass of that.
        if GetAncestor(h, GA_ROOT) != h { return; }
        if message() == 0 || SetWindowSubclass(h, Some(proc), ID, 0) == 0 { return; }
        ChangeWindowMessageFilterEx(h, message(), MSGFLT_ALLOW, null_mut());
        SetPropW(h, DOES, crate::home::dir().map_or(1, |d| mark_of(d.as_ref())) as _);
        // From the beginning, for a window on glass: to become one that can be transparent makes Windows throw away all that is painted,
        // and the lists in it would be gone for an image of the screen.
        if crate::frost::on(h) && layer(h).is_none() && crate::home::look().is_some_and(|l| l.flies) {
            SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_LAYERED as i32);
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        }
    }
}
/// Whether the bar has hidden this window, or is about to, and will say when that is over.
pub(crate) fn flies(h: HWND) -> bool { unsafe { !GetPropW(h, MARK).is_null() && !GetPropW(h, DOES).is_null() } }
/// The bar hides a new window of any program, and it may have done so before this one could be told: its picture flies with a blur of its
/// own, so that of the window has to go until it is there. Both together are darker than either, and the end of the way was a jump.
pub(crate) fn hidden_before(h: HWND) {
    unsafe {
        if flies(h) { crate::frost::rests(h, false); }
    }
}
/// Is it a layer already, and how much of it is seen then?
unsafe fn layer(h: HWND) -> Option<u8> {
    unsafe {
        let (mut c, mut a, mut how) = (0, 0u8, 0);
        (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0).then(|| if GetLayeredWindowAttributes(h, &mut c, &mut a, &mut how) != 0 && how == LWA_ALPHA { a } else { 0 })
    }
}
unsafe fn over(h: HWND) {
    unsafe {
        KillTimer(h, ID);
        if GetPropW(h, MARK).is_null() { return; }
        // It stays a window that can be transparent, and is not, see `ready`.
        crate::frost::rests(h, true);
        SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        RemovePropW(h, MARK);
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match m {
            _ if m == message() => {
                if w & LEAVE != 0 { return gone(h).into(); }
                if w & HIDE == 0 { over(h); return 1; }
                if GetPropW(h, MARK).is_null() {
                    // one that fades in by itself is a layer for that time
                    let was = layer(h);
                    if was.is_some_and(|a| a != 255) && GetPropW(h, GONE).is_null() { return 0; }
                    SetPropW(h, MARK, (MARKED | 255) as _);
                    if was.is_none() {
                        SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_LAYERED as i32);
                    }
                }
                SetLayeredWindowAttributes(h, 0, w as u8, LWA_ALPHA);
                if w as u8 == 1 { crate::frost::rests(h, false); }
                SetTimer(h, ID, LONGEST, None);
                1
            }
            WM_SIZE if w as u32 == SIZE_MINIMIZED => {
                small(h);
                DefSubclassProc(h, m, w, l)
            }
            WM_TIMER if w == ID => {
                small(h);
                // as long as nobody could see it anyway there is no hurry
                if IsWindowVisible(h) != 0 && IsIconic(h) == 0 { over(h); }
                0
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(h, Some(proc), ID);
                for p in [DOES, MARK, GONE] { RemovePropW(h, p); }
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
            let seen = || { let (mut c, mut a, mut f) = (0, 0u8, 0); GetLayeredWindowAttributes(h, &mut c, &mut a, &mut f); a };
            ready(h);
            assert!(!GetPropW(h, DOES).is_null());
            assert_eq!(SendMessageW(h, message(), HIDE | 1, 0), 1);
            assert_eq!((layer(h), seen(), GetPropW(h, MARK) as usize), (Some(1), 1, 0x2FF));
            SendMessageW(h, message(), HIDE | 128, 0);
            assert_eq!(seen(), 128);
            assert_eq!(SendMessageW(h, message(), 0, 0), 1);
            assert!(layer(h) == Some(255) && GetPropW(h, MARK).is_null());
            // and once more
            assert_eq!((SendMessageW(h, message(), HIDE | 1, 0), seen()), (1, 1));
            SendMessageW(h, message(), 0, 0);
            // one that is fading in is left alone
            SetLayeredWindowAttributes(h, 0, 90, LWA_ALPHA);
            assert_eq!(SendMessageW(h, message(), HIDE | 1, 0), 0);
            DestroyWindow(h);
        }
    }
}
