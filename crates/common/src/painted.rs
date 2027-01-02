//! How a window of ours comes onto the screen: with all that is in it, and with its glass, from the first image on.
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmFlush, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ALL: u32 = RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW;

/// Shows a new window with `show`, but on screen only once it is painted: Windows puts a window up at once, and until its
/// first WM_PAINT what it had at its first size is plain white (#2552). Painting right after `show` is still too late now and
/// then; a cloaked window counts as visible, so it can paint before anyone sees it. Of its opening animation Windows then only
/// shows how the window grows, so that it comes out of nothing is up to us. `then`: what is left to do before it is seen.
pub fn show(h: HWND, show: impl FnOnce(), then: impl FnOnce()) {
    unsafe {
        let cloak = |on: i32| { DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, (&raw const on).cast(), 4); };
        cloak(1);
        show();
        RedrawWindow(h, null(), null_mut(), ALL);
        then();
        let fades = animates() && SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_LAYERED as i32) >= 0 && SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA) != 0;
        // The layers in it have not painted anything that is still there, see `layers`. So they do that before anybody
        // sees the window. One that the bar hides is not seen anyway.
        let (mut c, mut a, mut how) = (0, 0u8, 0);
        let again = !fades && crate::frost::on(h) && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0;
        let hides = again && GetPropW(h, crate::veil::MARK).is_null() && GetLayeredWindowAttributes(h, &mut c, &mut a, &mut how) != 0 && (a, how) == (255, LWA_ALPHA);
        if hides { SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA); }
        crate::veil::hidden_before(h);
        cloak(0);
        if again { layers(h); }
        if hides {
            DwmFlush();
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        }
        if fades { fade_in(h); } else if crate::frost::on(h) { crate::depth::soon(h); }
    }
}

/// The layers in a window are painted. To paint the window and all that is in it does not reach them, and when it is shown, too, nobody asks
/// them to: where they are there would be a hole.
///
/// # Safety
/// For the thread of the window.
pub unsafe fn layers(h: HWND) { unsafe { EnumChildWindows(h, Some(layer), 0) }; }
unsafe extern "system" fn layer(c: HWND, _: LPARAM) -> i32 {
    unsafe {
        if GetWindowLongW(c, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 && IsWindowVisible(c) != 0 { RedrawWindow(c, null(), null_mut(), ALL); }
    }
    1
}

/// Are windows to open with the animation of Windows, and not out of the bar?
unsafe fn animates() -> bool {
    if crate::home::look().is_some_and(|l| l.flies) { return false; }
    let mut a = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: 0 };
    unsafe { SystemParametersInfoW(SPI_GETANIMATION, a.cbSize, (&raw mut a).cast(), 0) != 0 && a.iMinAnimate != 0 }
}
/// From nothing to all of it, a step for each picture of the screen, as long as Windows lets a window grow.
fn fade_in(h: HWND) {
    const FADES: f32 = 0.13;
    let h = h as isize;
    std::thread::spawn(move || unsafe {
        let (h, since) = (h as HWND, std::time::Instant::now());
        loop {
            let t = (since.elapsed().as_secs_f32() / FADES).min(1.0);
            SetLayeredWindowAttributes(h, 0, (255.0 * (1.0 - (1.0 - t) * (1.0 - t))) as u8, LWA_ALPHA);
            if t >= 1.0 || DwmFlush() != 0 { break; }
        }
        SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) & !(WS_EX_LAYERED as i32));
        crate::frost::again(h);
    });
}
