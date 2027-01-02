#![allow(unsafe_op_in_unsafe_fn)]
//! The details pane on its way in and out. The list and the pane are windows of their own: moved one after the other, there
//! would be a gap between them in some frames. So both are where they will be at once, unseen, below a window that shows
//! pictures of them: each column goes to where it will be, and the scrollbar and the pane right behind the last one.
use super::*;
use crate::ui::{rc, slide::Picture};
use smooth_motion::{Animated, Spring};
use std::time::Instant;
use windows_sys::Win32::Graphics::Gdi::{AC_SRC_OVER, BLENDFUNCTION, GdiAlphaBlend};

const WAY: Spring = Spring::new(19.0, 1.0);

/// Where the columns of the list end, and the list itself.
type Ends = [i32; 5];

/// `wide` is the list without the pane, `narrow` the one beside it, `ends` where their columns end, if this view has some.
struct Cover { win: HWND, size: (i32, i32), wide: Option<Picture>, narrow: Option<Picture>, pane: Option<Picture>, ends: Option<(Ends, Ends)>, at: Animated, frame: Picture, glass: Option<Picture>, clear: Option<Clear> }
/// The same with an alpha for each pixel, as it goes onto glass: text and pictures are solid, and only the ground is see-through.
/// Of what only moves this is made once, as that takes longer than a frame has.
struct Clear { wide: Picture, narrow: Picture, pane: Picture }
unsafe fn clear_of(p: &Picture, to: &Picture) {
    winrust_common::frost::put(to.dc, p.dc, rc(0, 0, p.w, p.h), &[ui::listbg(), ui::headbg(), ui::pal().bg], winrust_common::frost::list().into());
}
unsafe fn clear(wide: &Picture, narrow: &Picture, pane: &Picture) -> Option<Clear> {
    let one = |p: &Picture| {
        let to = Picture::new(p.dc, 0, p.w, p.h)?;
        clear_of(p, &to);
        Some(to)
    };
    Some(Clear { wide: one(wide)?, narrow: one(narrow)?, pane: one(pane)? })
}
/// Shows a picture with alpha in the window, `much` of 255 of it.
unsafe fn onto(win: HWND, p: &Picture, much: u8) {
    let (size, at) = (SIZE { cx: p.w, cy: p.h }, POINT { x: 0, y: 0 });
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: much, AlphaFormat: windows_sys::Win32::Graphics::Gdi::AC_SRC_ALPHA as u8 };
    UpdateLayeredWindow(win, ptr::null_mut(), ptr::null(), &size, p.dc, &at, 0, &blend, ULW_ALPHA);
}
thread_local! { static COVER: RefCell<Option<Cover>> = const { RefCell::new(None) }; }

/// The list and the pane are not to be seen now.
pub(crate) fn covered() -> bool { COVER.with(|c| c.try_borrow().map_or(true, |c| c.is_some())) }

fn list() -> HWND { ST.with(|c| c.try_borrow().map_or(ptr::null_mut(), |s| s.list)) }
unsafe fn place(h: HWND) -> RECT {
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    MapWindowPoints(ptr::null_mut(), GetParent(h), &mut r as *mut RECT as *mut POINT, 2);
    r
}
/// What is in a window right now, with its header and scrollbar.
unsafe fn picture(h: HWND) -> Option<Picture> {
    let r = place(h);
    let (w, tall) = (r.right - r.left, r.bottom - r.top);
    if w <= 0 || tall <= 0 { return None; }
    RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN | RDW_NOERASE | RDW_UPDATENOW);
    let dc = GetDCEx(h, ptr::null_mut(), DCX_WINDOW | DCX_CACHE);
    let p = Picture::new(dc, 0, w, tall);
    if let Some(p) = &p { BitBlt(p.dc, 0, 0, w, tall, dc, 0, 0, SRCCOPY); }
    ReleaseDC(h, dc);
    p
}
/// None: this view has no columns.
unsafe fn ends(list: HWND) -> Option<Ends> {
    if ui::smooth_scroll::scroll_metrics(list).1.is_none() { return None; }
    let r = place(list);
    let mut at = 0;
    let mut all: Ends = std::array::from_fn(|k| { if k < 4 { at += SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32; } at });
    all[4] = r.right - r.left;
    (all[0] > 0 && all[3] <= all[4]).then_some(all)
}

unsafe fn see(on: bool) {
    for h in [list(), window()] {
        if !h.is_null() && winrust_common::frost::on(h) { winrust_common::frost::sheer(h, true, if on { winrust_common::frost::list() } else { 0 }, None); }
    }
}
unsafe fn end() {
    let Some(c) = COVER.take() else { return };
    see(true);
    DestroyWindow(c.win);
    ui::firm(list(), None);
    firm();
}

/// Does `act`, which opens the pane or shuts it, and lets that be seen as one movement.
pub(super) unsafe fn around(h: HWND, opens: bool, act: impl FnOnce()) {
    // Turned back on its way: the same pictures, the other way round.
    let back = COVER.with_borrow_mut(|c| c.as_mut().map(|c| { c.at.go(Instant::now(), f32::from(u8::from(opens)), Some(WAY)); c.win }));
    if back.is_some() { return act(); }
    let (l, p) = (list(), window());
    if !winrust_common::motion::enabled() || l.is_null() || p.is_null() || IsWindowVisible(l) == 0 || IsIconic(h) != 0 { return act(); }
    let (before, shown) = (place(l), place(p));
    let area = rc(before.left, before.top, if opens { before.right } else { shown.right }, before.bottom);
    let size = (area.right - area.left, area.bottom - area.top);
    let (Some(was), was_pane, was_ends) = (picture(l), if opens { None } else { picture(p) }, ends(l)) else { return act() };
    static CLASS: std::sync::Once = std::sync::Once::new();
    CLASS.call_once(|| { RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: w("RxCover").as_ptr(), ..std::mem::zeroed() }); });
    let win = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE, w("RxCover").as_ptr(), ptr::null(), WS_CHILD, area.left, area.top, size.0, size.1, h, ptr::null_mut(), ptr::null_mut(), ptr::null());
    let dc = GetDC(h);
    let frame = Picture::new(dc, 0, size.0, size.1);
    ReleaseDC(h, dc);
    let Some(frame) = frame.filter(|_| !win.is_null()) else {
        if !win.is_null() { DestroyWindow(win); }
        return act();
    };
    // First what is seen already, then the change beneath it.
    let glass = if winrust_common::frost::on(h) { Picture::new(frame.dc, 0, size.0, size.1) } else { None };
    if glass.is_none() { SetLayeredWindowAttributes(win, 0, 0, LWA_ALPHA); }
    BitBlt(frame.dc, 0, 0, was.w, was.h, was.dc, 0, 0, SRCCOPY);
    if let Some(p) = &was_pane { BitBlt(frame.dc, shown.left - area.left, 0, p.w, p.h, p.dc, 0, 0, SRCCOPY); }
    let start = if opens { 0.0 } else { 1.0 };
    let (wide, narrow) = if opens { (Some(was), None) } else { (None, Some(was)) };
    COVER.set(Some(Cover { win, size, wide, narrow, pane: was_pane, ends: None, at: Animated::new(start), frame, glass, clear: None }));
    SetWindowPos(win, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
    show(win, 0);
    // Its picture is only there with the next frame. Shown any sooner, for that frame there would be nothing at all.
    windows_sys::Win32::Graphics::Dwm::DwmFlush();
    show(win, 255);
    see(false);
    // and what lay beneath them
    if winrust_common::frost::on(h) { winrust_common::frost::clear(h, area); }
    act();
    let after = place(l);
    let (is, is_pane, is_ends) = (picture(l), if opens { picture(p) } else { None }, ends(l));
    let fine = COVER.with_borrow_mut(|c| {
        let Some(c) = c else { return false };
        if opens { (c.narrow, c.pane) = (is, is_pane); } else { c.wide = is; }
        let (Some(wide), Some(narrow), Some(pane)) = (&c.wide, &c.narrow, &c.pane) else { return false };
        // The pane on the left gave way too, or there was no room for this one.
        if after.left != before.left || wide.w != c.size.0 || narrow.w + pane.w != wide.w { return false; }
        c.ends = if opens { was_ends.zip(is_ends) } else { is_ends.zip(was_ends) };
        if c.ends.is_some() && c.glass.is_some() { c.clear = clear(wide, narrow, pane); }
        c.at.go(Instant::now(), f32::from(u8::from(opens)), Some(WAY));
        true
    });
    if fine { winrust_common::frames::next(win, 1); } else { end(); }
}

/// Puts the finished picture on the screen. `much`: 0 for not yet, or 255.
unsafe fn show(win: HWND, much: u8) {
    COVER.with_borrow(|c| {
        let Some(c) = c.as_ref().filter(|c| c.win == win) else { return };
        if let Some(g) = &c.glass {
            if c.clear.is_none() { clear_of(&c.frame, g); }
            return onto(win, g, much);
        }
        let dc = GetDC(win);
        BitBlt(dc, 0, 0, c.size.0, c.size.1, c.frame.dc, 0, 0, SRCCOPY);
        ReleaseDC(win, dc);
        if much > 0 { SetLayeredWindowAttributes(win, 0, much, LWA_ALPHA); }
    });
}
/// Between its place in the wide list and the one in the narrow list, when the pane is open by `t`.
fn way(wide: i32, narrow: i32, t: f32) -> i32 { (wide as f32 + (narrow - wide) as f32 * t.clamp(0.0, 1.0)).round() as i32 }

/// Each column between its places, when the pane is open by `t`.
unsafe fn columns(to: HDC, wide: HDC, narrow: HDC, (w, n): &(Ends, Ends), t: f32, h: i32) {
    let (mut left, mut from) = (0, (0, 0));
    for (w, n) in w.iter().zip(n) {
        let right = way(*w, *n, t);
        // from where it has more room: a column that goes is cut off more and more
        let (dc, src) = if w - from.0 > n - from.1 { (wide, from.0) } else { (narrow, from.1) };
        BitBlt(to, left, 0, right - left, h, dc, src, 0, SRCCOPY);
        (left, from) = (right, (*w, *n));
    }
}

unsafe fn step(win: HWND) {
    KillTimer(win, 1);
    let more = COVER.with_borrow(|c| {
        let Some(c) = c.as_ref().filter(|c| c.win == win) else { return false };
        let now = Instant::now();
        let (Some(wide), Some(narrow), Some(pane)) = (&c.wide, &c.narrow, &c.pane) else { return false };
        if c.at.left(now, 0.002).is_zero() { return false; }
        let t = c.at.value(now).clamp(0.0, 1.0);
        let (x, h, to) = (way(wide.w, narrow.w, t), c.size.1, c.frame.dc);
        if let (Some(ends), Some(g), Some(u)) = (&c.ends, &c.glass, &c.clear) {
            columns(g.dc, u.wide.dc, u.narrow.dc, ends, t, h);
            BitBlt(g.dc, x, 0, pane.w, h, u.pane.dc, 0, 0, SRCCOPY);
            return true;
        }
        if let Some(ends) = &c.ends {
            columns(to, wide.dc, narrow.dc, ends, t, h);
        } else {
            // Pictures in rows stand elsewhere in a narrower list: one fades into the other.
            BitBlt(to, 0, 0, x, h, wide.dc, 0, 0, SRCCOPY);
            let much = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (t * 255.0) as u8, AlphaFormat: 0 };
            let w = x.min(narrow.w);
            GdiAlphaBlend(to, 0, 0, w, h, narrow.dc, 0, 0, w, h, much);
        }
        BitBlt(to, x, 0, pane.w, h, pane.dc, 0, 0, SRCCOPY);
        true
    });
    if !more { return end(); }
    show(win, 255);
    winrust_common::frames::next(win, 1);
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_TIMER => { step(h); 0 }
        WM_ERASEBKGND => 1,
        WM_PAINT => { ValidateRect(h, ptr::null()); show(h, 255); 0 }
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// The window gets another size: the pictures are of no use any more.
pub(crate) unsafe fn uncover() { end(); }

#[cfg(test)]
mod tests {
    use super::way;
    #[test]
    fn a_column_goes_all_the_way() {
        assert_eq!((way(600, 300, 0.0), way(600, 300, 1.0), way(600, 300, 0.5)), (600, 300, 450));
    }
}
