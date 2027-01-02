//! The text field: the RichEdit of Windows, for plain text only. Writing, marking, undoing, input methods, screen readers and
//! text from right to left are all its work. Ours are its colours, the wheel and its scrollbars, which are never seen: a region
//! cuts them off, and the window paints thin ones from their numbers.
use crate::hue;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::time::Instant;
use windows::Win32::UI::Controls::RichEdit::*;
use windows_core::{Interface, BSTR};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// To the window around it: it has been painted, and may have been scrolled.
pub const WM_PAINTED: u32 = WM_APP + 1;
/// A right click or the menu key. The point of the screen, or -1 for where the caret is.
pub const WM_ASKED: u32 = WM_APP + 2;
/// Ctrl and the wheel: larger (1) or smaller (0).
pub const WM_ZOOMED: u32 = WM_APP + 3;

const SUB: usize = 0x4E50;
const GLIDE: usize = 0x4E51;
const UNICODE: u32 = 1200;
/// Steps that can be taken back.
const STEPS: usize = 5000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Edit(pub HWND);

/// Where the text is scrolled to, how far that goes, and how much is seen at once. In pixels, across and down.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Scroll {
    pub at: (i32, i32),
    pub most: (i32, i32),
    pub page: (i32, i32),
}

/// The wheel: where the text glides to, and since when.
struct Glide {
    of: HWND,
    at: (f32, f32),
    to: (f32, f32),
    since: Instant,
}
thread_local! {
    static GLIDING: RefCell<Option<Glide>> = const { RefCell::new(None) };
    /// Are long lines wrapped, in every field? Then nothing is scrolled across, whatever the bar of Windows still says.
    static WRAPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn library() -> HMODULE {
    static ONCE: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| unsafe {
        let name: Vec<u16> = "Msftedit.dll\0".encode_utf16().collect();
        let l = LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        hue::answer_for(l);
        l as usize
    });
    *ONCE as HMODULE
}

impl Edit {
    pub unsafe fn new(parent: HWND) -> Option<Edit> {
        unsafe {
            if library().is_null() {
                return None;
            }
            let class: Vec<u16> = "RICHEDIT50W\0".encode_utf16().collect();
            const ALWAYS_BARS: u32 = 0x2000; // ES_DISABLENOSCROLL: cut off, they may not change the size either
            let style = WS_CHILD | WS_CLIPSIBLINGS | WS_VSCROLL | WS_HSCROLL | ALWAYS_BARS | (ES_MULTILINE | ES_AUTOVSCROLL | ES_AUTOHSCROLL | ES_NOHIDESEL) as u32;
            let h = CreateWindowExW(0, class.as_ptr(), null(), style, 0, 0, 100, 100, parent, null_mut(), null_mut(), null());
            if h.is_null() {
                return None;
            }
            let e = Edit(h);
            e.send(EM_SETTEXTMODE, (TM_PLAINTEXT.0 | TM_MULTILEVELUNDO.0) as usize, 0);
            e.send(EM_EXLIMITTEXT, 0, 0x7FFF_FFFE);
            e.send(EM_SETUNDOLIMIT, STEPS, 0);
            let drop: IRichEditOleCallback = crate::drop::Callback(parent as isize).into();
            e.send(EM_SETOLECALLBACK, 0, drop.as_raw() as isize); // it keeps its own count of it
            SetWindowSubclass(h, Some(sub), SUB, 0);
            winrust_common::caption::give_edges(h);
            e.listen(true);
            Some(e)
        }
    }
    unsafe fn send(self, m: u32, w: usize, l: isize) -> isize {
        unsafe { SendMessageW(self.0, m, w, l) }
    }
    /// Whether it says what happens to the text and to the caret.
    unsafe fn listen(self, on: bool) {
        unsafe { self.send(EM_SETEVENTMASK, 0, if on { (ENM_CHANGE | ENM_SELCHANGE) as isize } else { 0 }) };
    }

    /// The font, in pixels at 100 %, and the colours of the ground and of the letters (COLORREF).
    pub unsafe fn dress(self, face: &str, size: i32, ground: u32, ink: u32) {
        unsafe {
            let clean = self.changed();
            self.listen(false);
            self.send(EM_SETBKGNDCOLOR, 0, ground as isize);
            let mut f = CHARFORMATW { cbSize: size_of::<CHARFORMATW>() as u32, dwMask: CFM_FACE | CFM_SIZE | CFM_COLOR, yHeight: size * 15, ..Default::default() };
            f.crTextColor.0 = ink;
            for (to, c) in f.szFaceName.iter_mut().take(31).zip(face.encode_utf16()) {
                *to = c;
            }
            for what in [SCF_DEFAULT, SCF_ALL] {
                self.send(EM_SETCHARFORMAT, what as usize, &raw const f as isize);
            }
            let eight = 32u32; // characters, in quarters of one
            self.send(EM_SETTABSTOPS, 1, &raw const eight as isize);
            self.send(EM_SETMODIFY, clean as usize, 0);
            self.listen(true);
            winrust_common::caret::smooth_lines(self.0, ink);
        }
    }
    /// The free strip before the lines. A click in it marks them.
    pub unsafe fn margin(self, px: i32) {
        // on the right the scroll bar takes the most of it
        let right = px / 7;
        unsafe { self.send(EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize, (px | right << 16) as isize) };
    }
    pub unsafe fn wrap(self, on: bool) {
        WRAPPED.set(on);
        unsafe { self.send(EM_SETTARGETDEVICE, 0, !on as isize) };
    }
    pub unsafe fn zoom(self, percent: i32) {
        unsafe { self.send(EM_SETZOOM, percent as usize, 100) };
    }
    /// The visible part is `r` of the window around it. What lies outside of it, the bars of Windows, is cut off.
    pub unsafe fn place(self, r: RECT) {
        unsafe {
            let (w, tall) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
            let (mut whole, mut inner): (RECT, RECT) = std::mem::zeroed();
            GetWindowRect(self.0, &mut whole);
            GetClientRect(self.0, &mut inner);
            let bars = (whole.right - whole.left - inner.right, whole.bottom - whole.top - inner.bottom);
            let (ww, wh) = (w + bars.0, tall + bars.1);
            let other = (ww, wh) != (whole.right - whole.left, whole.bottom - whole.top);
            if other {
                SetWindowRgn(self.0, CreateRectRgn(0, 0, w, tall), 0);
            }
            SetWindowPos(self.0, null_mut(), r.left, r.top, ww, wh, SWP_NOZORDER | SWP_NOACTIVATE);
            if other {
                // it only paints what is new beside the old picture, and the lines may be wrapped elsewhere now
                RedrawWindow(self.0, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
            }
        }
    }

    pub unsafe fn len(self) -> usize {
        unsafe {
            let how = GETTEXTLENGTHEX { flags: GETTEXTLENGTHEX_FLAGS(GTL_NUMCHARS.0 | GTL_PRECISE.0), codepage: UNICODE };
            self.send(EM_GETTEXTLENGTHEX, &raw const how as usize, 0).max(0) as usize
        }
    }
    /// All of it; the lines end with `\r`.
    pub unsafe fn text(self) -> Vec<u16> {
        unsafe {
            let mut units = vec![0u16; self.len() + 1];
            let how = GETTEXTEX { cb: (units.len() * 2).min(u32::MAX as usize) as u32, flags: GT_DEFAULT, codepage: UNICODE, ..Default::default() };
            let n = self.send(EM_GETTEXTEX, &raw const how as usize, units.as_mut_ptr() as isize).max(0) as usize;
            units.truncate(n);
            units
        }
    }
    pub unsafe fn slice(self, from: usize, to: usize) -> Vec<u16> {
        unsafe {
            let to = to.min(self.len());
            if from >= to {
                return vec![];
            }
            let mut units = vec![0u16; to - from + 1];
            let r = TEXTRANGEW { chrg: CHARRANGE { cpMin: from as i32, cpMax: to as i32 }, lpstrText: windows_core::PWSTR(units.as_mut_ptr()) };
            let n = self.send(EM_GETTEXTRANGE, 0, &raw const r as isize).max(0) as usize;
            units.truncate(n);
            units
        }
    }
    /// Another text, which cannot be taken back: a file was read.
    pub unsafe fn set(self, units: &[u16]) {
        unsafe {
            self.listen(false);
            let all: Vec<u16> = units.iter().copied().chain([0]).collect();
            let how = SETTEXTEX { flags: ST_DEFAULT, codepage: UNICODE };
            self.send(EM_SETTEXTEX, &raw const how as usize, all.as_ptr() as isize);
            self.send(EM_EMPTYUNDOBUFFER, 0, 0);
            self.send(EM_SETMODIFY, 0, 0);
            self.listen(true);
        }
    }
    /// More of the file, at the end. The caret, what is marked and where it is scrolled to stay.
    pub unsafe fn add(self, units: &[u16]) -> bool {
        unsafe {
            self.listen(false);
            let done = (|| {
                let mut raw: *mut std::ffi::c_void = null_mut();
                self.send(EM_GETOLEINTERFACE, 0, &raw mut raw as isize);
                let doc: ITextDocument = (!raw.is_null()).then(|| windows_core::IUnknown::from_raw(raw))?.cast().ok()?;
                let _ = doc.Undo(tomSuspend.0);
                let end = self.len() as i32;
                let put = doc.Range(end, end).and_then(|r| r.SetText(&BSTR::from_wide(units)));
                let _ = doc.Undo(tomResume.0);
                put.ok()
            })();
            self.send(EM_SETMODIFY, 0, 0);
            self.listen(true);
            done.is_some()
        }
    }
    /// Puts text in the place of another, in one step that can be taken back.
    pub unsafe fn put(self, from: usize, to: usize, units: &[u16]) {
        unsafe {
            self.mark(from, to);
            let all: Vec<u16> = units.iter().copied().chain([0]).collect();
            self.send(EM_STOPGROUPTYPING, 0, 0);
            self.send(EM_REPLACESEL, 1, all.as_ptr() as isize);
        }
    }
    /// From where to where it is marked. Behind the last character there is one more for the field, but not for us.
    pub unsafe fn marked(self) -> (usize, usize) {
        unsafe {
            let (mut r, n) = (CHARRANGE::default(), self.len());
            self.send(EM_EXGETSEL, 0, &raw mut r as isize);
            ((r.cpMin.max(0) as usize).min(n), (r.cpMax.max(0) as usize).min(n))
        }
    }
    pub unsafe fn mark(self, from: usize, to: usize) {
        unsafe {
            let r = CHARRANGE { cpMin: from as i32, cpMax: to as i32 };
            self.send(EM_EXSETSEL, 0, &raw const r as isize);
        }
    }
    /// Marks it and brings it into sight, with some lines before it where it was out of sight.
    pub unsafe fn show(self, from: usize, to: usize) {
        unsafe {
            stop(self.0);
            self.mark(from, to);
            let (s, y) = (self.scrolled(), self.point_of(from).1);
            self.send(EM_SCROLLCARET, 0, 0);
            if y < 0 || y > s.page.1 - s.page.1 / 8 {
                let across = self.scrolled().at.0;
                self.scroll_to((across, s.at.1 + y - s.page.1 / 3));
            }
        }
    }
    /// Where a character is, in the client area.
    pub unsafe fn point_of(self, at: usize) -> (i32, i32) {
        unsafe {
            let mut p = POINT { x: 0, y: 0 };
            self.send(EM_POSFROMCHAR, &raw mut p as usize, at as isize);
            (p.x, p.y)
        }
    }
    /// The line of the window a character is in, and where that begins. Where long lines are wrapped it is one of several.
    pub unsafe fn line_of(self, at: usize) -> (usize, usize) {
        unsafe {
            let line = self.send(EM_EXLINEFROMCHAR, 0, at as isize).max(0) as usize;
            (line, self.send(EM_LINEINDEX, line, 0).max(0) as usize)
        }
    }

    pub unsafe fn changed(self) -> bool {
        unsafe { self.send(EM_GETMODIFY, 0, 0) != 0 }
    }
    pub unsafe fn set_changed(self, on: bool) {
        unsafe { self.send(EM_SETMODIFY, on as usize, 0) };
    }
    pub unsafe fn can_undo(self) -> bool {
        unsafe { self.send(EM_CANUNDO, 0, 0) != 0 }
    }
    pub unsafe fn can_redo(self) -> bool {
        unsafe { self.send(EM_CANREDO, 0, 0) != 0 }
    }
    pub unsafe fn undo(self, again: bool) {
        unsafe { self.send(if again { EM_REDO } else { EM_UNDO }, 0, 0) };
    }
    pub unsafe fn cut(self) {
        unsafe { self.send(WM_CUT, 0, 0) };
    }
    pub unsafe fn copy(self) {
        unsafe { self.send(WM_COPY, 0, 0) };
    }
    /// Only the text of what was copied.
    pub unsafe fn paste(self) {
        const TEXT: usize = 13; // CF_UNICODETEXT
        unsafe { self.send(EM_PASTESPECIAL, TEXT, 0) };
    }
    pub unsafe fn locked(self, on: bool) {
        unsafe { self.send(EM_SETREADONLY, on as usize, 0) };
    }

    pub unsafe fn scrolled(self) -> Scroll {
        unsafe {
            let of = |bar| {
                let mut s = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..std::mem::zeroed() };
                if GetScrollInfo(self.0, bar, &mut s) != 0 { s.nMax } else { 0 }
            };
            let (mut p, mut r) = (POINT { x: 0, y: 0 }, std::mem::zeroed::<RECT>());
            self.send(EM_GETSCROLLPOS, 0, &raw mut p as isize);
            GetClientRect(self.0, &mut r);
            let most = ((of(SB_HORZ) - r.right).max(0), (of(SB_VERT) - r.bottom).max(0));
            Scroll { at: (p.x, p.y), most: if WRAPPED.get() { (0, most.1) } else { most }, page: (r.right, r.bottom) }
        }
    }
    /// The first character that is seen, and a way back to it when the lines are others.
    pub unsafe fn first(self) -> usize {
        unsafe { self.send(EM_LINEINDEX, self.send(EM_GETFIRSTVISIBLELINE, 0, 0).max(0) as usize, 0).max(0) as usize }
    }
    pub unsafe fn to_top(self, at: usize) {
        unsafe {
            let y = self.scrolled().at.1 + self.point_of(at).1;
            self.scroll_to((0, y));
        }
    }
    pub unsafe fn scroll_to(self, to: (i32, i32)) {
        unsafe {
            let most = self.scrolled().most;
            let p = POINT { x: to.0.clamp(0, most.0), y: to.1.clamp(0, most.1) };
            self.send(EM_SETSCROLLPOS, 0, &raw const p as isize);
        }
    }
}

/// The glide of the wheel ends where it is.
pub fn stop(h: HWND) {
    GLIDING.with_borrow_mut(|g| g.take_if(|g| g.of == h));
}

/// How far the wheel moves the text: across and down, in pixels.
unsafe fn wheel(h: HWND, turned: i32, across: bool) -> (f32, f32) {
    unsafe {
        let (mut lines, e) = (3u32, Edit(h));
        SystemParametersInfoW(if across { SPI_GETWHEELSCROLLCHARS } else { SPI_GETWHEELSCROLLLINES }, 0, (&raw mut lines).cast(), 0);
        let (first, page) = (e.send(EM_GETFIRSTVISIBLELINE, 0, 0).max(0), e.scrolled().page);
        let y = |line: isize| e.point_of(e.send(EM_LINEINDEX, line as usize, 0).max(0) as usize).1;
        let high = Some(y(first + 1) - y(first)).filter(|v| *v > 0).unwrap_or(18) as f32;
        let by = turned as f32 / WHEEL_DELTA as f32;
        if across {
            (by * lines as f32 * high * 0.8, 0.0)
        } else if lines == WHOLE_PAGE {
            (0.0, -by * page.1 as f32)
        } else {
            (0.0, -by * lines as f32 * high)
        }
    }
}

unsafe fn glide(h: HWND, by: (f32, f32)) {
    unsafe {
        let s = Edit(h).scrolled();
        let now = (s.at.0 as f32, s.at.1 as f32);
        let old = GLIDING.take().filter(|g| g.of == h);
        // turned the other way, it follows at once
        let from = |now: f32, to: f32, by: f32| if (to - now) * by < 0.0 { now } else { to };
        let (x, y) = old.as_ref().map_or(now, |g| (from(g.at.0, g.to.0, by.0), from(g.at.1, g.to.1, by.1)));
        let to = ((x + by.0).clamp(0.0, s.most.0 as f32), (y + by.1).clamp(0.0, s.most.1 as f32));
        if !winrust_common::motion::enabled() {
            return Edit(h).scroll_to((to.0.round() as i32, to.1.round() as i32));
        }
        let (at, since) = old.map_or((now, Instant::now()), |g| (g.at, g.since));
        if to != at {
            GLIDING.set(Some(Glide { of: h, at, to, since }));
            winrust_common::frames::next(h, GLIDE);
        }
    }
}
unsafe fn step(h: HWND) {
    /// As quick as the lists of the file manager.
    const TAU: f32 = 0.045;
    unsafe {
        let Some(mut g) = GLIDING.take().filter(|g| g.of == h) else { return };
        let part = 1.0 - (-g.since.elapsed().as_secs_f32().min(0.05) / TAU).exp();
        g.since = Instant::now();
        g.at = (g.at.0 + (g.to.0 - g.at.0) * part, g.at.1 + (g.to.1 - g.at.1) * part);
        let there = (g.to.0 - g.at.0).abs() < 0.6 && (g.to.1 - g.at.1).abs() < 0.6;
        if there {
            g.at = g.to;
        }
        Edit(h).scroll_to((g.at.0.round() as i32, g.at.1.round() as i32));
        if !there {
            GLIDING.set(Some(g));
            winrust_common::frames::next(h, GLIDE);
        }
    }
}

unsafe extern "system" fn sub(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match m {
            WM_NCDESTROY => {
                stop(h);
                RemoveWindowSubclass(h, Some(sub), SUB);
            }
            WM_PAINT => {
                let done = DefSubclassProc(h, m, w, l);
                SendMessageW(GetParent(h), WM_PAINTED, h as usize, 0);
                return done;
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let turned = i32::from((w >> 16) as i16);
                if w & MK_CONTROL != 0 {
                    if m == WM_MOUSEWHEEL && turned != 0 {
                        PostMessageW(GetParent(h), WM_ZOOMED, (turned > 0) as usize, 0);
                    }
                    return 0;
                }
                let across = m == WM_MOUSEHWHEEL || w & MK_SHIFT != 0;
                let turned = if m == WM_MOUSEWHEEL && across { -turned } else { turned };
                glide(h, wheel(h, turned, across));
                return 0;
            }
            WM_TIMER if w == GLIDE => {
                step(h);
                return 0;
            }
            WM_KEYDOWN | WM_LBUTTONDOWN => stop(h),
            WM_RBUTTONDOWN => {
                // what is marked stays so under the click; elsewhere the caret goes there
                let (e, p) = (Edit(h), POINT { x: i32::from(l as i16), y: i32::from((l >> 16) as i16) });
                let at = e.send(EM_CHARFROMPOS, 0, &raw const p as isize).max(0) as usize;
                let (from, to) = e.marked();
                SetFocus(h);
                if at < from || at >= to {
                    e.mark(at, at);
                }
                return 0;
            }
            WM_RBUTTONUP => {
                let mut p = POINT { x: i32::from(l as i16), y: i32::from((l >> 16) as i16) };
                ClientToScreen(h, &mut p);
                PostMessageW(GetParent(h), WM_ASKED, 0, (p.y as isize) << 16 | (p.x as isize & 0xFFFF));
                return 0;
            }
            WM_CONTEXTMENU => {
                PostMessageW(GetParent(h), WM_ASKED, 0, l);
                return 0;
            }
            _ => {}
        }
        DefSubclassProc(h, m, w, l)
    }
}
const MK_CONTROL: usize = 8;
const MK_SHIFT: usize = 4;
/// In the place of a number of lines.
const WHOLE_PAGE: u32 = u32::MAX;
