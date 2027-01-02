//! The title bar of our windows, painted by ourselves: that of Windows has buttons of 46x29, newer programs 46x32.
//! It is the top of the client area, `height` tall: what is in the window begins below it. Moving, sizing, the window
//! menu, snap layouts, the shadow and the round corners are still those of Windows.
use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

/// The line at the top and the buttons, at 100 %.
const LINE: i32 = 1;
const BUTTON: (i32, i32) = (46, 32);
const ID: usize = 0x5344;

#[derive(Clone, Copy, Default)]
struct Look {
    bg: u32,
    text: u32,
    active: bool,
    hot: u32,
    pressed: u32,
    room: Option<Room>,
}
/// A window that has something of its own in its title bar, such as tabs, in the place of its name.
#[derive(Clone, Copy)]
pub struct Room {
    /// How high the bar is, at 100 %.
    pub height: i32,
    /// Draws into the picture of the bar. False: not now, and all of it waits.
    pub draw: unsafe fn(HWND, HDC) -> bool,
    /// Is a point (in the client area) for the window? Otherwise it moves the window, as everywhere in a title bar.
    pub takes: unsafe fn(HWND, i32, i32) -> bool,
}
/// Call it after `dress`.
pub fn give_room(h: HWND, room: Room) {
    LOOKS.with_borrow_mut(|l| l.entry(h as isize).or_default().room = Some(room));
}
thread_local! { static LOOKS: RefCell<HashMap<isize, Look>> = RefCell::new(HashMap::new()); }

fn look(h: HWND) -> Look {
    LOOKS.with_borrow(|l| l.get(&(h as isize)).copied().unwrap_or_default())
}
/// The colour of the title bar of `h`, which is that of the window.
pub(crate) fn ground(h: HWND) -> Option<u32> {
    LOOKS.with_borrow(|l| l.get(&(h as isize)).map(|l| l.bg))
}
/// Changes the look, and paints it when something is different.
fn change(h: HWND, f: impl FnOnce(&mut Look)) {
    let differs = LOOKS.with_borrow_mut(|l| {
        let it = l.entry(h as isize).or_default();
        let old = *it;
        f(it);
        (old.bg, old.text, old.active, old.hot, old.pressed) != (it.bg, it.text, it.active, it.hot, it.pressed)
    });
    if differs {
        unsafe { paint(h) };
    }
}

/// Takes over the title bar of `h`, or changes its colours (COLORREF).
pub fn dress(h: HWND, bg: u32, text: u32) {
    unsafe {
        let mut data = 0usize;
        if GetWindowSubclass(h, Some(proc), ID, &mut data) == 0 {
            LOOKS.with_borrow_mut(|l| l.insert(h as isize, Look { active: GetForegroundWindow() == h, ..Default::default() }));
            SetWindowSubclass(h, Some(proc), ID, 0);
            crate::veil::ready(h);
            SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
    change(h, |l| (l.bg, l.text) = (bg, text));
}

unsafe fn px(h: HWND, v: i32) -> i32 {
    unsafe { (v * GetDpiForWindow(h).max(96) as i32 + 48) / 96 }
}
/// The thickness of the edge that sizes the window. A maximized window has it outside the screen.
unsafe fn edge(h: HWND) -> i32 {
    unsafe {
        let dpi = GetDpiForWindow(h).max(96);
        GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
    }
}
/// How much of the client area the title bar takes, from its top. 0: this window has none of ours.
pub fn height(h: HWND) -> i32 {
    unsafe {
        let mut data = 0usize;
        if GetWindowSubclass(h, Some(proc), ID, &mut data) == 0 || !ours(h) {
            return 0;
        }
        px(h, look(h).room.map_or(BUTTON.1, |r| r.height)) + if IsZoomed(h) != 0 { 0 } else { px(h, LINE) }
    }
}
/// Not in full screen, where the window has no title bar, and not as an icon.
unsafe fn ours(h: HWND) -> bool {
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION }
}
/// The buttons in the client area, from the left.
unsafe fn buttons(h: HWND, width: i32) -> [(u32, RECT); 3] {
    unsafe {
        let (bottom, w, tall, right) = (height(h), px(h, BUTTON.0), px(h, look(h).room.map_or(BUTTON.1, |r| r.height)), width);
        [HTMINBUTTON, HTMAXBUTTON, HTCLOSE].map(|hit| {
            let i = match hit { HTMINBUTTON => 3, HTMAXBUTTON => 2, _ => 1 };
            (hit, RECT { left: right - i * w, top: bottom - tall, right: right - (i - 1) * w, bottom })
        })
    }
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let part = |s: u32| {
        let (x, y) = ((a >> s & 255) as f32, (b >> s & 255) as f32);
        ((x + (y - x) * t).round() as u32) << s
    };
    part(0) | part(8) | part(16)
}

unsafe fn font(name: &str, size: i32, quality: u32) -> HFONT {
    let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
    unsafe { CreateFontW(-size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, quality, 0, name.as_ptr()) }
}
unsafe fn icon(h: HWND) -> HICON {
    unsafe {
        for which in [ICON_SMALL, ICON_SMALL2, ICON_BIG] {
            let i = SendMessageW(h, WM_GETICON, which as usize, 0);
            if i != 0 {
                return i as HICON;
            }
        }
        GetClassLongPtrW(h, GCLP_HICONSM) as HICON
    }
}

/// Is a part of the title bar to be painted? Ask before the rest of the window is.
pub fn waits(h: HWND) -> bool {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetUpdateRect(h, &mut r, 0) != 0 && r.top < height(h)
    }
}
/// For a window that does not hand on that it is painted: now, after the rest of it.
pub fn painted(h: HWND) { unsafe { paint(h) } }
unsafe fn paint(h: HWND) {
    unsafe {
        if !ours(h) || IsWindowVisible(h) == 0 {
            return;
        }
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(h, &mut cr);
        let (w, tall) = (cr.right, height(h));
        if w <= 0 || tall <= 0 || IsIconic(h) != 0 {
            return;
        }
        let l = look(h);
        let dc = GetDC(h);
        let mem = CreateCompatibleDC(dc);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bmp.is_null() {
            let old = SelectObject(mem, bmp as HGDIOBJ);
            let fill = |r: &RECT, c: u32| {
                SetBkColor(mem, c);
                ExtTextOutW(mem, 0, 0, ETO_OPAQUE, r, null(), 0, null());
            };
            fill(&RECT { left: 0, top: 0, right: w, bottom: tall }, l.bg);
            SetBkMode(mem, TRANSPARENT as i32);
            let ink = if l.active { l.text } else { mix(l.bg, l.text, 0.55) };
            let all = buttons(h, w);
            let f = font("Segoe Fluent Icons", px(h, 10), ANTIALIASED_QUALITY as u32);
            let before = SelectObject(mem, f as HGDIOBJ);
            // Windows 10 has the same signs under another name
            let mut face = [0u16; 32];
            let n = GetTextFaceW(mem, 32, face.as_mut_ptr()).max(1) as usize;
            let f = if String::from_utf16_lossy(&face[..n - 1]) == "Segoe Fluent Icons" { f } else {
                let other = font("Segoe MDL2 Assets", px(h, 10), ANTIALIASED_QUALITY as u32);
                SelectObject(mem, other as HGDIOBJ);
                DeleteObject(f as HGDIOBJ);
                other
            };
            for (hit, r) in all {
                let (r, hot, down) = (r, l.hot == hit, l.hot == hit && l.pressed == hit);
                let mut c = ink;
                // Up to the very edge, and not from where the sign has its middle: a line of the title bar would be left above.
                let ground = RECT { top: 0, ..r };
                if hot && hit == HTCLOSE {
                    fill(&ground, mix(0x001C_2BC4, l.bg, if down { 0.15 } else { 0.0 }));
                    c = 0x00FF_FFFF;
                } else if hot {
                    fill(&ground, mix(l.bg, l.text, if down { 0.07 } else { 0.105 }));
                    c = l.text;
                }
                SetTextColor(mem, c);
                let sign = [match hit { HTMINBUTTON => 0xE921u16, HTMAXBUTTON if IsZoomed(h) != 0 => 0xE923, HTMAXBUTTON => 0xE922, _ => 0xE8BB }];
                let mut r = r;
                DrawTextW(mem, sign.as_ptr(), 1, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
            }
            SelectObject(mem, before);
            DeleteObject(f as HGDIOBJ);
            if let Some(room) = l.room {
                if !(room.draw)(h, mem) {
                    SelectObject(mem, old);
                    DeleteObject(bmp as HGDIOBJ);
                    DeleteDC(mem);
                    ReleaseDC(h, dc);
                    InvalidateRect(h, &RECT { left: 0, top: 0, right: w, bottom: tall }, 0);
                    return;
                }
            } else {
            let size = px(h, 16);
            let mid = tall - px(h, BUTTON.1) / 2;
            let (ic, mut x) = (icon(h), px(h, 9));
            if !ic.is_null() {
                DrawIconEx(mem, x, mid - size / 2, ic, size, size, 0, null_mut(), DI_NORMAL);
                x += size + px(h, 6);
            }
            let mut text = [0u16; 512];
            let n = GetWindowTextW(h, text.as_mut_ptr(), 512);
            let f = font("Segoe UI", px(h, 12), CLEARTYPE_QUALITY as u32);
            let before = SelectObject(mem, f as HGDIOBJ);
            SetTextColor(mem, ink);
            let mut r = RECT { left: x, top: mid - px(h, 12), right: all[0].1.left - px(h, 8), bottom: mid + px(h, 12) };
            DrawTextW(mem, text.as_ptr(), n, &mut r, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            SelectObject(mem, before);
            DeleteObject(f as HGDIOBJ);
            }
            if crate::frost::on(h) {
                GdiFlush();
                crate::frost::alpha(std::slice::from_raw_parts_mut(bits as *mut u32, (w * tall) as usize), &[l.bg], crate::frost::kept(h));
            }
            BitBlt(dc, 0, 0, w, tall, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp as HGDIOBJ);
        }
        DeleteDC(mem);
        ReleaseDC(h, dc);
    }
}

unsafe fn hit(h: HWND, l: LPARAM, given: LRESULT) -> LRESULT {
    unsafe {
        let mut p = POINT { x: (l & 0xFFFF) as i16 as i32, y: (l >> 16 & 0xFFFF) as i16 as i32 };
        if let Some(at) = rim(h, p).filter(|at| !matches!(*at, HTTOP | HTTOPLEFT | HTTOPRIGHT)) { return at as LRESULT; }
        let corner = rim(h, p).filter(|at| *at != HTTOP);
        ScreenToClient(h, &mut p);
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(h, &mut cr);
        if p.y >= height(h) || p.x < 0 || p.x >= cr.right {
            return given; // what is below, and the edges
        }
        let on = buttons(h, cr.right).into_iter().find(|(_, r)| p.x >= r.left && p.x < r.right).map(|b| b.0);
        if let Some(at) = corner.filter(|_| p.y < px(h, 4)) { return at as LRESULT; }
        // over the buttons only a narrow part of the top sizes the window
        if IsZoomed(h) == 0 && p.y < if on.is_some() { px(h, 3) } else { edge(h) } {
            return HTTOP as LRESULT;
        }
        match on {
            Some(b) => b as LRESULT,
            None if look(h).room.is_some_and(|r| (r.takes)(h, p.x, p.y)) => HTCLIENT as LRESULT,
            None if p.x < px(h, 28) => HTSYSMENU as LRESULT,
            None => HTCAPTION as LRESULT,
        }
    }
}
/// Has this window no border of its own? Then its edges are inside of it.
unsafe fn bare(h: HWND) -> bool { unsafe { IsZoomed(h) == 0 && crate::frost::on(h) && GetAncestor(h, GA_ROOT) == h } }
/// The edge or corner of such a window at a point of the screen, for sizing it.
unsafe fn rim(h: HWND, p: POINT) -> Option<u32> {
    unsafe {
        if !bare(h) || GetWindowLongW(h, GWL_STYLE) as u32 & WS_THICKFRAME == 0 { return None; }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        rim_of(r, p, px(h, 5), px(h, 14))
    }
}
fn rim_of(r: RECT, p: POINT, thick: i32, corner: i32) -> Option<u32> {
    if p.x < r.left || p.x >= r.right || p.y < r.top || p.y >= r.bottom { return None; }
    let (l, t, rt, b) = (p.x - r.left, p.y - r.top, r.right - 1 - p.x, r.bottom - 1 - p.y);
    if l.min(t).min(rt).min(b) >= thick { return None; }
    let (left, right, top, bottom) = (l < corner, rt < corner, t < corner, b < corner);
    Some(match () {
        _ if top && left => HTTOPLEFT,
        _ if top && right => HTTOPRIGHT,
        _ if bottom && left => HTBOTTOMLEFT,
        _ if bottom && right => HTBOTTOMRIGHT,
        _ if l < thick => HTLEFT,
        _ if rt < thick => HTRIGHT,
        _ if t < thick => HTTOP,
        _ => HTBOTTOM,
    })
}
const RIM_ID: usize = 0x5345;
/// What lies in such a window at its edges leaves them to it, also when it belongs to another process.
pub fn give_edges(child: HWND) {
    unsafe {
        let mut data = 0usize;
        if !child.is_null() && GetWindowSubclass(child, Some(rim_proc), RIM_ID, &mut data) == 0 { SetWindowSubclass(child, Some(rim_proc), RIM_ID, 0); }
    }
}
unsafe extern "system" fn rim_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let sizes = |at: u32| (HTLEFT..=HTBOTTOMRIGHT).contains(&at);
        match m {
            WM_NCDESTROY => { RemoveWindowSubclass(h, Some(rim_proc), RIM_ID); }
            WM_NCHITTEST => {
                let p = POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
                if let Some(at) = rim(GetAncestor(h, GA_ROOT), p) { return at as LRESULT; }
            }
            WM_NCLBUTTONDOWN if sizes(w as u32) => {
                PostMessageW(GetAncestor(h, GA_ROOT), m, w, l);
                return 0;
            }
            WM_SETCURSOR if sizes((l & 0xFFFF) as u32) => {
                let shape = match (l & 0xFFFF) as u32 {
                    HTLEFT | HTRIGHT => IDC_SIZEWE,
                    HTTOP | HTBOTTOM => IDC_SIZENS,
                    HTTOPLEFT | HTBOTTOMRIGHT => IDC_SIZENWSE,
                    _ => IDC_SIZENESW,
                };
                SetCursor(LoadCursorW(null_mut(), shape));
                return 1;
            }
            _ => {}
        }
        DefSubclassProc(h, m, w, l)
    }
}
fn button(w: WPARAM) -> bool {
    matches!(w as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE)
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if m == WM_NCDESTROY {
            LOOKS.with_borrow_mut(|l| l.remove(&(h as isize)));
            RemoveWindowSubclass(h, Some(proc), ID);
            return DefSubclassProc(h, m, w, l);
        }
        if !ours(h) {
            return DefSubclassProc(h, m, w, l);
        }
        match m {
            // Glass reaches all edges: what Windows keeps for a border would be seen as a line.
            WM_NCCALCSIZE if w != 0 && IsIconic(h) == 0 && bare(h) => 0,
            WM_NCCALCSIZE if w != 0 && IsIconic(h) == 0 => {
                let r = &mut (*(l as *mut NCCALCSIZE_PARAMS)).rgrc[0];
                let top = r.top;
                let done = DefSubclassProc(h, m, w, l);
                // maximized, the edge is outside the screen
                r.top = top + if IsZoomed(h) != 0 { edge(h) } else { 0 };
                done
            }
            WM_PAINT => {
                let bar = waits(h);
                let done = DefSubclassProc(h, m, w, l);
                if bar {
                    paint(h);
                }
                done
            }
            WM_SIZE => {
                // all of it now, while the edge is still being moved: painted later, the buttons would trail behind
                paint(h);
                let done = DefSubclassProc(h, m, w, l);
                if w as u32 != SIZE_MINIMIZED && IsWindowVisible(h) != 0 {
                    RedrawWindow(h, null(), null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
                }
                done
            }
            WM_NCACTIVATE => {
                // Windows takes the glass away from a window that is not in front. Ours keeps it, as the bar does.
                let done = DefSubclassProc(h, m, if crate::frost::on(h) { 1 } else { w }, -1);
                change(h, |l| l.active = w != 0);
                done
            }
            WM_SETTEXT | WM_SETICON => {
                // it would paint its title bar over ours
                if crate::frost::on(h) {
                    // Said to be out of sight, as below, the layers in it would really be gone for a frame.
                    LockWindowUpdate(h);
                    let done = DefSubclassProc(h, m, w, l);
                    LockWindowUpdate(null_mut());
                    paint(h);
                    return done;
                }
                let style = GetWindowLongW(h, GWL_STYLE);
                let seen = style as u32 & WS_VISIBLE != 0;
                if seen { SetWindowLongW(h, GWL_STYLE, (style as u32 & !WS_VISIBLE) as i32); }
                let done = DefSubclassProc(h, m, w, l);
                if seen {
                    SetWindowLongW(h, GWL_STYLE, style);
                    paint(h);
                }
                done
            }
            WM_NCHITTEST => hit(h, l, DefSubclassProc(h, m, w, l)),
            WM_NCMOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                let held = GetKeyState(VK_LBUTTON as i32) < 0;
                change(h, |l| {
                    l.hot = if button(w) { w as u32 } else { 0 };
                    if !held { l.pressed = 0; }
                });
                DefSubclassProc(h, m, w, l)
            }
            WM_NCMOUSELEAVE => {
                change(h, |l| (l.hot, l.pressed) = (0, 0));
                DefSubclassProc(h, m, w, l)
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button(w) => {
                change(h, |l| (l.hot, l.pressed) = (w as u32, w as u32));
                0
            }
            WM_NCLBUTTONUP if button(w) => {
                let meant = look(h).pressed == w as u32;
                change(h, |l| (l.hot, l.pressed) = (0, 0));
                if meant {
                    let what = match w as u32 {
                        HTMINBUTTON => SC_MINIMIZE,
                        HTMAXBUTTON if IsZoomed(h) != 0 => SC_RESTORE,
                        HTMAXBUTTON => SC_MAXIMIZE,
                        _ => SC_CLOSE,
                    };
                    PostMessageW(h, WM_SYSCOMMAND, what as usize, l);
                }
                0
            }
            _ => DefSubclassProc(h, m, w, l),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_without_a_border_is_sized_at_its_edges() {
        let r = RECT { left: 100, top: 50, right: 900, bottom: 650 };
        let at = |x, y| rim_of(r, POINT { x, y }, 5, 14);
        assert_eq!((at(102, 300), at(899, 300), at(500, 648), at(500, 52)), (Some(HTLEFT), Some(HTRIGHT), Some(HTBOTTOM), Some(HTTOP)));
        assert_eq!((at(101, 640), at(890, 648), at(110, 51), at(898, 60)), (Some(HTBOTTOMLEFT), Some(HTBOTTOMRIGHT), Some(HTTOPLEFT), Some(HTTOPRIGHT)));
        assert_eq!((at(500, 300), at(110, 60), at(99, 300)), (None, None, None));
    }
}
