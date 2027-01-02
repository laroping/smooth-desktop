#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmFlush, DwmSetWindowAttribute};

// ---------- window frame ----------

/// Dark title bar in the bar's colours, rounded corners.
pub fn dark_title(h: HWND) {
    unsafe {
        let set = |attr: u32, v: i32| { DwmSetWindowAttribute(h, attr, &v as *const _ as _, 4); };
        set(20, !winrust_common::style::style().light() as i32); // immersive dark mode, except on the light style
        set(33, if winrust_common::style::style().square() { 1 } else { 2 }); // round corners, square in the terminal and tiling styles
        set(35, pal().bg as i32); // caption
        set(36, pal().text as i32); // caption text
        set(34, if winrust_common::frost::on(h) { -2 } else { pal().line as i32 }); // border; glass has none
        if winrust_common::caption::height(h) > 0 { winrust_common::caption::dress(h, pal().bg, pal().text); }
    }
}

/// The title bar of a small window that asks something, and glass where that was chosen. `fields` are its edit controls.
pub fn asks(h: HWND, fields: &[HWND]) {
    dark_title(h);
    winrust_common::frost::ask(h);
    if winrust_common::frost::on(h) {
        for f in fields { winrust_common::frost::field(*f, true, pill(), pal().bg, winrust_common::frost::ASKS); }
    }
}
/// The finished picture of such a window, before it is put on the screen.
pub(crate) unsafe fn asked(h: HWND, dc: HDC, r: RECT) {
    if winrust_common::frost::on(h) { winrust_common::frost::retouch(dc, r, &[pal().bg], winrust_common::frost::ASKS); }
}

/// Shows a new window with `show`, but on screen only once it is painted: Windows puts a window up at once, and until its
/// first WM_PAINT what it had at its first size is plain white (#2552). Painting right after `show` is still too late now and
/// then; a cloaked window counts as visible, so it can paint before anyone sees it. Of its opening animation Windows then only
/// shows how the window grows, so that it comes out of nothing is up to us.
pub fn show_painted(h: HWND, show: impl FnOnce()) {
    unsafe {
        let cloak = |on: i32| { DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, &on as *const _ as _, 4); };
        cloak(1);
        show();
        super::list_draw::seen_from_now(); // painted as it begins, and not as far as it would be by now
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
        super::list_draw::seen_from_now();
        if winrust_common::frost::on(h) {
            let lists = ST.with(|c| c.try_borrow().map_or([ptr::null_mut(); 2], |s| [s.main_list, s.glist]));
            for l in lists.into_iter().filter(|l| !l.is_null() && IsWindowVisible(*l) != 0) { super::list_proc::ground(l); }
        }
        let fades = animates() && SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_LAYERED as i32) >= 0 && SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA) != 0;
        // The layers in it have not painted anything that is still there, see `layers`. So they do that before anybody
        // sees the window. One that the bar hides is not seen anyway.
        let (mut c, mut a, mut how) = (0, 0u8, 0);
        let again = !fades && winrust_common::frost::on(h) && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0;
        let hides = again && GetPropW(h, winrust_common::veil::MARK).is_null() && GetLayeredWindowAttributes(h, &mut c, &mut a, &mut how) != 0 && (a, how) == (255, LWA_ALPHA);
        if hides { SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA); }
        cloak(0);
        if again { layers(h); }
        if hides {
            DwmFlush();
            SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        }
        if fades { fade_in(h); } else if winrust_common::frost::on(h) { winrust_common::depth::soon(h); }
    }
}

/// The layers in a window are painted. To paint the window and all that is in it does not reach them, and when it is shown, too, nobody asks
/// them to: where they are there would be a hole.
pub(crate) unsafe fn layers(h: HWND) { EnumChildWindows(h, Some(layer), 0); }
unsafe extern "system" fn layer(c: HWND, _: LPARAM) -> i32 {
    if GetWindowLongW(c, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0 && IsWindowVisible(c) != 0 {
        RedrawWindow(c, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN | RDW_UPDATENOW);
    }
    1
}

/// Are windows to open with the animation of Windows, and not out of the bar?
unsafe fn animates() -> bool {
    if winrust_common::home::look().is_some_and(|l| l.flies) { return false; }
    let mut a = ANIMATIONINFO { cbSize: size_of::<ANIMATIONINFO>() as u32, iMinAnimate: 0 };
    SystemParametersInfoW(SPI_GETANIMATION, a.cbSize, &mut a as *mut _ as _, 0) != 0 && a.iMinAnimate != 0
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
        winrust_common::frost::again(h);
    });
}

/// Dark context menus / scrollbars for the whole process (uxtheme's unnamed exports 135 and 136). Missing = stays light.
pub fn dark_mode() {
    winrust_common::style::menus();
}

/// The WinRust style changed (the topbar's broadcast): the lists take the new colours and font, everything repaints.
pub unsafe fn restyle(h: HWND) {
    unsafe extern "system" fn each(c: HWND, _: LPARAM) -> i32 {
        let mut cls = [0u16; 32];
        let n = GetClassNameW(c, cls.as_mut_ptr(), 32).max(0) as usize;
        if String::from_utf16_lossy(&cls[..n]) == "SysListView32" {
            style_list(c);
        }
        1
    }
    NEW_W.set(0); // the New button is measured again with the new style's font
    let old_brush = BRUSH.replace(0);
    if old_brush != 0 { DeleteObject(old_brush as HGDIOBJ); }
    let (a, b) = FONTS.replace((0, 0)); // keep old fonts alive until the controls switch to their replacements
    let (list, glist, edit) = ST.with_borrow(|s| (s.main_list, s.glist, s.edit));
    if list.is_null() { EnumChildWindows(h, Some(each), 0); } // Recycle Bin owns its controls
    else {
        style_browser_list(list, edit);
        measure_columns(list, false);
        if ST.with_borrow(|s| s.thumbs && !s.grouped_icons) { if !viewmode::list() { thumb_spacing(list); } InvalidateRect(list, ptr::null(), 1); }
        if !glist.is_null() {
            style_browser_list(glist, edit);
            // a new style or DPI changes the row height (and the border's colour): re-fit the date group boxes
            resize_group_images();
            if ST.with_borrow(|s| s.grouped_icons) { thumb_spacing(glist); fit_group_metrics(glist); InvalidateRect(glist, ptr::null(), 0); }
        }
    }
    for f in [a, b].into_iter().filter(|&f| f != 0) {
        DeleteObject(f as HGDIOBJ);
    }
    dark_title(h);
    dark_mode();
    if !list.is_null() && !crate::desk() { let cr = crate::split::client(h); super::nav_layout::layout_nav_and_list(cr.right, cr.bottom); } // with glass now, or without
    // the window class was registered with the old background brush (shows while a pane resizes)
    let old = SetClassLongPtrW(h, GCLP_HBRBACKGROUND, CreateSolidBrush(pal().bg) as isize);
    DeleteObject(old as HGDIOBJ);
    RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
}

/// Dark list: themed scrollbars and header, own colours and font, taller rows.
pub fn style_list(list: HWND) {
    style_list_with_font(list, font(14, 400, ui_face()));
}

pub fn style_browser_list(list: HWND, edit: HWND) {
    let (body, _) = list_fonts();
    style_list_with_font(list, body);
    unsafe {
        SendMessageW(edit, WM_SETFONT, body as usize, 1);
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        if !hdr.is_null() { SetWindowSubclass(hdr, Some(hdr_sub), 2, 0); } // divider drags go through `resize_column`
    }
}

pub(crate) fn style_list_with_font(list: HWND, body: isize) {
    unsafe {
        let light = winrust_common::style::style().light(); // the dark scrollbar theme on a light list was #547
        SetWindowTheme(list, w(if light { "Explorer" } else { "DarkMode_Explorer" }).as_ptr(), ptr::null());
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        SetWindowTheme(hdr, w(if light { "ItemsView" } else { "DarkMode_ItemsView" }).as_ptr(), ptr::null());
        for (m, c) in [(LVM_SETBKCOLOR, listbg()), (LVM_SETTEXTBKCOLOR, listbg()), (LVM_SETTEXTCOLOR, pal().text)] { SendMessageW(list, m, 0, c as isize); }
        SendMessageW(list, WM_SETFONT, body as usize, 1);
        row_height(list, SendMessageW(list, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize);
        SetWindowSubclass(list, Some(list_sub), 1, 0); // paints the column header (the theme alone leaves it dim)
    }
}
