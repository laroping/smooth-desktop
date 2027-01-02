//! Glass behind a window of ours: the plain blur of Windows, smooth and clear. Its acrylic has a grain, and a grey of its own that
//! nothing takes away. DWM shows the blur wherever a pixel's alpha says so.
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DwmEnableBlurBehindWindow, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::{Controls::MARGINS, Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*};

/// How much of a background colour stays over the blur, of 255.
const KEPT: u8 = 120;
/// The same of a list of files: names are to be read.
const LIST: u8 = 180;
/// The tint of the bar from which these are meant. Darker glass there is darker here, and clearer glass clearer.
const USUAL: f32 = 0.62;

/// `kept` of 255 as the tint of the bar wants it.
pub fn tinted(kept: u8) -> u8 {
    let light = crate::style::style().light();
    by(if light { paper(kept) } else { kept }, crate::home::look().map_or(USUAL, |l| l.tint))
}
/// Dark letters need a light ground, whatever is behind the window: so a light one covers twice as much of it.
fn paper(kept: u8) -> u8 { 255 - (255 - kept) / 2 }
fn by(kept: u8, tint: f32) -> u8 {
    let more = if tint > USUAL { 1.0 - 0.95 * ((tint - USUAL) / (0.95 - USUAL)).min(1.0) } else { 1.0 + 0.35 * ((USUAL - tint) / (USUAL - 0.3)).min(1.0) };
    (255.0 - (255.0 - f32::from(kept)) * more).round() as u8
}
/// How much of their background colours the bars of the file manager keep over the blur, of 255.
pub fn bars() -> u32 { lifted(tinted(KEPT)).into() }
/// The same of a list of files.
pub fn list() -> u8 { over(LIST) }
/// The same for anything else that is read: as much as the tint and the cover of the settings make of `kept`.
pub fn over(kept: u8) -> u8 { lifted(covered(tinted(kept), crate::home::look().map_or(0.5, |l| l.cover))) }
/// How far a window of this program is from its usual glass: 1 in a flight, and back to 0 after it. There Windows gives it a glass of its
/// own, which makes what is dark brighter and what is bright darker. So another part of it is let through for that time, and the window
/// is as bright on its way as where it stands.
static FLIGHT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn flight() -> f32 { f32::from_bits(FLIGHT.load(std::sync::atomic::Ordering::Relaxed)) }
fn lifted(kept: u8) -> u8 { lift(kept, 1.0 + (f32::from_bits(PART.load(std::sync::atomic::Ordering::Relaxed)) - 1.0) * flight()) }
/// In a flight so much is let through of what usually is.
static PART: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F80_0000);
/// How bright the glass of Windows is over something as bright as that, 0 to 255. Measured, in the dark.
fn hazy(behind: f32) -> f32 { 50.0 + 0.39 * behind }
/// The same brightness needs such a part of what was let through, over a ground as bright as `ground`.
fn part(ground: f32, behind: f32) -> f32 { ((behind - ground) / (hazy(behind) - ground).max(8.0)).clamp(0.1, 1.7) }
const BEHIND: windows_sys::core::PCWSTR = windows_sys::core::w!("SmoothBehind");
/// Looks how bright it is behind `h`, by a line across its title bar, where hardly anything but its ground is. Right at the edge of a
/// window the blur is darker. `stands`: it can be seen with its usual glass.
/// Otherwise it is not there yet, and what is at its place is what will be behind it.
unsafe fn look_behind(h: HWND, stands: bool) {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        let (w, tall) = ((r.right - r.left) * 45 / 100, 2);
        if w < 20 || IsIconic(h) != 0 { return; }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let (screen, mut bits) = (GetDC(null_mut()), null_mut());
        let (dc, bmp) = (CreateCompatibleDC(screen), CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0));
        if !bmp.is_null() {
            let old = SelectObject(dc, bmp as HGDIOBJ);
            if BitBlt(dc, 0, 0, w, tall, screen, r.left + (r.right - r.left) * 3 / 10, r.top + 11, SRCCOPY) != 0 {
                GdiFlush();
                let px = std::slice::from_raw_parts(bits as *const u32, (w * tall) as usize);
                let seen = px.iter().map(|p| bright(*p)).sum::<f32>() / px.len() as f32;
                let (ground, kept) = (bright(crate::caption::ground(h).unwrap_or_else(|| crate::style::pal().bg)), kept(h) as f32 / 255.0);
                let behind = if stands { (seen - kept * ground) / (1.0 - kept).max(0.05) } else { seen }.clamp(0.0, 255.0);
                SetPropW(h, BEHIND, (behind as usize + 1) as _);
            }
            SelectObject(dc, old);
            DeleteObject(bmp as HGDIOBJ);
        }
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
    }
}
fn bright(c: u32) -> f32 { 0.3 * (c & 255) as f32 + 0.59 * (c >> 8 & 255) as f32 + 0.11 * (c >> 16 & 255) as f32 }
/// `h` is on its way from now on.
unsafe fn sets_out(h: HWND) {
    unsafe {
        let behind = GetPropW(h, BEHIND) as usize;
        let to = if behind == 0 || crate::style::style().light() { 1.0 } else { part(bright(crate::caption::ground(h).unwrap_or_else(|| crate::style::pal().bg)), (behind - 1) as f32) };
        PART.store(to.to_bits(), std::sync::atomic::Ordering::Relaxed);
        set_flight(h, 1.0);
    }
}
fn lift(kept: u8, part: f32) -> u8 { (255.0 - (255.0 - f32::from(kept)) * part).clamp(0.0, 255.0).round() as u8 }
/// All of `h` with that much of it. Lists are layers, and have it in their alpha.
unsafe fn set_flight(h: HWND, by: f32) {
    unsafe extern "system" fn layer(c: HWND, l: LPARAM) -> i32 {
        unsafe {
            let (was, now) = ((l & 255) as u8, (l >> 8 & 255) as u8);
            let mut is = (0, 0, 0);
            if GetWindowLongW(c, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 && GetLayeredWindowAttributes(c, &mut is.0, &mut is.1, &mut is.2) != 0 && is.2 == LWA_ALPHA && is.1 == was {
                SetLayeredWindowAttributes(c, 0, now, LWA_ALPHA);
            }
        }
        1
    }
    unsafe {
        let was = list();
        FLIGHT.store(by.to_bits(), std::sync::atomic::Ordering::Relaxed);
        if list() != was { EnumChildWindows(h, Some(layer), isize::from(was) | isize::from(list()) << 8); }
        RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME | RDW_NOERASE);
    }
}
/// More or less of that, as somebody wants it: all of it at 1, and hardly any at 0.
pub fn covered(kept: u8, cover: f32) -> u8 {
    let (k, c) = (f32::from(kept), cover.clamp(0.0, 1.0));
    (if c >= 0.5 { k + (255.0 - k) * (c - 0.5) * 2.0 } else { k * (0.25 + 1.5 * c) }).round() as u8
}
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
        // The bar has hidden it as soon as it was made: its first flight begins before it is seen.
        if glass && IsWindowVisible(h) == 0 && flies(h) && crate::home::look().is_some_and(|l| l.flies && l.blur < 2) {
            look_behind(h, false);
            sets_out(h);
        }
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

/// The plain blur of Windows behind `h`: smooth, without the grain and the grey of its acrylic.
/// `state`: 0 for none of it, 2 to see through it as it is, 3 blurred.
pub fn blur(h: HWND, state: u32) -> bool {
    #[repr(C)]
    struct Accent { state: u32, flags: u32, colour: u32, animation: u32 }
    #[repr(C)]
    struct Data { attribute: u32, data: *mut Accent, size: usize }
    type Set = unsafe extern "system" fn(HWND, *mut Data) -> i32;
    unsafe {
        let Some(f) = windows_sys::Win32::System::LibraryLoader::GetProcAddress(windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(windows_sys::core::w!("user32.dll")), c"SetWindowCompositionAttribute".as_ptr() as *const u8) else { return false };
        let set: Set = std::mem::transmute(f);
        // 0x10: only in the region of the window, if it has one. 2: in this colour, which is none, and not in the one of Windows.
        let mut a = Accent { state, flags: 0x10 | if state == 2 { 2 } else { 0 }, colour: 0, animation: 0 };
        set(h, &mut Data { attribute: 19, data: &mut a, size: size_of::<Accent>() }) != 0
    }
}
/// Tells Windows whether there is to be glass behind `h`. False: there is none.
unsafe fn tell(h: HWND, wanted: bool) -> bool {
    unsafe {
        // The newer kind is only for the one with its grain. Where Windows does not know that, alpha does not work as it has to.
        let how = if flies(h) { 2 } else { crate::home::look().map_or(1, |l| l.blur) };
        let kind = if wanted && how >= 2 { 3i32 } else { 1 };
        // In this order: to end the plain blur would take the other one with it.
        let plain = blur(h, if !wanted || how >= 2 { 0 } else if how == 1 { 3 } else { 2 });
        let done = DwmSetWindowAttribute(h, 38, &kind as *const _ as _, 4) >= 0 && plain;
        if flies(h) { RemovePropW(h, PLAIN.as_ptr()); } else { SetPropW(h, PLAIN.as_ptr(), 1 as _); }
        if wanted {
            SetWindowSubclass(h, Some(flying), 0x5347, 0);
            thread_local!(static HEARS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
            if !HEARS.replace(true) { SetWindowsHookExW(WH_CBT, Some(minimises), null_mut(), windows_sys::Win32::System::Threading::GetCurrentThreadId()); }
        }
        let empty = CreateRectRgn(0, 0, -1, -1);
        let how = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: i32::from(wanted && done), hRgnBlur: empty, fTransitionOnMaximized: 0 };
        let glass = DwmEnableBlurBehindWindow(h, &how) >= 0 && wanted && done;
        DeleteObject(empty as _);
        glass
    }
}
/// While a window flies it is made a layer from outside, and what is seen of it is its picture. Only the glass of Windows is in that.
/// So it has that one for the moment, and its own again when it has landed.
fn flies(h: HWND) -> bool {
    // Hidden by the bar for that, and not a layer because it fades in by itself.
    unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 && !GetPropW(h, crate::veil::MARK).is_null() || IsIconic(h) != 0 || !GetPropW(h, LEAVES.as_ptr()).is_null() }
}
const STAYS: usize = 0x5351;
/// A window of this thread is about to be minimised, by whomever: by its button, by the bar, or with all the others. Later Windows
/// calls it minimised already, and nothing of it is painted any more.
unsafe extern "system" fn minimises(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let h = w as HWND;
        if code == HCBT_MINMAX as i32 && matches!(l as i32 & 0xFFFF, SW_MINIMIZE | SW_SHOWMINIMIZED | SW_SHOWMINNOACTIVE | SW_FORCEMINIMIZE) && IsIconic(h) == 0 && IsWindowVisible(h) != 0 && !GetPropW(h, MARK.as_ptr()).is_null() && GetPropW(h, LEAVES.as_ptr()).is_null() {
            SetPropW(h, LEAVES.as_ptr(), 1 as _);
            SetTimer(h, STAYS, 500, None);
            leaves(h);
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}
const LEAVES: [u16; 13] = [b'S' as u16, b'm' as u16, b'o' as u16, b'o' as u16, b't' as u16, b'h' as u16, b'L' as u16, b'e' as u16, b'a' as u16, b'v' as u16, b'e' as u16, b's' as u16, 0];
unsafe extern "system" fn flying(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match m {
            WM_SIZE if w as u32 == SIZE_MINIMIZED => {
                KillTimer(h, STAYS);
                RemovePropW(h, LEAVES.as_ptr());
                DefSubclassProc(h, m, w, l)
            }
            // It was not minimised after all.
            WM_TIMER if w == STAYS => {
                KillTimer(h, STAYS);
                if !RemovePropW(h, LEAVES.as_ptr()).is_null() && IsIconic(h) == 0 { landed(h); }
                0
            }
            WM_STYLECHANGED if w as i32 == GWL_EXSTYLE && l != 0 => {
                let s = &*(l as *const STYLESTRUCT);
                let done = DefSubclassProc(h, m, w, l);
                if (s.styleOld ^ s.styleNew) & WS_EX_LAYERED != 0 { landed(h); }
                done
            }
            // It came back without a flight.
            WM_SIZE if w as u32 != SIZE_MINIMIZED => {
                let done = DefSubclassProc(h, m, w, l);
                if !flies(h) && GetPropW(h, PLAIN.as_ptr()).is_null() {
                    again(h);
                    if flight() > 0.0 { set_flight(h, 0.0); }
                }
                done
            }
            WM_PAINT => {
                let done = DefSubclassProc(h, m, w, l);
                settled(h);
                done
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(h, Some(flying), 0x5347);
                for p in [LEAVES.as_ptr(), PLAIN.as_ptr(), BEHIND] { RemovePropW(h, p); }
                DefSubclassProc(h, m, w, l)
            }
            _ => DefSubclassProc(h, m, w, l),
        }
    }
}
/// It is about to fly into the bar, and is to look right in its picture.
unsafe fn leaves(h: HWND) {
    unsafe {
        let changes = crate::home::look().is_some_and(|l| l.flies && l.blur < 2);
        if changes && flight() == 0.0 { look_behind(h, true); }
        again(h);
        if changes {
            sets_out(h);
            RedrawWindow(h, null(), null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
            // and that has to be on the screen: what is there last is what flies
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
            crate::veil::leaves(h);
        }
    }
}
thread_local!(static DOWN: std::cell::Cell<isize> = const { std::cell::Cell::new(0) });
/// `h` has been painted. If it has just come down, it gets its usual glass.
fn settled(h: HWND) {
    if DOWN.get() == h as isize {
        DOWN.set(0);
        again(h);
    }
}
/// It is a layer now, or not any more. With that Windows throws its picture away, and those of the layers in it: what is not painted
/// anew would be a hole, without even the blur.
unsafe fn landed(h: HWND) {
    unsafe extern "system" fn layer(c: HWND, _: LPARAM) -> i32 {
        unsafe {
            let ex = GetWindowLongW(c, GWL_EXSTYLE) as u32;
            let mut is = (0, 0, 0);
            if ex & WS_EX_LAYERED != 0 && GetLayeredWindowAttributes(c, &mut is.0, &mut is.1, &mut is.2) != 0 {
                SetWindowLongW(c, GWL_EXSTYLE, (ex & !WS_EX_LAYERED) as i32);
                SetWindowLongW(c, GWL_EXSTYLE, ex as i32);
                SetLayeredWindowAttributes(c, is.0, is.1, is.2);
            }
        }
        1
    }
    unsafe {
        // When it comes down its usual glass is put under it last, with what is painted for that.
        let down = !flies(h) && flight() > 0.0;
        if !down { again(h); }
        if flies(h) && crate::home::look().is_some_and(|l| l.blur < 2) {
            sets_out(h);
        } else if flight() > 0.0 {
            set_flight(h, 0.0); // as bright as it was on its way, see `part`
        }
        if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED == 0 { EnumChildWindows(h, Some(layer), 0); }
        // at once: until then there is a hole
        // and with the glass in one image of the screen: that is changed in the moment in which the window is painted
        if down {
            DOWN.set(h as isize);
            windows_sys::Win32::Graphics::Dwm::DwmFlush();
        }
        RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME | RDW_ERASE | RDW_UPDATENOW);
        settled(h);
    }
}
/// It has the glass now that it is to have while it stays where it is.
const PLAIN: [u16; 12] = [b'S' as u16, b'm' as u16, b'o' as u16, b'o' as u16, b't' as u16, b'h' as u16, b'P' as u16, b'l' as u16, b'a' as u16, b'i' as u16, b'n' as u16, 0];

/// Once more, for a window that has glass: Windows can lose it, when a window stops being a layer or the screens change, and
/// does not say so. What lies on it would then be seen on black.
pub fn again(h: HWND) {
    if on(h) && root(h) == h { unsafe { tell(h, true); } }
}

/// How much of its ground a small window asking something keeps: its title bar, which Windows paints, is nothing but glass.
pub const ASKS: u32 = 0;

unsafe fn dress(h: HWND) -> bool {
    unsafe {
        let set = |what: u32, to: i32| DwmSetWindowAttribute(h, what, (&raw const to).cast(), 4) >= 0;
        // in a flight it has the glass that is in its picture, see `flies`
        let how = if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 { 2 } else { crate::home::look().map_or(1, |l| l.blur) };
        if how >= 2 { blur(h, 0); }
        if !set(38, if how >= 2 { 3 } else { 1 }) || how < 2 && !blur(h, 2 + u32::from(how)) { return false; }
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        if DwmExtendFrameIntoClientArea(h, &all) < 0 { set(38, 1); blur(h, 0); return false; }
        set(35, -1); // no colour of its own for the title bar
        set(34, -2); // and no line around it
        true
    }
}
/// Glass for a small window that keeps the title bar of Windows: that one, too, and all of it the same. Paint it with
/// `retouch` and `ASKS`. Call it before the window is shown.
pub fn ask(h: HWND) {
    if !crate::home::look().is_some_and(|l| l.clear) || root(h) != h { return; }
    unsafe {
        if !dress(h) { return; }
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
            // The bar may hide it for a moment as it comes. Without this it would stand there in black.
            WM_STYLECHANGED if w as i32 == GWL_EXSTYLE && l != 0 => {
                let s = &*(l as *const STYLESTRUCT);
                let done = DefSubclassProc(h, m, w, l);
                if (s.styleOld ^ s.styleNew) & WS_EX_LAYERED != 0 {
                    dress(h);
                    RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME | RDW_ERASE);
                }
                done
            }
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
/// What a field for text looks like on glass: the colour of its ground, the one that is see-through around it, and how much of that
/// the window keeps there.
#[derive(Clone, Copy, PartialEq)]
struct Field { h: HWND, ground: u32, through: u32, kept: u32 }
thread_local!(static FIELDS: std::cell::RefCell<Vec<Field>> = const { std::cell::RefCell::new(vec![]) });

/// A field for text of Windows, on glass. It is there for the keys and the pointer, but as a layer that nobody sees: its picture is laid
/// into that of the window around it, each pixel with its own alpha. Cut out of a layer its letters would have a dark seam, and what is
/// cut out is not there for the pointer either. `ground` is what it lies on, `through` and `kept` as the window has them for `retouch`.
pub fn field(child: HWND, glass: bool, ground: u32, through: u32, kept: u32) {
    if child.is_null() { return; }
    // as it is without a flight, for that is over soon
    let kept = if kept == bars() { tinted(KEPT).into() } else { kept };
    let new = Field { h: child, ground, through, kept };
    let known = FIELDS.with_borrow_mut(|all| {
        let was = all.iter().position(|f| f.h == child);
        if let Some(i) = was { all.remove(i); }
        if glass { all.push(new); }
        was.is_some()
    });
    sheer(child, glass, 1, None);
    unsafe {
        if glass && !known {
            SetWindowSubclass(child, Some(field_step), 0x5348, 0);
            SetWindowSubclass(GetParent(child), Some(around_fields), 0x5349, 0);
        }
        if glass { laid(child); }
    }
}
/// Lays the picture of a field where it belongs.
fn laid(h: HWND) {
    let Some(f) = FIELDS.with_borrow(|all| all.iter().find(|f| f.h == h).copied()) else { return };
    unsafe {
        if GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE == 0 { return; }
        let (up, mut r, mut at) = (GetParent(h), std::mem::zeroed::<RECT>(), windows_sys::Win32::Foundation::POINT { x: 0, y: 0 });
        GetClientRect(h, &mut r);
        MapWindowPoints(h, up, &mut at, 1);
        let (from, to) = (GetDCEx(h, null_mut(), DCX_CACHE), GetDCEx(up, null_mut(), DCX_CACHE));
        SetViewportOrgEx(to, at.x, at.y, null_mut());
        put(to, from, r, &[f.through], if f.kept == ASKS { ASKS } else { lifted(f.kept as u8).into() });
        ReleaseDC(up, to);
        ReleaseDC(h, from);
    }
}
unsafe extern "system" fn field_step(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if m == WM_NCDESTROY {
            RemoveWindowSubclass(h, Some(field_step), 0x5348);
            FIELDS.with_borrow_mut(|all| all.retain(|f| f.h != h));
            return DefSubclassProc(h, m, w, l);
        }
        let done = DefSubclassProc(h, m, w, l);
        // It draws at once at many of these, without asking for it first. Those that only ask it something change nothing.
        let quiet = matches!(m, WM_NCHITTEST | WM_SETCURSOR | WM_GETTEXT | WM_GETTEXTLENGTH | WM_GETFONT | WM_GETDLGCODE | WM_ERASEBKGND | WM_KEYUP | WM_NCPAINT | WM_GETOBJECT)
            || m == WM_MOUSEMOVE && w & 1 == 0 || (0xB0..0x100).contains(&m) && !matches!(m, 0xB1 | 0xB7 | 0xC2 | 0xC7);
        if !quiet && on(h) { laid(h); }
        done
    }
}
/// The fields in `h` are laid into it once more: it has been painted. Needed only where a window does not hand that on.
pub fn fields(h: HWND) {
    settled(h);
    if !on(h) { return; }
    let all: Vec<HWND> = FIELDS.with_borrow(|all| all.iter().map(|f| f.h).filter(|f| unsafe { GetParent(*f) } == h).collect());
    all.into_iter().for_each(laid);
}
unsafe extern "system" fn around_fields(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(around_fields), 0x5349); }
        let done = DefSubclassProc(h, m, w, l);
        if m == WM_PAINT { fields(h); }
        done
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

/// The same with a picture that is made for it already, see `beneath`: `r` of the client area of `child` has what begins at `top` in it.
///
/// # Safety
/// `from` is a valid DC.
pub unsafe fn beneath_from(child: HWND, r: RECT, from: HDC, top: i32) {
    unsafe {
        let up = GetParent(child);
        let mut at = windows_sys::Win32::Foundation::POINT { x: r.left, y: r.top };
        MapWindowPoints(child, up, &mut at, 1);
        let to = GetDCEx(up, null_mut(), DCX_CACHE);
        BitBlt(to, at.x, at.y, r.right - r.left, r.bottom - r.top, from, r.left, top, SRCCOPY);
        ReleaseDC(up, to);
    }
}
/// Such a layer makes all that is on it see-through, its text and its pictures too, and they look faded. So what is not its ground
/// is laid beneath it once more: both together are solid, and only the ground lets the glass through. `r` is in the client area of `child`.
pub fn beneath(child: HWND, r: RECT, through: &[u32]) {
    unsafe {
        let up = GetParent(child);
        if up.is_null() || r.right <= r.left || r.bottom <= r.top || !on(child) { return; }
        let mut at = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
        MapWindowPoints(child, up, &mut at, 1);
        let (from, to) = (GetDCEx(child, null_mut(), DCX_CACHE), GetDCEx(up, null_mut(), DCX_CACHE));
        SetViewportOrgEx(to, at.x, at.y, null_mut());
        put(to, from, r, through, 0);
        ReleaseDC(up, to);
        ReleaseDC(child, from);
    }
}

const KEPT_MARK: [u16; 11] = [b'S' as u16, b'm' as u16, b'o' as u16, b'o' as u16, b't' as u16, b'h' as u16, b'K' as u16, b'e' as u16, b'p' as u16, b't' as u16, 0];

/// How much of its background colours `h` keeps over the blur, of 255.
pub fn kept(h: HWND) -> u32 {
    match unsafe { GetPropW(h, KEPT_MARK.as_ptr()) } as usize {
        0 => bars(),
        n => over(n.min(255) as u8).into(),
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
    // Whole areas have one colour: those are passed in steps of eight.
    let (mut at, n) = (0, pixels.len());
    while at < n {
        let was = pixels[at];
        let mut to = at + 1;
        while to + 8 <= n && pixels[to..to + 8] == [was; 8] { to += 8; }
        while to < n && pixels[to] == was { to += 1; }
        pixels[at..to].fill(one(was & 0x00FF_FFFF));
        at = to;
    }
}

/// Puts `r` of a finished picture on a window with glass, and leaves the picture as it is: it is used again.
///
/// # Safety
/// Both are valid DCs.
pub unsafe fn put(to: HDC, from: HDC, r: RECT, through: &[u32], kept: u32) {
    let (w, tall) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || tall <= 0 { return; }
    /// Kept from one frame to the next, and its points are reached directly: a new one of the size of a window for each frame
    /// costs more than all that is done to it.
    struct Sheet(HDC, HGDIOBJ, *mut u32, i32, i32);
    impl Drop for Sheet {
        fn drop(&mut self) {
            unsafe {
                DeleteDC(self.0); // first: a bitmap still selected is not deleted
                DeleteObject(self.1);
            }
        }
    }
    thread_local!(static SHEET: std::cell::RefCell<Option<Sheet>> = const { std::cell::RefCell::new(None) });
    SHEET.with_borrow_mut(|sheet| unsafe {
        if sheet.as_ref().is_none_or(|s| s.3 < w || s.4 < tall) {
            let (w, tall) = sheet.as_ref().map_or((w, tall), |s| (w.max(s.3), tall.max(s.4)));
            *sheet = None;
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(to, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() { return; }
            let mem = CreateCompatibleDC(to);
            SelectObject(mem, bmp as HGDIOBJ);
            *sheet = Some(Sheet(mem, bmp as HGDIOBJ, bits.cast(), w, tall));
        }
        let Some(s) = sheet else { return };
        BitBlt(s.0, 0, 0, w, tall, from, r.left, r.top, SRCCOPY);
        GdiFlush();
        let all = std::slice::from_raw_parts_mut(s.2, (s.3 * s.4) as usize);
        for line in all.chunks_exact_mut(s.3 as usize).take(tall as usize) {
            alpha(&mut line[..w as usize], through, kept);
        }
        BitBlt(to, r.left, r.top, w, tall, s.0, 0, 0, SRCCOPY);
    });
}

/// The finished picture of a window with its glass, kept from one frame to the next. Only what has changed in the picture without
/// glass is worked out again, and what has only moved is moved here too.
pub struct Shown {
    dc: HDC,
    bmp: HGDIOBJ,
    bits: *mut u32,
    size: (i32, i32),
    /// What it was made with. With anything else all of it is new.
    how: (Vec<(i32, i32, i32, i32, u32)>, Vec<u32>),
}
impl Shown {
    pub const fn new() -> Shown { Shown { dc: null_mut(), bmp: null_mut(), bits: null_mut(), size: (0, 0), how: (vec![], vec![]) } }
    /// `from` is the picture, `size` its part that counts, `dirty` what is new in it, and `moved` a part that went down by so much
    /// before that. Each of `zones` keeps so much of its ground. `seen` of it is put onto the window.
    ///
    /// # Safety
    /// The DCs and the region are valid.
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn put(&mut self, to: HDC, from: HDC, size: (i32, i32), dirty: HRGN, moved: Option<(RECT, i32)>, zones: &[(RECT, u32)], through: &[u32], seen: RECT) {
        unsafe {
            let how = (zones.iter().map(|z| (z.0.left, z.0.top, z.0.right, z.0.bottom, z.1)).collect::<Vec<_>>(), through.to_vec());
            let mut all = self.how != how;
            if self.size != size {
                self.free();
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.0, biHeight: -size.1, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
                let mut bits = null_mut();
                let bmp = CreateDIBSection(to, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if bmp.is_null() { return; }
                self.dc = CreateCompatibleDC(to);
                SelectObject(self.dc, bmp as HGDIOBJ);
                (self.bmp, self.bits, self.size, all) = (bmp as HGDIOBJ, bits.cast(), size, true);
            }
            self.how = how;
            let whole = RECT { left: 0, top: 0, right: size.0, bottom: size.1 };
            let mut parts = vec![];
            if all { parts.push(whole); } else {
                if let Some((r, by)) = moved.filter(|m| m.1 != 0) {
                    BitBlt(self.dc, r.left, r.top + by.max(0), r.right - r.left, r.bottom - r.top - by.abs(), self.dc, r.left, r.top + (-by).max(0), SRCCOPY);
                }
                let n = GetRegionData(dirty, 0, null_mut()) as usize;
                let mut data = vec![0u32; n.div_ceil(4).max(8)];
                if n > 0 && GetRegionData(dirty, n as u32, data.as_mut_ptr().cast()) != 0 {
                    let head = &*data.as_ptr().cast::<RGNDATAHEADER>();
                    parts.extend_from_slice(std::slice::from_raw_parts(data.as_ptr().cast::<u8>().add(head.dwSize as usize).cast::<RECT>(), head.nCount as usize));
                }
            }
            let meet = |a: &RECT, b: &RECT| {
                let r = RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
                (r.left < r.right && r.top < r.bottom).then_some(r)
            };
            let parts: Vec<(RECT, u32)> = parts.iter().filter_map(|p| meet(p, &whole)).flat_map(|p| zones.iter().filter_map(move |z| meet(&p, &z.0).map(|r| (r, z.1)))).collect();
            for (r, _) in &parts { BitBlt(self.dc, r.left, r.top, r.right - r.left, r.bottom - r.top, from, r.left, r.top, SRCCOPY); }
            GdiFlush();
            let pixels = std::slice::from_raw_parts_mut(self.bits, (size.0 * size.1) as usize);
            for (r, kept) in &parts {
                for line in pixels.chunks_exact_mut(size.0 as usize).take(r.bottom as usize).skip(r.top as usize) {
                    alpha(&mut line[r.left as usize..r.right as usize], through, *kept);
                }
            }
            if let Some(r) = meet(&seen, &whole) { BitBlt(to, r.left, r.top, r.right - r.left, r.bottom - r.top, self.dc, r.left, r.top, SRCCOPY); }
        }
    }
    fn free(&mut self) {
        if !self.dc.is_null() {
            unsafe {
                DeleteDC(self.dc); // first: a bitmap still selected is not deleted
                DeleteObject(self.bmp);
            }
        }
        (self.dc, self.bmp, self.bits, self.size) = (null_mut(), null_mut(), null_mut(), (0, 0));
    }
}
impl Default for Shown {
    fn default() -> Self { Self::new() }
}
impl Drop for Shown {
    fn drop(&mut self) { self.free(); }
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
    fn areas_and_single_pixels_come_out_the_same() {
        let mut p: Vec<u32> = (0..400u32).map(|i| if i % 37 < 20 { 0x0020_2020 } else { i * 0x0001_0203 & 0x00FF_FFFF }).collect();
        let mut each = p.clone();
        alpha(&mut p, &[0x0020_2020, 0x0010_1010], 120);
        each.iter_mut().for_each(|p| alpha(std::slice::from_mut(p), &[0x0020_2020, 0x0010_1010], 120));
        assert_eq!(p, each);
    }
    #[test]
    fn the_tint_makes_it_clearer_or_darker() {
        for kept in [KEPT, LIST, 234] {
            assert_eq!(by(kept, USUAL), kept);
            let all: Vec<u8> = [0.3, 0.45, 0.62, 0.8, 0.95].map(|t| by(kept, t)).into();
            assert!(all.windows(2).all(|w| w[0] < w[1]), "{all:?}");
            assert!(all[4] >= 248 && all[0] > kept / 2, "{all:?}");
        }
    }
    #[test]
    fn a_list_covers_more_or_less_and_usually_as_much_as_it_was_meant() {
        assert_eq!((covered(200, 0.5), covered(200, 1.0), covered(200, 0.0)), (200, 255, 50));
        assert!(covered(200, 0.3) < 200 && covered(200, 0.7) > 200);
    }
    #[test]
    fn in_a_flight_a_window_is_as_bright_as_where_it_stands() {
        assert_eq!((lift(120, 1.0), lift(255, 1.7), lift(0, 1.7)), (120, 255, 0));
        for behind in [45.0, 60.0, 90.0, 130.0, 180.0] {
            for k in [KEPT, LIST] {
                let over = |k: u8, b: f32| { let k = f32::from(k) / 255.0; k * 32.0 + (1.0 - k) * b };
                let (stands, flies) = (over(k, behind), over(lift(k, part(32.0, behind)), hazy(behind)));
                assert!((stands - flies).abs() < 2.0, "{behind} {k}: {stands} {flies}");
            }
        }
        // what is darker than the ground cannot be had, but it is not made brighter by much
        assert!(part(32.0, 5.0) <= 0.1);
    }
    #[test]
    fn a_light_window_lets_less_through() {
        assert!([KEPT, LIST, 212].iter().all(|k| paper(*k) > *k && paper(*k) < 255));
    }
    #[test]
    fn white_ground_does_not_overflow() {
        let mut p = [0x00FA_FAFC, 0x00FF_FFFF, 0x0016_161A];
        alpha(&mut p, &[0x00FC_FAFA], 176);
        for v in p { assert!([16, 8, 0].iter().all(|s| (v >> s & 255) <= v >> 24), "{v:x}"); }
        assert_eq!(p[2], 0xFF16_161A);
    }
}
