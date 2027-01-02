//! Wallpaper Engine (Windows 10) anchor pair, adopted wallpaper host and the stand-in DefView wndproc;
//! used by `wallpaper.rs`.

use crate::*;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BLENDFUNCTION, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetLayeredWindowAttributes, ULW_ALPHA, UpdateLayeredWindow};

thread_local! {
    /// Top-level anchor pair for Wallpaper Engine on Windows 10: a `WorkerW` holding a `SHELLDLL_DefView`
    /// child (`w_host`), immediately followed down the top-level Z order by another tall `WorkerW` (`w_wall`).
    /// WE's Win10 attach callback checks `FindWindowExW(NULL, w_host, "WorkerW")` and rejects any `w_wall`
    /// shorter than 257px, so nothing (e.g. ShellAppRuntime's 37px `WorkerW`s) may sit between them.
    static WPE_HOST: Cell<isize> = const { Cell::new(0) };
    static WPE_WALL: Cell<isize> = const { Cell::new(0) };
    pub(super) static WPE_ADOPTED: Cell<isize> = const { Cell::new(0) }; // the wallpaper host reparented under rs-desktop
    static WPE_EMPTY: Cell<bool> = const { Cell::new(false) }; // that host had no window in it at the last check
    static WPE_PAINTED_RECT: Cell<Option<(i32, i32, i32, i32)>> = const { Cell::new(None) };
}

const WS_EX_NOACTIVATE_U: u32 = 0x0800_0000;
const WS_EX_TRANSPARENT_U: u32 = 0x0000_0020;
const MIN_WPE_W: i32 = 64;
const MIN_WPE_H: i32 = 300;

/// Give an anchor a ULW surface made of pure alpha-0 pixels (not just LWA_ALPHA constant alpha). WE's attach code and
/// window style churn can clear SetLayeredWindowAttributes flags, which turns a plain layered window into an opaque black
/// sheet; a ULW alpha-0 surface stays invisible unless someone replaces the ULW surface itself.
unsafe fn paint_wpe_transparent(hwnd: HWND) -> bool {
    if hwnd.is_null() || IsWindow(hwnd) == 0 { return false; }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex & WS_EX_LAYERED == 0 {
        SetWindowLongW(hwnd, GWL_EXSTYLE, (ex | WS_EX_LAYERED) as i32);
        SetWindowPos(hwnd, ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    let w = (r.right - r.left).max(MIN_WPE_W);
    let h = (r.bottom - r.top).max(MIN_WPE_H);
    let scr = GetDC(ptr::null_mut());
    let dc = CreateCompatibleDC(scr);
    let mut bits: *mut core::ffi::c_void = ptr::null_mut();
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h; // top-down
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
    let mut ok = false;
    if !bmp.is_null() {
        if !bits.is_null() { ptr::write_bytes(bits as *mut u8, 0, (w as usize) * (h as usize) * 4); }
        let old = SelectObject(dc, bmp as _);
        let dst = POINT { x: r.left, y: r.top };
        let sz = windows_sys::Win32::Foundation::SIZE { cx: w, cy: h };
        let src = POINT { x: 0, y: 0 };
        let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        ok = UpdateLayeredWindow(hwnd, scr, &dst, &sz, dc, &src, 0, &bf, ULW_ALPHA) != 0;
        SelectObject(dc, old);
        DeleteObject(bmp as _);
    }
    DeleteDC(dc);
    ReleaseDC(ptr::null_mut(), scr);
    ok
}

/// True when an anchor lost its ULW alpha-0 surface (WS_EX_LAYERED cleared, switched to LWA_ALPHA, moved, or resized).
unsafe fn needs_wpe_transparent(hwnd: HWND) -> bool {
    if hwnd.is_null() || IsWindow(hwnd) == 0 { return false; }
    let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if ex & WS_EX_LAYERED == 0 { return true; }
    // GetLayeredWindowAttributes succeeds only when SetLayeredWindowAttributes was used instead of ULW.
    if GetLayeredWindowAttributes(hwnd, ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) != 0 { return true; }
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(hwnd, &mut r);
    let cur = (r.left, r.top, (r.right - r.left).max(MIN_WPE_W), (r.bottom - r.top).max(MIN_WPE_H));
    WPE_PAINTED_RECT.get() != Some(cur)
}

/// Anchor pair is WS_VISIBLE (so WE's visibility checks and GetWindowRect pass) yet alpha-0 layered +
/// WS_EX_TRANSPARENT: 100% see-through and click-through on screen until w_wall is folded into rs-desktop.
unsafe fn place_wpe_pair_bottom(host: HWND, wall: HWND) {
    let (vx, vy, vw, vh) = virt();
    let (w, h) = (vw.max(MIN_WPE_W), vh.max(MIN_WPE_H));
    SetWindowPos(host, HWND_BOTTOM, vx, vy, vw, h, SWP_NOACTIVATE);
    SetWindowPos(wall, HWND_BOTTOM, vx, vy, vw, h, SWP_NOACTIVATE);
    if paint_wpe_transparent(host) && paint_wpe_transparent(wall) {
        WPE_PAINTED_RECT.set(Some((vx, vy, w, h)));
    } else {
        WPE_PAINTED_RECT.set(None);
    }
    // ULW resets the window rect to psize at dst; re-assert bottom Z order (host then wall -> wall directly below host).
    SetWindowPos(host, HWND_BOTTOM, vx, vy, vw, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    SetWindowPos(wall, HWND_BOTTOM, vx, vy, vw, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

unsafe fn create_wpe_pair() {
    let inst = GetModuleHandleW(ptr::null());
    let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE_U | WS_EX_TRANSPARENT_U | WS_EX_LAYERED;
    let host = CreateWindowExW(ex, w("WorkerW").as_ptr(), w("rs-wpe-host").as_ptr(),
        WS_POPUP | WS_VISIBLE, 0, 0, 64, 64, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
    if host.is_null() { return; }
    let wall = CreateWindowExW(ex, w("WorkerW").as_ptr(), w("rs-wpe-wall").as_ptr(),
        WS_POPUP | WS_VISIBLE, 0, 0, 64, 64, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
    if wall.is_null() { DestroyWindow(host); return; }
    CreateWindowExW(0, w("SHELLDLL_DefView").as_ptr(), ptr::null(), WS_CHILD, 0, 0, 64, 64, host, 0 as _, inst, ptr::null());
    SetLayeredWindowAttributes(host, 0, 0, LWA_ALPHA);
    SetLayeredWindowAttributes(wall, 0, 0, LWA_ALPHA);
    place_wpe_pair_bottom(host, wall);
    // A host left from an earlier pair would be found first, and what follows it is not the new wall.
    let old = WPE_HOST.replace(host as isize) as HWND;
    if !old.is_null() && IsWindow(old) != 0 { DestroyWindow(old); }
    WPE_WALL.set(wall as isize);
}

/// Called when a program asks for a place behind the icons. The wall that was folded in is no longer found by WE, which looks
/// at top level only. With no window left in it, not even a hidden one (WE hides its own for a moment between two wallpapers),
/// WE has been closed and started again: drop the wall, so that a new pair is made.
pub(super) unsafe fn drop_left_wall() {
    let wall = WPE_WALL.get() as HWND;
    if wall.is_null() || IsWindow(wall) == 0 || GetParent(wall).is_null() || !GetWindow(wall, GW_CHILD).is_null() { return; }
    DestroyWindow(wall);
    WPE_WALL.set(0);
    WPE_ADOPTED.set(0);
}

/// Once WE's wallpaper lives inside rs-desktop, the top-level rs-wpe-host anchor is an empty stand-in. Keep it hidden so
/// it can never drift above rs-desktop and paint a black sheet over both the wallpaper and the icons.
pub(super) unsafe fn hide_wpe_host() {
    let host = WPE_HOST.get() as HWND;
    if !host.is_null() && IsWindow(host) != 0 && IsWindowVisible(host) != 0 {
        ShowWindow(host, SW_HIDE);
    }
}

pub(super) unsafe fn ensure_wpe_pair() {
    let host = WPE_HOST.get() as HWND;
    let wall = WPE_WALL.get() as HWND;
    if !wall.is_null() && IsWindow(wall) != 0 {
        if !GetParent(wall).is_null() {
            // w_wall was already folded into rs-desktop: never create a second pair over it just because WE briefly
            // hid its child window (e.g. while switching wallpapers). Keep the empty top-level host hidden.
            hide_wpe_host();
            return;
        }
        if !host.is_null() && IsWindow(host) != 0 {
            if GetWindow(host, GW_HWNDNEXT) != wall {
                place_wpe_pair_bottom(host, wall);
                return;
            }
            // Only re-upload the ULW alpha-0 surface if style/LWA/size actually drifted instead of churning DIBs every 2s.
            if needs_wpe_transparent(host) || needs_wpe_transparent(wall) {
                place_wpe_pair_bottom(host, wall);
            }
            return;
        }
        DestroyWindow(wall); // orphaned top-level wall without a valid host
        WPE_WALL.set(0);
    }
    create_wpe_pair();
}

unsafe fn has_wpe_content(wall: HWND) -> bool {
    if wall.is_null() || IsWindow(wall) == 0 { return false; }
    if !GetPropW(wall, w("WallpaperEngineParent").as_ptr()).is_null() { return true; }
    let mut c = GetWindow(wall, GW_CHILD);
    while !c.is_null() {
        if IsWindowVisible(c) != 0 { return true; }
        c = GetWindow(c, GW_HWNDNEXT);
    }
    false
}

/// Once WE has mounted a wallpaper into `w_wall`, move `w_wall` into `rs-desktop` just below the icon
/// list and above the static wallpaper `WorkerW`. `check_live` keeps the icon list ARGB-transparent so
/// the stack is: WE wallpaper (bottom) -> icons -> topbar, never covered by rs-desktop's static picture.
pub(super) unsafe fn adopt_wpe_wall(h: HWND, list: HWND) {
    let wall = WPE_WALL.get() as HWND;
    if wall.is_null() || IsWindow(wall) == 0 || !GetParent(wall).is_null() { return; }
    if !has_wpe_content(wall) { return; }
    if SetParent(wall, h).is_null() { return; }
    let style = GetWindowLongW(wall, GWL_STYLE) as u32;
    SetWindowLongW(wall, GWL_STYLE, ((style | WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS) & !(WS_POPUP | WS_CAPTION)) as i32);
    // make the folded-in wallpaper host opaque again so WE's renderer shows at full strength above the static picture
    let ex = GetWindowLongW(wall, GWL_EXSTYLE) as u32;
    SetWindowLongW(wall, GWL_EXSTYLE, (ex & !(WS_EX_LAYERED | WS_EX_TRANSPARENT_U)) as i32);
    SetWindowPos(wall, ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    WPE_ADOPTED.set(wall as isize);
    hide_wpe_host(); // the top-level anchor host is now an empty stand-in: remove it from the screen entirely
    layout_wpe_wall(h, list);
}

unsafe fn in_front(a: HWND, mut b: HWND) -> bool {
    while !b.is_null() && b != a { b = GetWindow(b, GW_HWNDPREV); }
    b == a
}

pub(super) unsafe fn layout_wpe_wall(h: HWND, list: HWND) {
    let wall = WPE_ADOPTED.get() as HWND;
    if wall.is_null() || IsWindow(wall) == 0 || GetParent(wall) != h { return; }
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let (cw, ch) = (r.right, r.bottom);
    if IsWindowVisible(wall) == 0 { ShowWindow(wall, SW_SHOWNOACTIVATE); }
    // directly below the icon list, or below the view that takes the mouse there while the icons are hidden
    let view = FindWindowExW(h, ptr::null_mut(), w("SHELLDLL_DefView").as_ptr(), ptr::null());
    let mut after = if !view.is_null() && GetWindow(list, GW_HWNDNEXT) == view { view } else { list };
    // left empty it only shows the static picture: down to the static WorkerW, so that it covers no wallpaper of others
    let ww = super::WORKERW.get() as HWND;
    let empty = GetWindow(wall, GW_CHILD).is_null();
    // with a picture in it, any place between those two will do: FrameRust goes back in front of a WorkerW twice a second, and
    // the two would take turns for ever
    let stays = !WPE_EMPTY.replace(empty) && !empty && in_front(after, wall) && in_front(wall, ww);
    if empty && !ww.is_null() && IsWindow(ww) != 0 { after = GetWindow(ww, GW_HWNDPREV); }
    if !stays && !after.is_null() && after != wall && GetWindow(after, GW_HWNDNEXT) != wall {
        SetWindowPos(wall, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(wall, &mut wr);
    let mut tl = POINT { x: wr.left, y: wr.top };
    ScreenToClient(h, &mut tl);
    if tl.x != 0 || tl.y != 0 || (wr.right - wr.left) != cw || (wr.bottom - wr.top) != ch {
        SetWindowPos(wall, ptr::null_mut(), 0, 0, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE);
    }
    // WE's wallpaper renderer child (WPEVideoWallpaper / WPEDesktopCEFWindow ...) fills its host
    GetWindowRect(wall, &mut wr);
    let prefix: Vec<u16> = "WPE".encode_utf16().collect();
    let mut c = GetWindow(wall, GW_CHILD);
    while !c.is_null() {
        let mut cls = [0u16; 32];
        let n = GetClassNameW(c, cls.as_mut_ptr(), 32) as usize;
        if IsWindowVisible(c) != 0 && cls[..n].starts_with(&prefix) {
            let mut cr: RECT = std::mem::zeroed();
            GetWindowRect(c, &mut cr);
            if (cr.right - cr.left) != cw || (cr.bottom - cr.top) != ch || cr.left != wr.left || cr.top != wr.top {
                SetWindowPos(c, ptr::null_mut(), 0, 0, cw, ch, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        c = GetWindow(c, GW_HWNDNEXT);
    }
}

/// WndProc of the stand-in SHELLDLL_DefView child under `rs-desktop`. It exists only to catch mouse input over a live
/// wallpaper when our icon list is hidden, and to be findable by apps that look for a DefView under Progman. Plain
/// DefWindowProc drops WM_CONTEXTMENU (sent to DefView itself, never to Progman), which made right-clicking the desktop
/// over Wallpaper Engine do nothing (#1306). Forward menu requests to the real desktop window so desk::context_menu runs.
pub unsafe extern "system" fn defview_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_COMMAND if wp & 0xFFFF == super::under::TOGGLE_ICONS => {
            set_icons_hidden(!icons_hidden());
            return 0;
        }
        WM_ERASEBKGND => return 1,
        WM_SETCURSOR => {
            if (lp & 0xffff) as u32 == HTCLIENT {
                SetCursor(LoadCursorW(ptr::null_mut(), IDC_ARROW));
                return 1;
            }
        }
        WM_CONTEXTMENU => {
            let parent = GetParent(h);
            if !parent.is_null() {
                PostMessageW(parent, WM_CONTEXTMENU, h as WPARAM, lp);
            }
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, wp, lp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::wallpaper::{check_live, spawn_workerw, workerw_proc};
    use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, CreateDesktopW, OpenDesktopW, SetThreadDesktop};

    /// As Wallpaper Engine looks on Windows 10: the tall `WorkerW` right after the one that holds the view of the icons.
    unsafe fn place() -> HWND {
        let mut host = ptr::null_mut();
        loop {
            host = FindWindowExW(ptr::null_mut(), host, w("WorkerW").as_ptr(), ptr::null());
            if host.is_null() { return host; }
            if !FindWindowExW(host, ptr::null_mut(), w("SHELLDLL_DefView").as_ptr(), ptr::null()).is_null() {
                return FindWindowExW(ptr::null_mut(), host, w("WorkerW").as_ptr(), ptr::null());
            }
        }
    }
    unsafe fn hosts() -> usize {
        let (mut n, mut h) = (0, ptr::null_mut());
        loop {
            h = FindWindowExW(ptr::null_mut(), h, w("WorkerW").as_ptr(), w("rs-wpe-host").as_ptr());
            if h.is_null() { return n; }
            n += 1;
        }
    }

    unsafe fn make(class: &str, style: u32, parent: HWND) -> HWND {
        CreateWindowExW(0, w(class).as_ptr(), ptr::null(), style | WS_VISIBLE, 0, 0, 800, 600, parent, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null())
    }
    /// Runs `f` with our desktop and its list of icons, on a desktop of its own that is never shown.
    fn on_a_desktop(name: &'static str, f: unsafe fn(HWND, HWND)) {
        let d = unsafe { CreateDesktopW(w(name).as_ptr(), ptr::null(), ptr::null(), 0, 0x1000_0000, ptr::null()) };
        assert!(!d.is_null());
        let of_thread = d as isize;
        let run = std::thread::spawn(move || unsafe {
            assert!(SetThreadDesktop(of_thread as _) != 0);
            for (class, f) in [("Progman", DefWindowProcW as unsafe extern "system" fn(_, _, _, _) -> _), ("SHELLDLL_DefView", defview_proc), ("WorkerW", workerw_proc), ("SmoothTestLive", DefWindowProcW), ("WPEDesktopCEFWindow", DefWindowProcW)] {
                RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(f), hInstance: GetModuleHandleW(ptr::null()), lpszClassName: w(class).as_ptr(), ..std::mem::zeroed() });
            }
            let desk = make("Progman", WS_POPUP, ptr::null_mut());
            f(desk, make("SmoothTestLive", WS_CHILD, desk));
            DestroyWindow(desk);
        }).join();
        // only now: a desktop a thread still works on cannot be closed
        unsafe { CloseDesktop(d) };
        run.unwrap();
    }

    #[test]
    fn a_live_wallpaper_finds_its_place_again_after_it_was_closed() {
        on_a_desktop("smooth-test-live", |desk, list| unsafe {
            // It asks, finds its place and draws there: the place goes under the icons.
            spawn_workerw(desk);
            let first = place();
            assert!(!first.is_null());
            let picture = make("SmoothTestLive", WS_CHILD, first);
            check_live(desk, list);
            assert!(GetParent(first) == desk && GetWindow(list, GW_HWNDNEXT) == first);

            // Between two wallpapers its window is hidden for a moment. It keeps its place.
            ShowWindow(picture, SW_HIDE);
            spawn_workerw(desk);
            check_live(desk, list);
            assert!(IsWindow(picture) != 0 && GetParent(first) == desk);

            // Closed and started again, twice.
            let mut picture = picture;
            for _ in 0..2 {
                DestroyWindow(picture);
                check_live(desk, list);
                spawn_workerw(desk);
                let next = place();
                assert!(!next.is_null(), "no place for a wallpaper that is started again");
                assert_eq!(hosts(), 1, "an old host is found first, and what follows it is not the place");
                picture = make("SmoothTestLive", WS_CHILD, next);
                check_live(desk, list);
                assert!(GetParent(next) == desk && GetWindow(list, GW_HWNDNEXT) == next);
            }
        });
    }

    /// How often a window was given another place among its neighbours.
    static MOVED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    unsafe extern "system" fn counting(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if m == WM_WINDOWPOSCHANGING && (*(lp as *const WINDOWPOS)).flags & SWP_NOZORDER == 0 { MOVED.fetch_add(1, std::sync::atomic::Ordering::Relaxed); }
        workerw_proc(h, m, wp, lp)
    }
    #[test]
    fn the_place_of_a_live_wallpaper_stays_put_and_covers_nothing_once_it_is_empty() {
        on_a_desktop("smooth-test-empty", |desk, list| unsafe {
            let view = CreateWindowExW(WS_EX_LAYERED, w("SHELLDLL_DefView").as_ptr(), ptr::null(), WS_CHILD, 0, 0, 0, 0, desk, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
            let (.., vw, vh) = virt();
            SetWindowPos(desk, ptr::null_mut(), 0, 0, vw, vh, SWP_NOZORDER | SWP_NOACTIVATE);
            spawn_workerw(desk);
            let wall = place();
            let picture = make("WPEDesktopCEFWindow", WS_CHILD, wall);
            check_live(desk, list);
            assert!(GetParent(wall) == desk);

            // the icons are hidden: the view that takes the mouse comes between, and the next checks change nothing
            ShowWindow(list, SW_HIDE);
            check_live(desk, list);
            assert!(IsWindowVisible(view) != 0 && in_front(view, wall), "the picture takes the mouse");
            SetWindowLongPtrW(wall, GWLP_WNDPROC, counting as *const () as isize);
            for _ in 0..3 { check_live(desk, list); }
            assert!(in_front(view, wall));
            assert_eq!(MOVED.load(std::sync::atomic::Ordering::Relaxed), 0, "moved again at every check");

            // that of another program is there too. FrameRust looks twice a second and goes back in front of every WorkerW: no taking turns
            let other = make("SmoothTestLive", WS_CHILD, desk);
            let in_front_again = || if in_front(wall, other) { SetWindowPos(other, view, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); };
            SetWindowPos(other, view, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            for _ in 0..10 { check_live(desk, list); in_front_again(); }
            assert_eq!(MOVED.load(std::sync::atomic::Ordering::Relaxed), 0, "two wallpapers take turns");

            // the first one is closed
            DestroyWindow(picture);
            check_live(desk, list);
            let still = super::super::WORKERW.get() as HWND;
            assert!(in_front(other, wall), "the empty place covers the other wallpaper");
            assert!(in_front(wall, still), "the next picture would be behind the static one");

            // another picture in it, and it is back
            make("SmoothTestLive", WS_CHILD, wall);
            check_live(desk, list);
            assert!(in_front(wall, other) && in_front(view, wall));
            in_front_again();
            MOVED.store(0, std::sync::atomic::Ordering::Relaxed);
            for _ in 0..10 { check_live(desk, list); in_front_again(); }
            assert_eq!(MOVED.load(std::sync::atomic::Ordering::Relaxed), 0, "two wallpapers take turns once one is back");
        });
    }

    /// The other program of the next test: this one again, with a window right on the desktop it is told.
    #[test]
    #[ignore = "started by a_wallpaper_of_others_right_on_the_desktop_is_seen"]
    fn other_program() {
        let desk = std::env::var("SMOOTH_TEST_DESK").unwrap().parse::<isize>().unwrap();
        std::thread::spawn(move || unsafe {
            let d = OpenDesktopW(w("smooth-test-other").as_ptr(), 0, 0, 0x1000_0000);
            assert!(!d.is_null() && SetThreadDesktop(d) != 0);
            let window = make("STATIC", WS_CHILD, desk as HWND);
            assert!(!window.is_null());
            let (vx, vy, vw, mut vh) = virt();
            // as a widget it leaves a strip of every screen free, the lowest one too
            if std::env::var_os("SMOOTH_TEST_WIDGET").is_some() { vh = crate::wall::monitors(vx, vy).iter().map(|m| m.bottom - m.top).min().unwrap() - 40; }
            // as FrameRust does it: behind the view
            let view = FindWindowExW(desk as HWND, ptr::null_mut(), w("SHELLDLL_DefView").as_ptr(), ptr::null());
            SetWindowPos(window, view, 0, 0, vw, vh, SWP_NOACTIVATE);
            println!("\nready");
            let mut m = std::mem::zeroed();
            while GetMessageW(&mut m, ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&m); }
        }).join().unwrap();
    }
    #[test]
    fn a_wallpaper_of_others_right_on_the_desktop_is_seen() {
        on_a_desktop("smooth-test-other", |desk, list| unsafe {
            use std::io::{BufRead, BufReader};
            let live = || { check_live(desk, list); desk_alpha::is_live() };
            let icons = |on: bool| { ShowWindow(list, if on { SW_SHOWNA } else { SW_HIDE }); live(); };
            let view = CreateWindowExW(WS_EX_LAYERED, w("SHELLDLL_DefView").as_ptr(), ptr::null(), WS_CHILD, 0, 0, 0, 0, desk, ptr::null_mut(), GetModuleHandleW(ptr::null()), ptr::null());
            make("STATIC", WS_CHILD, desk);
            // the icon list ends at the bar
            SetWindowPos(list, ptr::null_mut(), 0, 0, 800, 560, SWP_NOZORDER | SWP_NOACTIVATE);
            let beside_the_bar = || ChildWindowFromPointEx(desk, POINT { x: 400, y: 580 }, CWP_SKIPINVISIBLE);
            assert!(!live(), "a window of our own is not a wallpaper");
            for run in ["widget", "wallpaper", "the next", "one while the icons are hidden"] {
                let widget = run == "widget";
                let mut other = std::process::Command::new(std::env::current_exe().unwrap());
                other.args(["--exact", "desk::wallpaper_we::tests::other_program", "--ignored", "--nocapture"])
                    .env("SMOOTH_TEST_DESK", (desk as isize).to_string()).stdout(std::process::Stdio::piped());
                if widget { other.env("SMOOTH_TEST_WIDGET", "1"); }
                let mut other = other.spawn().unwrap();
                let out = BufReader::new(other.stdout.take().unwrap());
                // Its window is a child of ours: messages have to be answered while it is made.
                let said = std::thread::spawn(move || out.lines().map_while(Result::ok).any(|l| l == "ready"));
                let mut m = std::mem::zeroed();
                while !said.is_finished() { while PeekMessageW(&mut m, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); } std::thread::sleep(std::time::Duration::from_millis(10)); }
                let (ready, seen) = (said.join().unwrap(), live());
                let wall = GetWindow(view, GW_HWNDNEXT);
                let in_front = |a: HWND| { let mut h = wall; while !h.is_null() && h != a { h = GetWindow(h, GW_HWNDPREV); } h == a };
                let order = in_front(list);
                // the mouse must not reach it there: the two programs would hand it to each other without end
                let strip = beside_the_bar() == view;
                // with the icons hidden the view takes the mouse, and when they are back it lies behind them
                icons(false);
                let (taken, above) = (IsWindowVisible(view) != 0, in_front(view));
                icons(true);
                let (stays, back) = (IsWindowVisible(view) != 0, in_front(list));
                if run == "the next" { icons(false); }
                let _ = other.kill();
                let _ = other.wait();
                // one that leaves a strip of the screen free is a widget, and the icon list keeps the clicks there
                assert!(ready && seen != widget, "{run}: ready: {ready}, seen: {seen}");
                assert!(order && back, "{run}: covers the icons: {} at once, {} after they were hidden", !order, !back);
                assert!(taken != widget && above && stays != widget, "{run}: the view: {taken}, {above}, {stays}");
                assert!(strip != widget, "{run}: who gets the mouse beside the bar: the view: {strip}");
                assert!(!live() && IsWindowVisible(view) == 0);
            }
        });
    }
}
