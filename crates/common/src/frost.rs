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
/// The tint that windows have unless somebody changes it: from there these are meant.
const USUAL: f32 = 0.3;

/// `kept` of 255 as the tint of the settings wants it.
pub fn tinted(kept: u8) -> u8 {
    let (light, tint) = (crate::style::style().light(), crate::home::look().map_or(USUAL, |l| l.tint));
    evenly(if light { meant(paper(kept)) } else { dimmed(meant(kept)) }, tint)
}
/// Each step of the slider does as much as the next: down to clear glass on one side, for whoever wants that more than easy reading, and up
/// to a solid window on the other.
fn evenly(usual: u8, tint: f32) -> u8 {
    const LEAST: f32 = 0.06;
    let usual = f32::from(usual);
    (if tint <= USUAL { usual * (LEAST + (1.0 - LEAST) * (tint / USUAL).max(0.0)) } else { usual + (255.0 - usual) * ((tint - USUAL) / (0.95 - USUAL)).min(1.0) }).round() as u8
}
/// A window is a little clearer than these numbers say.
fn meant(kept: u8) -> u8 { (255.0 - (255.0 - f32::from(kept)) * 1.35).round() as u8 }
/// Over something bright the light letters of a dark window would be hard to read: so much less of it is let through. In front of what is
/// dark hardly anything is seen of that.
fn dimmed(kept: u8) -> u8 { (255.0 - (255.0 - f32::from(kept)) * 0.65).round() as u8 }
/// Dark letters need a light ground, whatever is behind the window: so a light one covers twice as much of it.
fn paper(kept: u8) -> u8 { 255 - (255 - kept) / 2 }
/// How much of their background colours the bars of the file manager keep over the blur, of 255.
pub fn bars() -> u32 { tinted(KEPT).into() }
/// The same of a list of files.
pub fn list() -> u8 { over(LIST) }
/// The same for anything else that is read: as much as the tint and the cover of the settings make of `kept`.
pub fn over(kept: u8) -> u8 { covered(tinted(kept), crate::home::look().map_or(0.5, |l| l.cover)) }
/// More or less of that, as somebody wants it: all of it at 1, and hardly any at 0.
pub fn covered(kept: u8, cover: f32) -> u8 {
    let (k, c) = (f32::from(kept), cover.clamp(0.0, 1.0));
    (if c >= 0.5 { k + (255.0 - k) * (c - 0.5) * 2.0 } else { k * (0.04 + 1.92 * c) }).round() as u8
}
/// On a window with glass, one more than what that does to what is behind it, as `home::Look` has it. The bar reads it, too.
pub const MARK: [u16; 12] = [b'S' as u16, b'm' as u16, b'o' as u16, b'o' as u16, b't' as u16, b'h' as u16, b'F' as u16, b'r' as u16, b'o' as u16, b's' as u16, b't' as u16, 0];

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
    if root(h) != h { return; }
    // It has glass already, but another kind of it was chosen meanwhile.
    if wanted && was && unsafe { GetPropW(h, MARK.as_ptr()) } as usize != glass_kind() { again(h); }
    if wanted == was { return; }
    unsafe {
        let glass = tell(h, wanted);
        if glass { SetPropW(h, MARK.as_ptr(), glass_kind() as _); } else { RemovePropW(h, MARK.as_ptr()); }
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

/// Which glass a window says by `MARK` that it has: 0 none, 1 clear, 2 with the smooth blur, 3 with the one that has a grain. What else is in
/// there is for the window itself.
pub fn sort(mark: usize) -> usize { mark & 0xFF }
/// Which glass a window has now, for `MARK`.
fn glass_kind() -> usize { 1 + usize::from(crate::home::look().map_or(1, |l| l.blur)) | crate::depth::mark() << 8 }
/// While `h` is not seen, and its picture flies with a blur of its own under it: that of the window has a little shade, which is in the
/// picture too, and both would be darker than either. `back`: it is to be seen again.
pub(crate) fn rests(h: HWND, back: bool) {
    if sort(unsafe { GetPropW(h, MARK.as_ptr()) } as usize) == 2 {
        blur(h, if back { crate::depth::own() } else { 2 });
        if back { crate::depth::soon(h); } else { crate::depth::hide(h); }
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
        let how = crate::home::look().map_or(1, |l| l.blur);
        let kind = if wanted && how >= 2 { 3i32 } else { 1 };
        // In this order: to end the plain blur would take the other one with it.
        let plain = blur(h, if !wanted || how >= 2 { 0 } else if how == 1 && !crate::veil::flies(h) { crate::depth::own() } else { 2 });
        let done = DwmSetWindowAttribute(h, 38, &kind as *const _ as _, 4) >= 0 && plain;
        if wanted {
            SetPropW(h, MARK.as_ptr(), glass_kind() as _);
            SetWindowSubclass(h, Some(flying), 0x5347, 0);
            crate::depth::soon(h);
            thread_local!(static HEARS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
            if !HEARS.replace(true) { SetWindowsHookExW(WH_CBT, Some(minimises), null_mut(), windows_sys::Win32::System::Threading::GetCurrentThreadId()); }
        }
        sees_through(h, wanted && done) && wanted && done
    }
}
/// Whether what `h` paints counts with its alpha.
unsafe fn sees_through(h: HWND, on: bool) -> bool {
    unsafe {
        let empty = CreateRectRgn(0, 0, -1, -1);
        let how = DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: i32::from(on), hRgnBlur: empty, fTransitionOnMaximized: 0 };
        let done = DwmEnableBlurBehindWindow(h, &how) >= 0;
        DeleteObject(empty as _);
        done
    }
}
/// A window of this thread is about to be minimised, by whomever: by its button, by the bar, or with all the others. Later Windows
/// calls it minimised already.
unsafe extern "system" fn minimises(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let h = w as HWND;
        let small = matches!(l as i32 & 0xFFFF, SW_MINIMIZE | SW_SHOWMINIMIZED | SW_SHOWMINNOACTIVE | SW_FORCEMINIMIZE);
        // With its grain the glass is a part of the picture that flies, and the bar needs no help.
        if code == HCBT_MINMAX as i32 && small && IsIconic(h) == 0 && IsWindowVisible(h) != 0 && matches!(sort(GetPropW(h, MARK.as_ptr()) as usize), 1 | 2) && crate::home::look().is_some_and(|l| l.flies) {
            crate::veil::leaves(h);
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}
unsafe extern "system" fn flying(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match m {
            WM_STYLECHANGED if w as i32 == GWL_EXSTYLE && l != 0 => {
                let s = &*(l as *const STYLESTRUCT);
                let done = DefSubclassProc(h, m, w, l);
                if (s.styleOld ^ s.styleNew) & WS_EX_LAYERED != 0 { landed(h); }
                done
            }
            WM_NCDESTROY => {
                RemoveWindowSubclass(h, Some(flying), 0x5347);
                crate::depth::heard(h, m);
                DefSubclassProc(h, m, w, l)
            }
            _ => {
                let done = DefSubclassProc(h, m, w, l);
                crate::depth::heard(h, m);
                done
            }
        }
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
        again(h);
        if GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED == 0 { EnumChildWindows(h, Some(layer), 0); }
        // at once: until then there is a hole
        RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN | RDW_FRAME | RDW_ERASE | RDW_UPDATENOW);
    }
}

/// Once more, for a window that has glass: Windows can lose it, when a window stops being a layer or the screens change, and
/// does not say so. What lies on it would then be seen on black.
pub fn again(h: HWND) {
    if on(h) && root(h) == h { unsafe { tell(h, true); } }
}

/// How much of its ground a small window asking something keeps: its title bar, which Windows paints, is nothing but glass. So there is no
/// frost on the rest of it either, or the two would not look like one.
pub const ASKS: u32 = 0x1_0000;
/// How much white lies on the glass, of 255: the frost of the settings. Even all of it leaves the glass a little of what is behind.
pub fn veil() -> u32 { crate::home::look().map_or(0, |l| (l.frost.clamp(0.0, 1.0) * 190.0).round() as u32) }
/// The same as a pixel with nothing else on it, premultiplied.
fn white(much: u32) -> u32 { much * 0x0101_0101 }
pub fn bare() -> u32 { white(veil()) }

unsafe fn dress(h: HWND) -> bool {
    unsafe {
        let set = |what: u32, to: i32| DwmSetWindowAttribute(h, what, (&raw const to).cast(), 4) >= 0;
        let how = crate::home::look().map_or(1, |l| l.blur);
        // From the beginning: the same once more Windows takes for nothing new, although it has lost it, and then the window is black.
        blur(h, 0);
        set(38, 0);
        if !set(38, if how >= 2 { 3 } else { 1 }) || how < 2 && !blur(h, 2 + u32::from(how)) { return false; }
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        if DwmExtendFrameIntoClientArea(h, &all) < 0 { set(38, 1); blur(h, 0); return false; }
        // And its own pixels count with their alpha. Without this they lie on black, however much glass there is.
        sees_through(h, true);
        set(35, -1); // no colour of its own for the title bar
        set(34, -2); // and no line around it
        true
    }
}
/// Glass for a small piece that has no frame, such as a hint that goes with the pointer: with a live blur, and the round corners of Windows.
/// What is painted on it goes through `alpha`.
pub fn piece(h: HWND) -> bool {
    let round = if crate::style::style().square() { 1i32 } else { 2 };
    unsafe { DwmSetWindowAttribute(h, 33, (&raw const round).cast(), 4); dress(h) }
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
/// What the window around it has painted where a field is, without the field: `Shown` keeps it here, and leaves the place on the screen alone.
/// So the field is there in every image, and lies on just what is around it.
struct Back { h: HWND, size: (i32, i32), px: Vec<u32> }
thread_local!(static BACKS: std::cell::RefCell<Vec<Back>> = const { std::cell::RefCell::new(vec![]) });
/// The fields that can be seen in the window of `to`, in the coordinates of that DC. What `px`, `size` large, has there is kept for them.
unsafe fn backs(to: HDC, px: &[u32], size: (i32, i32)) -> Vec<RECT> {
    unsafe {
        let (up, mut org) = (WindowFromDC(to), windows_sys::Win32::Foundation::POINT { x: 0, y: 0 });
        if up.is_null() { return vec![]; }
        GetViewportOrgEx(to, &mut org);
        let all: Vec<HWND> = FIELDS.with_borrow(|all| all.iter().map(|f| f.h).collect());
        BACKS.with_borrow_mut(|b| b.retain(|b| all.contains(&b.h)));
        let mut out = vec![];
        for h in all {
            if GetParent(h) != up || GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE == 0 { continue; }
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(h, &mut r);
            MapWindowPoints(h, up, (&raw mut r).cast(), 2);
            (r.left, r.right, r.top, r.bottom) = (r.left - org.x, r.right - org.x, r.top - org.y, r.bottom - org.y);
            if r.left < 0 || r.top < 0 || r.right > size.0 || r.bottom > size.1 || r.right <= r.left || r.bottom <= r.top { continue; }
            let part = (r.top..r.bottom).flat_map(|y| &px[(y * size.0 + r.left) as usize..(y * size.0 + r.right) as usize]).copied().collect();
            let new = Back { h, size: (r.right - r.left, r.bottom - r.top), px: part };
            BACKS.with_borrow_mut(|b| match b.iter_mut().find(|b| b.h == h) { Some(old) => *old = new, None => b.push(new) });
            out.push(r);
        }
        out
    }
}
/// A pixel of a field whose ground is `ground` (both as BGR), on `back`, which is premultiplied.
fn on_back(rgb: u32, ground: u32, back: u32) -> u32 {
    const FAR: u32 = 200; // as in `alpha`
    let part = |c: u32, s: u32| c >> s & 0xFF;
    let far = [16, 8, 0].into_iter().map(|s| part(rgb, s).abs_diff(part(ground, s))).max().unwrap_or(0).min(FAR);
    let left = FAR - far;
    let a = (part(back, 24) * left + 255 * far) / FAR;
    let c = |s: u32| ((part(back, s) * left + FAR / 2) / FAR + part(rgb, s).saturating_sub((part(ground, s) * left + FAR / 2) / FAR)).min(a) << s;
    a << 24 | c(16) | c(8) | c(0)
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
        let done = BACKS.with_borrow(|b| {
            let Some(b) = b.iter().find(|b| b.h == h && b.size == (r.right, r.bottom)) else { return false };
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: r.right, biHeight: -r.bottom, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let (dc, mut bits) = (CreateCompatibleDC(from), null_mut());
            let bmp = CreateDIBSection(from, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if !bmp.is_null() {
                let old = SelectObject(dc, bmp as HGDIOBJ);
                BitBlt(dc, 0, 0, r.right, r.bottom, from, 0, 0, SRCCOPY);
                GdiFlush();
                let ground = (f.ground & 0xFF) << 16 | (f.ground & 0xFF00) | (f.ground >> 16 & 0xFF);
                for (p, back) in std::slice::from_raw_parts_mut(bits as *mut u32, b.px.len()).iter_mut().zip(&b.px) { *p = on_back(*p & 0x00FF_FFFF, ground, *back); }
                BitBlt(to, at.x, at.y, r.right, r.bottom, dc, 0, 0, SRCCOPY);
                SelectObject(dc, old);
                DeleteObject(bmp as HGDIOBJ);
            }
            DeleteDC(dc);
            !bmp.is_null()
        });
        if !done {
            SetViewportOrgEx(to, at.x, at.y, null_mut());
            put(to, from, r, &[f.through], f.kept);
        }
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
        // What it is about to paint may be wiped already: that would be seen for an image. It paints in a moment, and then it is laid.
        let soon = m != WM_PAINT && GetUpdateRect(h, null_mut(), 0) != 0;
        if !quiet && !soon && on(h) { laid(h); }
        done
    }
}
/// The fields in `h` are laid into it once more: it has been painted. Needed only where a window does not hand that on.
pub fn fields(h: HWND) {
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
/// Lays frost where there is nothing.
unsafe fn whiten(dc: HDC, r: RECT, much: u32) {
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: 1, biHeight: 1, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let (mem, mut bits) = (CreateCompatibleDC(dc), null_mut());
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() {
            let old = SelectObject(mem, bmp as HGDIOBJ);
            *(bits as *mut u32) = white(much);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            GdiAlphaBlend(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, mem, 0, 0, 1, 1, blend);
            SelectObject(mem, old);
            DeleteObject(bmp as HGDIOBJ);
        }
        DeleteDC(mem);
    }
}
/// Takes away what lies under such a layer: only the glass is to be seen through it. `r` is in the client area of `h`.
pub fn clear(h: HWND, r: RECT) {
    unsafe {
        let dc = GetDCEx(h, null_mut(), DCX_CACHE); // not without its children, as usually
        PatBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, BLACKNESS);
        if veil() > 0 { whiten(dc, r, veil()); }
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
/// The parts of a window that wait to be painted. Two rows far from each other are two parts, and not all that is between them.
pub fn stale(h: HWND) -> Vec<RECT> {
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        GetUpdateRgn(h, all, 0);
        let n = GetRegionData(all, 0, null_mut()) as usize;
        let mut data = vec![0u32; n.div_ceil(4).max(8)];
        let mut out = vec![];
        if n > 0 && GetRegionData(all, n as u32, data.as_mut_ptr().cast()) != 0 {
            let head = &*data.as_ptr().cast::<RGNDATAHEADER>();
            out.extend_from_slice(std::slice::from_raw_parts(data.as_ptr().cast::<u8>().add(head.dwSize as usize).cast::<RECT>(), head.nCount as usize));
        }
        // Many small ones cost more than what lies between them.
        if out.len() > 12 {
            let mut r: RECT = std::mem::zeroed();
            GetRgnBox(all, &mut r);
            out = vec![r];
        }
        DeleteObject(all as _);
        out
    }
}
/// What lies beneath such a layer goes `by` pixels down, or up, as what is on it has just done. `r` is in the client area of `child`.
pub fn move_beneath(child: HWND, r: RECT, by: i32) {
    unsafe {
        let up = GetParent(child);
        if up.is_null() || !on(child) { return; }
        let mut at = windows_sys::Win32::Foundation::POINT { x: r.left, y: r.top };
        MapWindowPoints(child, up, &mut at, 1);
        let dc = GetDCEx(up, null_mut(), DCX_CACHE);
        BitBlt(dc, at.x, at.y + by.max(0), r.right - r.left, r.bottom - r.top - by.abs(), dc, at.x, at.y + (-by).max(0), SRCCOPY);
        ReleaseDC(up, dc);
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
pub fn alpha(pixels: &mut [u32], through: &[u32], kept: u32) { frosted(pixels, through, kept & 0xFFFF, if kept == ASKS { 0 } else { veil() }) }
fn frosted(pixels: &mut [u32], through: &[u32], kept: u32, veil: u32) {
    thread_local!(static WAYS: std::cell::RefCell<Vec<Ways>> = const { std::cell::RefCell::new(vec![]) });
    WAYS.with_borrow_mut(|all| {
        // The bars and the page take turns, line by line.
        let at = all.iter().position(|w| w.is(through, kept, veil)).unwrap_or_else(|| {
            if all.len() >= 8 { all.remove(0); }
            all.push(Ways::new(through, kept, veil));
            all.len() - 1
        });
        all[at].go(pixels);
    });
}
/// Colours this far apart have nothing to do with each other: about as far as a text is from its ground. Nearer, and the
/// edges of letters would be solid while they are still dark, which is seen as a rough seam around them.
const FAR: usize = 200;
/// What becomes of a pixel, worked out beforehand for each distance from a colour that is see-through: a photograph has as many colours
/// as pixels, and a large window millions of those.
struct Ways {
    from: (Vec<u32>, u32, u32),
    /// The colours as red, green and blue.
    near: Vec<[i32; 3]>,
    /// For each of them and each distance: how solid, what goes off each channel, and the frost.
    steps: Vec<[(u32, [u32; 3], u32); FAR + 1]>,
}
impl Ways {
    fn is(&self, through: &[u32], kept: u32, veil: u32) -> bool { self.from.1 == kept && self.from.2 == veil && self.from.0 == through }
    fn new(through: &[u32], kept: u32, veil: u32) -> Ways {
        let part = |c: u32, s: u32| c >> s & 0xFF;
        let near: Vec<[i32; 3]> = through.iter().map(|c| [0, 8, 16].map(|s| part(*c, s) as i32)).collect();
        let step = |c: &[i32; 3], far: usize| {
            // how much is missing for a solid pixel, of 255
            let open = (255 - kept.min(255)) * (FAR - far) as u32 / FAR as u32;
            // the frost is behind what is painted, so there is only as much of it as of the glass
            (255 - open, c.map(|c| (c as u32 * open + 127) / 255), white(open * veil / 255))
        };
        let steps = near.iter().map(|c| std::array::from_fn(|far| step(c, far))).collect();
        Ways { from: (through.to_vec(), kept, veil), near, steps }
    }
    #[inline]
    fn one(&self, rgb: u32) -> u32 {
        let [r, g, b] = [rgb >> 16 & 0xFF, rgb >> 8 & 0xFF, rgb & 0xFF];
        let (mut at, mut far) = (usize::MAX, usize::MAX);
        for (i, c) in self.near.iter().enumerate() {
            let d = (r as i32 - c[0]).abs().max((g as i32 - c[1]).abs()).max((b as i32 - c[2]).abs()) as usize;
            if d < far { (at, far) = (i, d); }
        }
        if far >= FAR { return 0xFF00_0000 | rgb; }
        let (a, off, frost) = &self.steps[at][far];
        let mixed = |v: u32, off: u32| v.saturating_sub(off).min(*a);
        (a << 24 | mixed(r, off[0]) << 16 | mixed(g, off[1]) << 8 | mixed(b, off[2])) + frost
    }
    fn go(&self, pixels: &mut [u32]) {
        // Whole areas have one colour: those are passed in steps of eight.
        let (mut at, n) = (0, pixels.len());
        while at < n {
            let was = pixels[at];
            let mut to = at + 1;
            while to + 8 <= n && pixels[to..to + 8] == [was; 8] { to += 8; }
            while to < n && pixels[to] == was { to += 1; }
            let is = self.one(was & 0x00FF_FFFF);
            if to == at + 1 { pixels[at] = is } else { pixels[at..to].fill(is) }
            at = to;
        }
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
            let how = (zones.iter().map(|z| (z.0.left, z.0.top, z.0.right, z.0.bottom, z.1)).collect::<Vec<_>>(), through.iter().copied().chain([veil()]).collect::<Vec<_>>());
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
            if let Some(r) = meet(&seen, &whole) {
                let was = SaveDC(to);
                for f in backs(to, pixels, size) { ExcludeClipRect(to, f.left, f.top, f.right, f.bottom); }
                BitBlt(to, r.left, r.top, r.right - r.left, r.bottom - r.top, self.dc, r.left, r.top, SRCCOPY);
                RestoreDC(to, was);
            }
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
    fn a_window_says_which_glass_it_has_however_strong_its_blur_is() {
        assert_eq!(sort(glass_kind()), 2, "nobody has chosen anything: smooth");
        for much in [0, 20, 50, 100] { assert_eq!((sort(1 | much << 8), sort(2 | much << 8)), (1, 2)); }
    }
    #[test]
    fn frost_lies_on_the_glass_and_not_on_what_is_painted() {
        let ground = 0x0020_2020;
        let all = |kept, veil| { let mut p = [ground, 0x00FF_FFFF, 0x0040_4040]; frosted(&mut p, &[ground], kept, veil); p };
        let (none, some) = (all(120, 0), all(120, 128));
        assert_eq!(some[1], 0xFFFF_FFFF, "text stays as it is");
        assert!(some[0] >> 24 > none[0] >> 24 && some[0] & 255 > none[0] & 255 && some[0] >> 24 < 255, "{:x} {:x}", none[0], some[0]);
        assert_eq!(all(0, 128)[0], white(128), "a list lies on nothing but the frost");
        for kept in [0, 73, 200, 255] { for veil in [0, 40, 128] { for v in all(kept, veil) { assert!([16, 8, 0].iter().all(|s| (v >> s & 255) <= v >> 24), "{v:x}"); } } }
    }
    /// As it was worked out for each pixel by itself.
    fn slowly(rgb: u32, through: &[u32], kept: u32, veil: u32) -> u32 {
        const FAR: u32 = 200;
        let bgra = |c: u32| (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF);
        let part = |c: u32, s: u32| c >> s & 0xFF;
        let apart = |a: u32, b: u32| [16, 8, 0].into_iter().map(|s| part(a, s).abs_diff(part(b, s))).max().unwrap_or(0);
        let (near, far) = through.iter().map(|&c| (bgra(c), apart(bgra(c), rgb))).min_by_key(|c| c.1).unwrap_or((0, FAR));
        let open = (255 - kept.min(255)) * FAR.saturating_sub(far) / FAR;
        let a = 255 - open;
        let mixed = |s: u32| part(rgb, s).saturating_sub((part(near, s) * open + 127) / 255).min(a) << s;
        (a << 24 | mixed(16) | mixed(8) | mixed(0)) + white(open * veil / 255)
    }
    #[test]
    fn the_table_says_what_each_pixel_would_be_by_itself() {
        let mut seed = 7u32;
        let mut next = || { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); seed >> 8 };
        for (through, kept, veil) in [(vec![0x0020_2020, 0x0011_1a14], 0, 0), (vec![0x0020_2020], 180, 64), (vec![0x00F3_F5F9, 0x00FF_FFFF], 120, 190), (vec![], 90, 10)] {
            let all: Vec<u32> = (0..20_000).map(|i| if i % 3 == 0 { next() & 0x003F_3F3F } else { next() & 0x00FF_FFFF }).collect();
            let mut got = all.clone();
            frosted(&mut got, &through, kept, veil);
            for (p, g) in all.iter().zip(got) { assert_eq!(g, slowly(*p, &through, kept, veil), "{p:06x} {through:x?} {kept} {veil}"); }
        }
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
    fn every_step_of_the_tint_is_seen_and_the_usual_one_is_as_it_was() {
        // What 1.0.15 had for the bars, a list, the terminal and its menu, in a dark window and in a light one.
        assert_eq!([KEPT, LIST, 164, 234].map(|k| evenly(dimmed(meant(k)), USUAL)), [137, 189, 175, 237]);
        assert_eq!([KEPT, LIST, 164, 234].map(|k| evenly(meant(paper(k)), USUAL)), [165, 205, 194, 242]);
        for k in [KEPT, LIST, 164] {
            let all: Vec<i32> = (0..=10).map(|i| i32::from(evenly(dimmed(meant(k)), if i < 5 { USUAL * i as f32 / 5.0 } else { USUAL + 0.65 * (i - 5) as f32 / 5.0 }))).collect();
            let steps: Vec<i32> = all.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(steps.iter().all(|s| *s >= 12), "{steps:?}");
            assert!(all[0] < 16 && all[10] == 255, "{all:?}");
        }
    }
    #[test]
    fn a_list_covers_more_or_less_and_usually_as_much_as_it_was_meant() {
        assert_eq!((covered(200, 0.5), covered(200, 1.0), covered(200, 0.0)), (200, 255, 8));
        assert!(covered(200, 0.3) < 200 && covered(200, 0.7) > 200);
    }
    #[test]
    fn a_field_lies_on_what_is_around_it() {
        let back = 0xA012_1416;
        assert_eq!(on_back(0x0020_2020, 0x0020_2020, back), back, "its ground is not seen");
        assert_eq!(on_back(0x00FF_FFFF, 0x0020_2020, back), 0xFFFF_FFFF, "letters are whole");
        for v in (0x20..=0xFFu32).step_by(7) {
            let p = on_back(v * 0x0001_0101, 0x0020_2020, back);
            assert!([16, 8, 0].iter().all(|s| (p >> s & 255) <= p >> 24), "{p:x}");
        }
    }
    #[test]
    fn a_dark_window_lets_less_through_than_was_meant_for_dark_things() {
        assert!([73u8, 120, 180].iter().all(|k| dimmed(*k) > *k && dimmed(*k) < 255) && dimmed(255) == 255);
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
