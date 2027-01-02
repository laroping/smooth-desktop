//! The details list on its way after the wheel was turned. The list itself can only stand at whole rows, so it goes to
//! its new place at once, and what was seen and what is seen there are put together into one picture, which slides
//! by pixels. The picture lives only as long as it moves.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use smooth_motion::{Animated, Spring};
use std::time::Instant;

pub(crate) const TIMER: usize = 0x534E;
const WAY: Spring = Spring::new(28.0, 1.0);
/// The last pixels would come one by one, each for another number of frames, which looks like a tremble.
const NEAR: f32 = 1.5;

/// Pixels of the list from `top` on, counted from its first row.
pub(crate) struct Picture { pub(crate) dc: HDC, bmp: HGDIOBJ, old: HGDIOBJ, top: i32, pub(crate) w: i32, pub(crate) h: i32 }
impl Picture {
    pub(crate) unsafe fn new(like: HDC, top: i32, w: i32, h: i32) -> Option<Self> {
        let dc = CreateCompatibleDC(like);
        let bmp = CreateCompatibleBitmap(like, w, h) as HGDIOBJ;
        if dc.is_null() || bmp.is_null() {
            DeleteDC(dc);
            DeleteObject(bmp);
            return None;
        }
        Some(Self { dc, bmp, old: SelectObject(dc, bmp), top, w, h })
    }
}
impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
/// `shown` is where it is on the screen: until the next frame every paint, also that of a single row, keeps to it.
/// `firm` is the same picture for what lies beneath the list on glass, see `ui::firm`.
struct Slide { list: isize, at: Animated, shown: i32, all: Picture, firm: Option<Firm>, head: i32 }
/// Only as far as it was seen it is made, `from` to `till` as `Picture` counts: each row once, however often it is shown.
struct Firm { all: Picture, from: Cell<i32>, till: Cell<i32> }
impl Firm {
    /// As large as `all`, with what an earlier one has of it.
    unsafe fn of(all: &Picture, was: Option<&Firm>) -> Option<Firm> {
        let new = Firm { all: Picture::new(all.dc, all.top, all.w, all.h)?, from: Cell::new(0), till: Cell::new(0) };
        if let Some(w) = was.filter(|w| w.all.w == all.w) {
            let (a, b) = (w.from.get().max(all.top), w.till.get().min(all.top + all.h));
            if a < b {
                BitBlt(new.all.dc, 0, a - all.top, all.w, b - a, w.all.dc, 0, a - w.all.top, SRCCOPY);
                (new.from.set(a), new.till.set(b));
            }
        }
        Some(new)
    }
    /// Makes what is missing between `a` and `b`.
    unsafe fn see(&self, all: &Picture, a: i32, b: i32) {
        let make = |a: i32, b: i32| if a < b { winrust_common::frost::put(self.all.dc, all.dc, rc(0, a - all.top, all.w, b - all.top), &[listbg(), headbg()], 0); };
        let (from, till) = (self.from.get(), self.till.get());
        if b < from || a > till || from >= till {
            make(a, b);
            (self.from.set(a), self.till.set(b));
        } else {
            make(a, from);
            make(till, b);
            (self.from.set(a.min(from)), self.till.set(b.max(till)));
        }
    }
}
thread_local! {
    static NOW: RefCell<Option<Slide>> = const { RefCell::new(None) };
    static CARRY: Cell<f32> = const { Cell::new(0.0) };
    /// Rows the wheel was turned by since the last frame. A free wheel turns several times in between.
    static TURNED: Cell<f32> = const { Cell::new(0.0) };
}

/// What the picture has to cover: from where it is seen now to where it will rest.
fn span(at: i32, to: i32, view: i32) -> (i32, i32) { (at.min(to), at.max(to) + view) }

/// The list never follows further behind than this many times its height. What is further away than that it leaves out.
const BEHIND: i32 = 2;
/// How much closer to `to` it has to be seen from now on.
fn leap(shown: i32, to: i32, view: i32) -> i32 {
    let (far, most) = (to - shown, BEHIND * view);
    if far.abs() > most { far - most * far.signum() } else { 0 }
}
/// The places from which the list has to be painted to cover `from` to `till`, each `step` further.
fn stops(from: i32, till: i32, row_h: i32, step: i32) -> Vec<i32> {
    let first = from.max(0) / row_h * row_h;
    (0..).map(|i| first + i * step).take_while(|t| *t < till).take(BEHIND as usize + 2).collect()
}

unsafe fn head_h(list: HWND) -> i32 {
    let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    let mut r: RECT = std::mem::zeroed();
    if !hdr.is_null() { GetClientRect(hdr, &mut r); }
    r.bottom
}
/// The rows as the list paints them now.
unsafe fn view(list: HWND, dc: HDC, head: i32, w: i32, h: i32, top: i32) -> Option<Picture> {
    let p = Picture::new(dc, top, w, head + h)?;
    fill_rect_solid(p.dc, &rc(0, 0, w, head + h), listbg());
    SendMessageW(list, WM_PRINTCLIENT, p.dc as usize, 0x4 /* PRF_CLIENT */);
    Some(p)
}

/// `rows` further down, or up. False: this list has to do it by itself.
pub(crate) unsafe fn turn(list: HWND, rows: f32, row_h: i32) -> bool {
    if !winrust_common::motion::enabled() || row_h <= 0 { return false; }
    if moving(list) {
        // With the next frame, all at once: painted for every turn, a list could not keep up with a free wheel.
        let before = TURNED.get();
        TURNED.set(if before * rows < 0.0 { rows } else { before + rows });
        return true;
    }
    if let Some(by) = steps(list, rows) { around(list, row_h, || SendMessageW(list, LVM_SCROLL, 0, (by * row_h) as isize)); }
    true
}
/// By how many whole rows the list goes for that, if at all.
unsafe fn steps(list: HWND, rows: f32) -> Option<i32> {
    let want = rows + if CARRY.get() * rows > 0.0 { CARRY.get() } else { 0.0 };
    let whole = want.trunc() as i32;
    CARRY.set(want - whole as f32); // a touchpad gives less than a row at a time
    let from = SendMessageW(list, LVM_GETTOPINDEX, 0, 0) as i32;
    let last = (SendMessageW(list, LVM_GETITEMCOUNT, 0, 0) - SendMessageW(list, LVM_GETCOUNTPERPAGE, 0, 0)).max(0) as i32;
    let by = (from + whole).clamp(0, last.max(from)) - from;
    (by != 0).then_some(by)
}

/// Does `act` while nothing of it is to be seen: what it moves on the screen, the next paint brings.
///
/// For the system the list cannot be seen for that moment. One that lies on glass as a layer would really be gone then, and
/// blink with every turn of the wheel: of that one only the screen is kept as it is.
pub(crate) unsafe fn unseen(list: HWND, act: impl FnOnce() -> LRESULT) -> LRESULT {
    let layer = GetWindowLongW(list, GWL_EXSTYLE) as u32 & WS_EX_LAYERED != 0;
    if layer { LockWindowUpdate(list); } else { DefWindowProcW(list, WM_SETREDRAW, 0, 0); }
    let result = act();
    if layer { LockWindowUpdate(ptr::null_mut()); } else { DefWindowProcW(list, WM_SETREDRAW, 1, 0); }
    result
}

/// Does `act`, which may take the list to other rows, and lets them slide there.
pub(crate) unsafe fn around(list: HWND, row_h: i32, act: impl FnOnce() -> LRESULT) -> LRESULT {
    let result = lay(list, row_h, act);
    RedrawWindow(list, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_FRAME | RDW_NOERASE | RDW_UPDATENOW);
    result
}
/// The same, and the caller brings it to the screen.
unsafe fn lay(list: HWND, row_h: i32, act: impl FnOnce() -> LRESULT) -> LRESULT {
    let head = head_h(list);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    let (w, h) = (cr.right, cr.bottom - head);
    if !winrust_common::motion::enabled() || row_h <= 0 || w <= 0 || h <= 0 || IsWindowVisible(list) == 0 { return act(); }
    let top = || SendMessageW(list, LVM_GETTOPINDEX, 0, 0) as i32 * row_h;
    let from = top();
    let dc = GetDC(list);
    let was = NOW.take().filter(|s| s.list == list as isize && s.all.w == w && s.head == head);
    let moving = was.is_some();
    let (mut at, mut shown) = was.as_ref().map_or_else(|| (Animated::new(from as f32), from), |s| (s.at, s.shown));
    // The old picture, and where its first row is in it. Nothing in it is pointed at: a highlight would go along with its row.
    if !moving { unpoint(); }
    let mut was_firm = None;
    let old = match was { Some(s) => { was_firm = s.firm; Some((s.all, 0)) } None => view(list, dc, head, w, h, from).map(|p| (p, head)) };
    // Not the list's own WM_SETREDRAW, which still moves what is on the screen.
    let mut made = None;
    let result = unseen(list, || {
        let result = act();
        let to = top();
        if !moving && to == from { return result; }
        let now = Instant::now();
        let by = leap(shown, to, h);
        if by != 0 {
            shown += by;
            at.shift(now, by as f32);
        }
        let (a, b) = span(shown, to, h);
        made = (|| {
            let (old, skip) = old?;
            let all = Picture::new(dc, a, w, b - a)?;
            fill_rect_solid(all.dc, &rc(0, 0, w, b - a), listbg());
            let put = |p: &Picture, skip: i32| { BitBlt(all.dc, 0, p.top - a, w, p.h - skip, p.dc, 0, skip, SRCCOPY); };
            put(&old, skip);
            put(&view(list, dc, head, w, h, to)?, head);
            // Between what was seen and where it goes there may be rows that are in neither.
            let (first, last) = (old.top.max(a), (old.top + old.h - skip).min(b));
            let (gap, end) = if to >= shown { (last.max(a), to) } else { (to + h, if first < last { first } else { b }) };
            if gap < end {
                for stop in stops(gap, end, row_h, (h / row_h).max(1) * row_h) {
                    SendMessageW(list, LVM_SCROLL, 0, (stop - top()) as isize);
                    put(&view(list, dc, head, w, h, top())?, head);
                }
                SendMessageW(list, LVM_SCROLL, 0, (to - top()) as isize);
            }
            Some(all)
        })();
        if made.is_some() && at.target() != to as f32 { at.go(now, to as f32, Some(WAY)); }
        result
    });
    if let Some(all) = made {
        let firm = if super::list_proc::layered(list) { Firm::of(&all, was_firm.as_ref()) } else { None };
        NOW.set(Some(Slide { list: list as isize, at, shown, all, firm, head }));
        winrust_common::frames::next(list, TIMER);
    }
    ReleaseDC(list, dc);
    result
}

/// No row is pointed at until the list rests.
fn unpoint() {
    ROWHOT.set(-1);
    HV.with_borrow_mut(|m| m.retain(|k, _| *k < ROW_KEY));
}

/// It is on its way.
pub(crate) fn moving(list: HWND) -> bool { NOW.with_borrow(|s| s.as_ref().is_some_and(|s| s.list == list as isize)) }

/// Paints the picture instead of the list while it slides.
pub(crate) unsafe fn paint(list: HWND) -> bool {
    NOW.with_borrow(|s| {
        let Some(s) = s.as_ref().filter(|s| s.list == list as isize) else { return false };
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(list, &mut ps);
        let from = (s.shown - s.all.top).max(0);
        BitBlt(dc, 0, s.head, s.all.w, s.all.h - from, s.all.dc, 0, from, SRCCOPY);
        EndPaint(list, &ps);
        if let Some(f) = &s.firm {
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(list, &mut r);
            let tall = (r.bottom - s.head).min(s.all.h - from);
            f.see(&s.all, s.all.top + from, s.all.top + from + tall);
            winrust_common::frost::beneath_from(list, rc(0, s.head, s.all.w, s.head + tall), f.all.dc, from);
        }
        true
    })
}

pub(crate) unsafe fn tick(list: HWND) {
    KillTimer(list, TIMER);
    let turned = TURNED.take();
    let mut frame = false;
    if turned != 0.0 && moving(list) {
        let (row_h, _) = smooth_scroll::scroll_metrics(list);
        if let Some(by) = steps(list, turned) {
            lay(list, row_h, || SendMessageW(list, LVM_SCROLL, 0, (by * row_h) as isize));
            frame = true; // the scrollbar has moved, too
        }
    }
    let now = Instant::now();
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(list, &mut r);
    let head = head_h(list);
    let over = NOW.with_borrow_mut(|s| s.as_mut().is_none_or(|s| {
        // turned back at speed it would run past what the picture covers, and old rows would stay at the edge
        let last = s.all.top + (s.all.h - (r.bottom - head)).max(0);
        s.shown = (s.at.value(now).round() as i32).clamp(s.all.top, last);
        s.at.left(now, NEAR).is_zero()
    }));
    if over { return cancel(list); }
    r.top = head;
    if frame { RedrawWindow(list, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_FRAME | RDW_NOERASE | RDW_UPDATENOW); } else {
        InvalidateRect(list, &r, 0);
        UpdateWindow(list);
    }
    winrust_common::frames::next(list, TIMER);
}

/// The list itself again, where it already is.
pub(crate) unsafe fn cancel(list: HWND) {
    if NOW.with_borrow(|s| s.as_ref().is_none_or(|s| s.list != list as isize)) { return; }
    drop(NOW.take());
    TURNED.set(0.0);
    InvalidateRect(list, ptr::null(), 0);
    // another row is under the pointer now
    let mut p: POINT = std::mem::zeroed();
    if GetCursorPos(&mut p) != 0 && WindowFromPoint(p) == list {
        ScreenToClient(list, &mut p);
        PostMessageW(list, WM_MOUSEMOVE, 0, (p.x & 0xFFFF | (p.y & 0xFFFF) << 16) as isize);
    }
}

#[cfg(test)]
mod tests {
    use super::{leap, span, stops};
    #[test]
    fn a_free_wheel_leaves_out_what_is_too_far_and_nothing_else() {
        assert_eq!((leap(0, 500, 300), leap(0, 900, 300), leap(900, 0, 300)), (0, 300, -300));
        // what is left is covered without a hole
        let (shown, to) = (leap(0, 5000, 300), 5000);
        assert_eq!(to - shown, 600);
        let all = stops(shown, to, 32, 288);
        assert!(all[0] <= shown && all.windows(2).all(|w| w[1] - w[0] == 288) && all.last().unwrap() + 288 >= to);
        assert!(stops(640, 640, 32, 288).is_empty());
    }
    #[test]
    fn the_picture_covers_the_way() {
        assert_eq!(span(0, 90, 300), (0, 390));
        assert_eq!(span(90, 0, 300), (0, 390));
        assert_eq!(span(45, 180, 300), (45, 480));
    }
}
