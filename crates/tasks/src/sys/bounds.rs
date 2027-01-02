//! Where a window is and where to put one, in logical pixels, without nwg's `position()`, `size()`, `set_position()` and
//! `set_size()`: in native-windows-gui 1.0.13 each of them takes the screen DC to read the DPI and never releases it, so every
//! call costs a GDI object, and Windows gives a process 10,000 of them.
use winapi::shared::windef::{HWND, RECT};
use winapi::um::{winbase::MulDiv, winuser::*};

fn dpi(scale: f64) -> i32 {
    (scale * f64::from(USER_DEFAULT_SCREEN_DPI)).round() as i32
}

/// Rounded in whole numbers, as nwg does: a saved position means the same as before.
fn logical(v: i32, scale: f64) -> i32 {
    unsafe { MulDiv(v, USER_DEFAULT_SCREEN_DPI, dpi(scale)) }
}

fn physical(v: i32, scale: f64) -> i32 {
    unsafe { MulDiv(v, dpi(scale), USER_DEFAULT_SCREEN_DPI) }
}

/// The corner of a top-level window on the screen and the size of its client area, as a new window has to be told. One that is
/// maximised or small: where it goes back to.
pub fn bounds(h: HWND, scale: f64) -> ((i32, i32), (u32, u32)) {
    unsafe {
        let mut outer: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut outer);
        if IsIconic(h) != 0 || IsZoomed(h) != 0 {
            let mut p: WINDOWPLACEMENT = std::mem::zeroed();
            p.length = size_of::<WINDOWPLACEMENT>() as u32;
            let mut m: MONITORINFO = std::mem::zeroed();
            m.cbSize = size_of::<MONITORINFO>() as u32;
            if GetWindowPlacement(h, &mut p) != 0 && GetMonitorInfoW(MonitorFromRect(&p.rcNormalPosition, MONITOR_DEFAULTTONEAREST), &mut m) != 0 {
                outer = p.rcNormalPosition; // counted from the corner of the work area
                OffsetRect(&mut outer, m.rcWork.left - m.rcMonitor.left, m.rcWork.top - m.rcMonitor.top);
            }
        }
        // With our title bar and with glass the client area reaches further than that of a window of Windows. Counted like that, the
        // window would be larger each time it is opened.
        let mut frame: RECT = std::mem::zeroed();
        AdjustWindowRectEx(&mut frame, GetWindowLongW(h, GWL_STYLE) as u32, 0, GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let l = |v| logical(v, scale);
        ((l(outer.left), l(outer.top)), (l(outer.right - outer.left - (frame.right - frame.left)).max(0) as u32, l(outer.bottom - outer.top - (frame.bottom - frame.top)).max(0) as u32))
    }
}

/// Does it fill its screen, or will it when it is back from the taskbar?
pub fn maximized(h: HWND) -> bool {
    unsafe {
        let mut p: WINDOWPLACEMENT = std::mem::zeroed();
        p.length = size_of::<WINDOWPLACEMENT>() as u32;
        IsZoomed(h) != 0 || IsIconic(h) != 0 && GetWindowPlacement(h, &mut p) != 0 && p.flags & WPF_RESTORETOMAXIMIZED != 0
    }
}

/// Puts a control at this corner of its parent, with this size.
pub fn place(h: HWND, scale: f64, corner: (i32, i32), size: (i32, i32)) {
    let p = |v| physical(v, scale);
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOCOPYBITS;
    unsafe { SetWindowPos(h, std::ptr::null_mut(), p(corner.0), p(corner.1), p(size.0), p(size.1), flags) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use native_windows_gui as nwg;
    use std::ptr::{null, null_mut};
    use winapi::{shared::ntdef::HANDLE, um::processthreadsapi::GetCurrentProcess};

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetGuiResources(process: HANDLE, kind: u32) -> u32;
    }

    /// An edit box in a message-only window: never on screen.
    fn with_edit(test: impl FnOnce(HWND, HWND)) {
        let class = |s: &str| super::super::wide(s);
        unsafe {
            let parent = CreateWindowExW(0, class("STATIC").as_ptr(), null(), 0, 0, 0, 300, 100, HWND_MESSAGE, null_mut(), null_mut(), null_mut());
            let edit = CreateWindowExW(0, class("EDIT").as_ptr(), null(), WS_CHILD, 0, 0, 0, 0, parent, null_mut(), null_mut(), null_mut());
            assert!(!parent.is_null() && !edit.is_null());
            test(parent, edit);
            DestroyWindow(parent);
        }
    }

    #[test]
    fn reading_and_placing_leave_no_gdi_objects_behind() {
        // in a child: the count is of the whole process, and other tests draw at the same time
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "sys::bounds::tests::gdi_objects_child"])
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    #[ignore = "run by reading_and_placing_leave_no_gdi_objects_behind"]
    fn gdi_objects_child() {
        with_edit(|parent, edit| {
            let objects = || unsafe { GetGuiResources(GetCurrentProcess(), 0 /* GR_GDIOBJECTS */) };
            let round = |i| {
                place(edit, 1.0, (10, 7), (200 + i % 2, 20));
                bounds(parent, 1.0);
            };
            round(0); // what Windows makes once
            let before = objects();
            (1..=100).for_each(round);
            let after = objects();
            assert!(after < before + 10, "{before} -> {after}");
        });
    }

    #[test]
    fn a_window_is_as_large_as_the_last_time_however_often_it_is_opened() {
        unsafe {
            let style = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;
            let mut r = RECT { left: 0, top: 0, right: 859, bottom: 734 };
            AdjustWindowRectEx(&mut r, style, 0, 0);
            let h = CreateWindowExW(0, super::super::wide("STATIC").as_ptr(), null(), style, 150, 60, r.right - r.left, r.bottom - r.top, null_mut(), null_mut(), null_mut(), null_mut());
            assert_eq!(bounds(h, 1.0), ((150, 60), (859, 734)));
            // our title bar is in the client area, and that is not to be counted
            winrust_common::caption::dress(h.cast(), 0, 0x00FF_FFFF);
            assert_eq!((bounds(h, 1.0), maximized(h)), (((150, 60), (859, 734)), false));
            DestroyWindow(h);
        }
    }

    #[test]
    fn a_control_lands_where_nwg_puts_it() {
        with_edit(|_, edit| {
            let rect = || unsafe {
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(edit, &mut r);
                (r.left, r.top, r.right, r.bottom)
            };
            let scale = nwg::scale_factor();
            let mut theirs = nwg::TextInput::default();
            theirs.handle = nwg::ControlHandle::Hwnd(edit);
            theirs.set_position(13, 7);
            theirs.set_size(241, 21);
            let nwgs = rect();
            place(edit, scale, (0, 0), (1, 1));
            place(edit, scale, (13, 7), (241, 21));
            assert_eq!(rect(), nwgs);
            assert_eq!(bounds(edit, scale).1, theirs.size());
        });
    }

    #[test]
    fn halves_round_away_from_zero_at_every_scale() {
        for (scale, logic, phys) in [(1.25, 10, 13), (1.25, -10, -13), (1.5, 7, 11), (1.5, -211, -317), (1.75, 6, 11), (98.0 / 96.0, 24, 25)] {
            assert_eq!(physical(logic, scale), phys, "{logic} at {scale}");
        }
        for (scale, phys, logic) in [(1.25, 1101, 881), (1.25, -211, -169), (1.5, 1333, 889), (1.5, -7, -5), (2.0, 3, 2), (2.0, -3, -2)] {
            assert_eq!(logical(phys, scale), logic, "{phys} at {scale}");
        }
    }
}
