//! The notepad: text files in tabs, in a window that looks like the rest of Smooth Desktop. It runs in a process of its own, only
//! while its window is open. The text field is the one of Windows, see `edit`.
#![allow(unsafe_op_in_unsafe_fn)]
mod acts;
mod dialog;
mod drop;
mod edit;
mod file;
mod find;
mod hue;
mod keys;
mod marks;
mod moves;
mod paint;
mod remember;
mod tabs;
mod text;

/// The class of its window, by which the bar knows it.
pub const CLASS: &str = "SmoothNotepad";
/// Its name; the one of Windows is called Notepad, too.
pub const NAME: &str = "Smooth Notepad";

use edit::{Edit, Scroll};
use paint::Hot;
use smooth_core::i18n::tr;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use text::{Encoding, Ends, Mixed, Text};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Ole::OleInitialize;
use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows_sys::Win32::UI::Controls::{EM_SETSEL, NMHDR, WM_MOUSELEAVE};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::scrollbar::Press;
use winrust_common::{caption, frost, style};

/// Something in the text, or where the caret is, has changed.
const WM_LOOK: u32 = WM_APP + 10;
/// A file was read by a thread: a `Came` in a box.
const WM_CAME: u32 = WM_APP + 11;
/// Something was typed into a field of the strip.
const WM_TYPED: u32 = WM_APP + 12;
/// What a thread found about a file: the number of its tab, and a `Stamp` in a box.
const WM_STAMP: u32 = WM_APP + 13;

/// The timers: the next picture while something moves, more of a large file, and a tip.
const NEXT: usize = 7;
const MORE: usize = 8;
const TIP: usize = 9;
/// In a large text it is looked for what is typed only once the typing pauses.
const PAUSE: usize = 10;
const LARGE: usize = 4 << 20;

const RED: u32 = 0x0030_30E0;
/// Files up to here are read at once, so that the first picture has the text in it.
const SMALL: u64 = 1 << 20;
/// So many characters at a time go into the window, for it to answer in between.
const PART: usize = 500_000;
/// Up to here it is known that undoing has led back to what is in the file.
const KNOWN: usize = 256 << 10;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Strip {
    None,
    Find,
    Replace,
    Line,
}

/// Where the caret is, and how many characters there are.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub(crate) struct At {
    line: usize,
    column: usize,
    marked: usize,
    all: usize,
}

/// The beginning of a line not far before the caret, and how many lines end before it. The text is not counted from its beginning
/// with every key.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
struct Anchor {
    at: usize,
    lines: usize,
}

/// A file in a tab.
pub(crate) struct Page {
    id: usize,
    edit: Edit,
    path: Option<PathBuf>,
    encoding: Encoding,
    ends: Ends,
    mixed: Option<Mixed>,
    hidden: Option<u16>,
    binary: bool,
    /// What the file was like when it was read or written last.
    stamp: Option<file::Stamp>,
    /// Another program has written to it, and nobody has said yet what is to happen.
    news: bool,
    dirty: bool,
    /// Another encoding or other ends of lines were chosen, or the file is not what it was: to be saved also without a new letter.
    turned: bool,
    /// A short text as it is in the file.
    known: Option<Vec<u16>>,
    /// What of a large file is not in the window yet, and how much is. Empty at first, while it is read.
    rest: Option<(Vec<u16>, usize)>,
    anchors: [Anchor; 2],
}

impl Page {
    fn name(&self) -> String {
        self.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| tr("Untitled").to_string(), |n| n.to_string_lossy().into_owned())
    }
    /// Percent, while it is still being read.
    fn coming(&self) -> Option<usize> {
        self.rest.as_ref().map(|(all, done)| (done * 100).checked_div(all.len()).unwrap_or(0))
    }
    /// By the name of the file.
    fn markdown(&self) -> bool {
        self.path.as_ref().and_then(|p| p.extension()).is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
    }
    fn untouched(&self) -> bool {
        self.path.is_none() && !self.dirty && self.rest.is_none() && unsafe { self.edit.len() } == 0
    }
    unsafe fn look(&mut self, wrap: bool) -> At {
        let (from, to) = self.edit.marked();
        let all = self.edit.len();
        let (line, column) = if wrap { self.counted(from) } else { let (line, start) = self.edit.line_of(from); (line, from - start.min(from)) };
        At { line: line + 1, column: column + 1, marked: to - from, all }
    }
    unsafe fn counted(&mut self, caret: usize) -> (usize, usize) {
        let [near, far] = self.anchors;
        let from = if near.at <= caret { near } else if far.at <= caret { far } else { Anchor::default() };
        let (lines, column) = find::count(&self.edit.slice(from.at, caret));
        let now = Anchor { at: caret - column, lines: from.lines + lines };
        // the other one stays behind: a little is often deleted right before the caret
        let back = if from.at > now.at.saturating_sub(1 << 16) { if from == near { far } else { from } } else { from };
        self.anchors = [now, if back.at <= now.at { back } else { Anchor::default() }];
        (now.lines, column)
    }
}

type Picture = fn(i32) -> Option<(i32, i32, Vec<u8>)>;
pub(crate) static ICON: std::sync::OnceLock<Picture> = std::sync::OnceLock::new();

pub(crate) struct App {
    window: HWND,
    pages: tabs::Tabs<Page>,
    next: usize,
    kept: remember::Kept,
    dpi: i32,
    ui_font: HFONT,
    small_font: HFONT,
    icon_font: HFONT,
    /// Of the signs for bold, italic and struck letters.
    sign_fonts: [HFONT; 3],
    face: &'static str,
    /// How wide the buttons with a word are.
    words: [i32; 3],
    menus: [i32; 3],
    hot: Hot,
    /// The list of this button is open.
    open: Option<Hot>,
    moves: moves::Moves,
    strip: Strip,
    fields: [HWND; 2],
    empty: [bool; 2],
    brush: HBRUSH,
    /// Large and small letters are not the same.
    case: bool,
    /// What was found: which one is marked, and how many there are.
    found: Option<(usize, usize)>,
    sought: Option<acts::Sought>,
    scroll: Scroll,
    at: At,
    /// What can be clicked in the line below, as it was painted.
    items: Vec<(Hot, RECT)>,
    /// A scrollbar that is held, and where.
    held: Option<(Hot, i32)>,
    /// A tab that is held: its number, and from where it is pulled. `true`: it is.
    pulled: Option<(usize, i32, bool)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    /// A look at the text is on its way already.
    static LOOKING: Cell<bool> = const { Cell::new(false) };
    /// The text is another one since the last look.
    static WRITTEN: Cell<bool> = const { Cell::new(false) };
    /// A question is open.
    static ASKING: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` unless the window is already being worked on (Windows calls back into us).
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The first of `faces` that this computer has.
unsafe fn face(faces: &[&'static str]) -> &'static str {
    let dc = GetDC(null_mut());
    let mut found = faces[faces.len() - 1];
    for name in faces {
        let f = CreateFontW(-14, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, 0, 0, wide(name).as_ptr());
        let old = SelectObject(dc, f);
        let mut got = [0u16; 64];
        let n = GetTextFaceW(dc, 64, got.as_mut_ptr());
        SelectObject(dc, old);
        DeleteObject(f);
        if String::from_utf16_lossy(&got[..(n.max(1) - 1) as usize]).eq_ignore_ascii_case(name) {
            found = name;
            break;
        }
    }
    ReleaseDC(null_mut(), dc);
    found
}

impl App {
    fn px(&self, v: i32) -> i32 {
        (v * self.dpi + 48) / 96
    }
    fn edit(&self) -> Option<Edit> {
        self.pages.now().map(|p| p.edit)
    }
    /// What lies over the picture of the window, where there is no glass.
    fn children(&self, p: &paint::Places) -> Vec<RECT> {
        std::iter::once(p.text).chain((0..p.fields.len()).map(|i| self.inner(p, i))).collect()
    }
    /// Where in its ground a field is written.
    fn inner(&self, p: &paint::Places, i: usize) -> RECT {
        let (r, high) = (p.fields[i], self.px(18));
        let top = r.top + (r.bottom - r.top - high) / 2;
        let end = if i == 0 && self.strip != Strip::Line { paint::FOUND } else { 12 };
        RECT { left: r.left + self.px(11), top, right: (r.right - self.px(end)).max(r.left + self.px(30)), bottom: top + high }
    }
    unsafe fn dress_page(&self, e: Edit) {
        e.dress(self.face, self.kept.size, paint::sheet(), paint::ink());
        e.margin(self.px(14));
        e.zoom(self.kept.zoom);
        e.wrap(self.kept.wrap);
    }
    /// A new tab, not shown yet.
    unsafe fn add(&mut self, h: HWND) -> Option<usize> {
        let edit = Edit::new(h)?;
        self.dress_page(edit);
        self.next += 1;
        self.pages.open(Page {
            id: self.next, edit, path: None, encoding: text::NEW, ends: Ends::Crlf, mixed: None, hidden: None, binary: false,
            stamp: None, news: false, dirty: false, turned: false, known: None, rest: None, anchors: Default::default(),
        });
        Some(self.next)
    }
    fn page(&mut self, id: usize) -> Option<&mut Page> {
        self.pages.iter_mut().find(|p| p.id == id)
    }
    /// Puts a file into its tab, as much at once as goes quickly.
    unsafe fn fill(&mut self, h: HWND, id: usize, t: Text, stamp: Option<file::Stamp>) {
        let zoom = self.kept.zoom;
        let Some(p) = self.page(id) else { return };
        let n = part(&t.units, 0);
        p.edit.set(&t.units[..n]);
        p.edit.zoom(zoom); // another text takes it away
        (p.encoding, p.ends, p.mixed, p.hidden, p.binary, p.stamp) = (t.encoding, t.ends, t.mixed, t.hidden, t.binary, stamp);
        (p.dirty, p.turned, p.news, p.anchors) = (false, false, false, Default::default());
        p.known = (t.units.len() <= KNOWN).then(|| t.units.clone());
        p.rest = (n < t.units.len()).then_some((t.units, n));
        p.edit.locked(p.binary || p.rest.is_some());
        if p.rest.is_some() {
            SetTimer(h, MORE, 1, None);
        }
        self.sought = None;
    }
    /// Another part of the files that are still coming. Says whether there is more.
    unsafe fn more(&mut self) -> bool {
        let now = self.pages.now().map(|p| p.id);
        // first the one that is looked at
        let all = self.pages.iter_mut().filter(|p| p.rest.as_ref().is_some_and(|r| !r.0.is_empty()));
        let Some(p) = all.max_by_key(|p| Some(p.id) == now) else { return false };
        let Some((units, done)) = &mut p.rest else { return false };
        let n = part(units, *done);
        p.edit.locked(false);
        let ok = p.edit.add(&units[*done..n]);
        *done = n;
        let over = n >= units.len();
        // a part that is missing may never be saved
        p.binary |= !ok;
        p.edit.locked(p.binary || !over);
        if over {
            p.rest = None;
        }
        self.pages.all().iter().any(|p| p.rest.as_ref().is_some_and(|r| !r.0.is_empty()))
    }
    /// Looks at the text again: what stands in the line below, and whether it has to be saved. Says what has to be painted.
    unsafe fn look(&mut self, written: bool) -> (bool, bool) {
        let wrap = self.kept.wrap;
        if written {
            self.sought = None;
        }
        let Some(p) = self.pages.now_mut() else { return (false, false) };
        let (at, dirty) = (p.look(wrap), p.rest.is_none() && (p.turned || p.edit.changed()) && !(p.path.is_none() && p.edit.len() == 0));
        let tabs = std::mem::replace(&mut p.dirty, dirty) != dirty;
        (std::mem::replace(&mut self.at, at) != at, tabs)
    }
}
/// Where a part that begins at `from` ends: not between the halves of a character.
fn part(units: &[u16], from: usize) -> usize {
    let to = (from + PART).min(units.len());
    if to < units.len() && (0xD800..0xDC00).contains(&units[to - 1]) { to - 1 } else { to }
}

/// What a thread has read.
struct Came {
    id: usize,
    what: std::io::Result<(Text, Option<file::Stamp>)>,
}

unsafe fn again(h: HWND, r: RECT) {
    InvalidateRect(h, &r, 0);
}
unsafe fn all_again(h: HWND) {
    InvalidateRect(h, null(), 0);
}
/// The tabs, or the line below.
unsafe fn around(h: HWND, tabs: bool, below: bool) {
    let Some(p) = with(|a| a.places()) else { return all_again(h) };
    if tabs {
        again(h, RECT { left: 0, top: 0, right: paint::client(h).right, bottom: caption::height(h) });
    }
    if below {
        again(h, p.line);
    }
}

/// Puts the fields and the text where they belong.
unsafe fn arrange(h: HWND) {
    if IsIconic(h) != 0 {
        return;
    }
    with(|a| {
        let p = a.places();
        if let Some(e) = a.edit() {
            e.place(p.text);
            a.scroll = e.scrolled();
        }
        for (i, f) in a.fields.into_iter().enumerate() {
            if i < p.fields.len() {
                let r = a.inner(&p, i);
                SetWindowPos(f, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            } else {
                ShowWindow(f, SW_HIDE);
            }
        }
    });
}

/// Shows the tab that is chosen now in the place of the others. It is painted before it can be seen.
unsafe fn shown(h: HWND) {
    let Some(Some(e)) = with(|a| {
        a.sought = None;
        a.edit()
    }) else { return };
    let glass = frost::on(h);
    if IsWindowVisible(e.0) == 0 {
        frost::sheer(e.0, glass, 0, None);
        arrange(h);
        SetWindowPos(e.0, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        RedrawWindow(e.0, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
        GdiFlush();
        // What was painted is only there with the next picture of the screen. Seen any sooner it would be a white area.
        if glass { windows_sys::Win32::Graphics::Dwm::DwmFlush(); }
    } else {
        arrange(h);
    }
    frost::sheer(e.0, glass, paint::kept(), None);
    let others: Vec<Edit> = with(|a| a.pages.all().iter().map(|p| p.edit).filter(|o| *o != e).collect()).unwrap_or_default();
    for o in others {
        ShowWindow(o.0, SW_HIDE);
    }
    if GetActiveWindow() == h {
        SetFocus(e.0);
    }
    named(h);
    look_now(h, false);
    all_again(h);
}
unsafe fn named(h: HWND) {
    let Some(name) = with(|a| a.pages.now().map(|p| p.name())).flatten() else { return };
    let (new, mut old) = (wide(&format!("{name} – {NAME}")), [0u16; 400]);
    let n = GetWindowTextW(h, old.as_mut_ptr(), 400).max(0) as usize;
    if old[..n] != new[..new.len() - 1] {
        SetWindowTextW(h, new.as_ptr());
    }
}
unsafe fn look_now(h: HWND, written: bool) {
    if let Some((below, tabs)) = with(|a| a.look(written)) {
        around(h, tabs, below);
    }
}

/// Colours and glass, as the bar has them now.
unsafe fn dress(h: HWND) {
    style::reload();
    frost::frame(h);
    let p = style::pal();
    hue::set((!style::high_contrast()).then_some((p.active, p.text)));
    let dark = i32::from(!style::style().light());
    DwmSetWindowAttribute(h, 20, &dark as *const _ as _, 4);
    // Without a border Windows would leave the corners as they are.
    let corners = if style::style().square() { 1i32 } else { 2 };
    DwmSetWindowAttribute(h, 33, &corners as *const _ as _, 4);
    caption::dress(h, paint::ground(), p.text);
    caption::give_room(h, caption::Room { height: paint::TITLE, draw: draw_title, takes: takes_title });
    style::menus();
    let glass = frost::on(h);
    with(|a| {
        smooth_core::i18n::set_language(language());
        paint::fonts(a);
        let now = a.edit();
        for e in a.pages.all().iter().map(|p| p.edit).collect::<Vec<_>>() {
            e.dress(a.face, a.kept.size, paint::sheet(), paint::ink());
            e.zoom(a.kept.zoom);
            frost::sheer(e.0, glass, if Some(e) == now { paint::kept() } else { 0 }, None);
        }
        let old = std::mem::replace(&mut a.brush, CreateSolidBrush(paint::field()));
        DeleteObject(old as _);
        for f in a.fields {
            SendMessageW(f, WM_SETFONT, a.ui_font as usize, 1);
            frost::field(f, glass, paint::field(), paint::ground(), frost::bars());
            InvalidateRect(f, null(), 1);
        }
    });
    arrange(h);
    RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
}
static LANGUAGE: std::sync::OnceLock<fn() -> &'static str> = std::sync::OnceLock::new();
fn language() -> &'static str {
    LANGUAGE.get().map_or("en", |f| f())
}

/// A question over the window. Without an answer it is `None`.
unsafe fn ask(h: HWND, heading: &str, lines: &[String], buttons: &[&str]) -> Option<usize> {
    if ASKING.replace(true) {
        return None;
    }
    rust_explorer::lend::tip(h, "", RECT::default());
    let said = rust_explorer::lend::ask(h, NAME, heading, lines, buttons);
    ASKING.set(false);
    said
}

unsafe fn draw_title(_: HWND, dc: HDC) -> bool {
    with(|a| paint::title(a, dc)).is_some()
}
unsafe fn takes_title(_: HWND, x: i32, y: i32) -> bool {
    with(|a| a.hit(x, y) != Hot::None) == Some(true)
}

unsafe fn paint_window(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let done = with(|a| paint::window(a, h, dc, ps.rcPaint)).is_some();
    EndPaint(h, &ps);
    if !done {
        InvalidateRect(h, &ps.rcPaint, 0);
    }
}

unsafe fn pointed(h: HWND, x: i32, y: i32) {
    let changed = with(|a| {
        if let Some((what, grab)) = a.held {
            let (p, e) = (a.places(), a.edit()?);
            let at = a.scroll.at;
            let [down, across] = a.bars(&p);
            e.scroll_to(if what == Hot::Down { (at.0, down.drag(grab, y)) } else { (across.drag(grab, x), at.1) });
            return None;
        }
        if let Some((id, from, moved)) = a.pulled {
            if moved || (x - from).abs() > a.px(6) {
                a.pulled = Some((id, from, true));
                let (p, at) = (a.places(), a.pages.all().iter().position(|t| t.id == id)?);
                // over another one: it takes that place
                let to = p.tabs.iter().position(|r| x >= r.left && x < r.right)?;
                if to != at {
                    a.pages.carry(at, to);
                    return Some(Hot::None);
                }
            }
            return None;
        }
        let hot = a.hit(x, y);
        (std::mem::replace(&mut a.hot, hot) != hot).then_some(hot)
    }).flatten();
    if changed.is_some() {
        rust_explorer::lend::tip(h, "", RECT::default());
        SetTimer(h, TIP, 450, None);
        all_again(h);
    }
    TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 });
}

/// What something is for, or the whole path of a file.
unsafe fn tip(h: HWND) {
    KillTimer(h, TIP);
    let it = with(|a| {
        let text = match a.hot {
            Hot::Tab(i) => a.pages.all().get(i)?.path.as_ref()?.to_string_lossy().into_owned(),
            Hot::Add => tr("New tab").into(),
            Hot::Heading => tr("Heading").into(),
            Hot::List => tr("List").into(),
            Hot::Bold => format!("{} (Ctrl+B)", tr("Bold")),
            Hot::Italic => format!("{} (Ctrl+I)", tr("Italic")),
            Hot::Struck => tr("Strikethrough").into(),
            Hot::Link => tr("Link").into(),
            Hot::Table => tr("Table").into(),
            Hot::Plain => tr("Clear formatting").into(),
            Hot::Gear => tr("Settings").into(),
            Hot::Case => tr("Match case").into(),
            Hot::Before => tr("Previous match").into(),
            Hot::Next => tr("Next match").into(),
            _ => return None,
        };
        Some((text, a.place_of(a.hot)?))
    });
    if let Some(Some((text, r))) = it {
        rust_explorer::lend::tip(h, &text, r);
    }
}

unsafe fn pressed(h: HWND, x: i32, y: i32) {
    let Some(what) = with(|a| a.hit(x, y)) else { return };
    rust_explorer::lend::tip(h, "", RECT::default());
    match what {
        Hot::Tab(i) => {
            let id = with(|a| a.pages.all().get(i).map(|p| p.id)).flatten();
            acts::go(h, i);
            with(|a| a.pulled = id.map(|id| (id, x, false)));
            SetCapture(h);
        }
        Hot::Close(i) => {
            acts::close(h, i);
        }
        Hot::Add => acts::command(h, keys::NEW),
        Hot::File | Hot::Edit | Hot::View | Hot::Gear | Hot::Heading | Hot::List | Hot::Table => acts::menu(h, what),
        Hot::Bold => acts::command(h, keys::BOLD),
        Hot::Italic => acts::command(h, keys::ITALIC),
        Hot::Struck => acts::command(h, keys::STRUCK),
        Hot::Link => acts::command(h, keys::LINK),
        Hot::Plain => acts::command(h, keys::PLAIN),
        Hot::Case => acts::turn_case(h),
        Hot::Before => acts::command(h, keys::BEFORE),
        Hot::Next => acts::command(h, keys::NEXT),
        Hot::Replace => acts::replace(h, false),
        Hot::All => acts::replace(h, true),
        Hot::Shut => acts::strip(h, Strip::None),
        Hot::Again => acts::read_again(h),
        Hot::Leave => acts::leave(h),
        Hot::Line => acts::command(h, keys::LINE),
        Hot::Zoom | Hot::Ends | Hot::Encoding => acts::choose(h, what),
        Hot::Down | Hot::Across => {
            with(|a| {
                let (p, e) = (a.places(), a.edit()?);
                edit::stop(e.0);
                let ([down, across], at) = (a.bars(&p), a.scroll.at);
                let press = if what == Hot::Down { down.press(at.1, y) } else { across.press(at.0, x) };
                match press? {
                    Press::Grab(grab) => a.held = Some((what, grab)),
                    Press::Page(to) => e.scroll_to(if what == Hot::Down { (at.0, to) } else { (to, at.1) }),
                }
                Some(())
            });
            SetCapture(h);
            all_again(h);
        }
        Hot::None => {}
    }
}

unsafe fn down(vk: u16) -> bool {
    GetKeyState(i32::from(vk)) < 0
}
/// A key before it reaches the field it is for. True when nothing more is to happen with it.
unsafe fn key(h: HWND, to: HWND, vk: u16) -> bool {
    let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
    let Some((fields, strip)) = with(|a| (a.fields, a.strip)) else { return false };
    let field = fields.iter().position(|f| *f == to && !to.is_null());
    if vk == VK_ESCAPE && strip != Strip::None {
        acts::strip(h, Strip::None);
        return true;
    }
    let c = keys::command(vk, ctrl, shift, alt);
    if let Some(i) = field {
        match vk {
            VK_RETURN if strip == Strip::Line => acts::go_to_line(h),
            VK_RETURN if i == 1 => acts::replace(h, false),
            VK_RETURN => acts::command(h, if shift { keys::BEFORE } else { keys::NEXT }),
            VK_TAB if !ctrl => {
                let other = if strip == Strip::Replace { fields[1 - i] } else { to };
                SetFocus(other);
                SendMessageW(other, EM_SETSEL as u32, 0, -1);
            }
            0x41 if ctrl && !alt => {
                SendMessageW(to, EM_SETSEL as u32, 0, -1);
            }
            VK_BACK if ctrl && !alt => winrust_common::edits::delete_word(to),
            // cut, copy and the like are for the field
            _ if c.is_some_and(|c| (keys::UNDO..=keys::ALL).contains(&c)) => return false,
            _ => match c {
                Some(c) => acts::command(h, c),
                None => return false,
            },
        }
        return true;
    }
    if let Some(c) = c {
        acts::command(h, c);
        return true;
    }
    if vk == VK_RETURN && (shift || ctrl) && !alt {
        // a line of its own, where the text field would begin a new one inside of the same
        if let Some(Some(e)) = with(|a| a.edit()) {
            if GetWindowLongW(e.0, GWL_STYLE) as u32 & windows_sys::Win32::UI::WindowsAndMessaging::ES_READONLY as u32 == 0 {
                let (from, to) = e.marked();
                e.put(from, to, &[13]);
            }
        }
        return true;
    }
    keys::stray(vk, ctrl, shift, alt)
}

/// The point of a mouse message.
fn point(lp: LPARAM) -> (i32, i32) {
    (i32::from(lp as i16), i32::from((lp >> 16) as i16))
}

/// A path in a message from another notepad: is this file open here?
const HAVE: usize = 0x534E_5031;
unsafe fn have(h: HWND, lp: LPARAM) -> bool {
    let c = &*(lp as *const COPYDATASTRUCT);
    if c.dwData != HAVE || c.lpData.is_null() || c.cbData > 1 << 17 || ASKING.get() {
        return false;
    }
    let units: Vec<u16> = (0..c.cbData as usize / 2).map(|i| (c.lpData as *const u16).add(i).read_unaligned()).collect();
    let path = PathBuf::from(String::from_utf16_lossy(&units));
    let Some(i) = with(|a| acts::open_at(a, &path)).flatten() else { return false };
    acts::go(h, i);
    if IsIconic(h) != 0 {
        ShowWindow(h, SW_RESTORE);
    }
    SetForegroundWindow(h);
    true
}
/// Another window of ours that has the file comes to the front with it.
unsafe fn elsewhere(h: HWND, path: &Path) -> bool {
    let units: Vec<u16> = path.to_string_lossy().encode_utf16().collect();
    let c = COPYDATASTRUCT { dwData: HAVE, cbData: (units.len() * 2) as u32, lpData: units.as_ptr() as _ };
    let (class, mut o) = (wide(CLASS), null_mut());
    loop {
        o = FindWindowExW(null_mut(), o, class.as_ptr(), null());
        if o.is_null() {
            return false;
        }
        if o == h {
            continue;
        }
        let (mut pid, mut said) = (0, 0);
        GetWindowThreadProcessId(o, &mut pid);
        AllowSetForegroundWindow(pid);
        SendMessageTimeoutW(o, WM_COPYDATA, h as usize, &raw const c as isize, SMTO_ABORTIFHUNG, 500, &mut said);
        if said == 1 {
            return true;
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == style::msg() && m != 0 {
        if wp == style::GLASS {
            // the text itself stays as it is, which may be a long one
            style::reload();
            frost::frame(h);
            let glass = frost::on(h);
            with(|a| {
                if let Some(e) = a.edit() {
                    frost::sheer(e.0, glass, paint::kept(), None);
                }
                for f in a.fields {
                    frost::field(f, glass, paint::field(), paint::ground(), frost::bars());
                }
            });
            RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
        } else {
            dress(h);
        }
        return 0;
    }
    match m {
        WM_PAINT => {
            paint_window(h);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER if wp == NEXT => {
            all_again(h);
            0
        }
        WM_TIMER if wp == MORE => {
            if with(|a| a.more()) == Some(false) {
                KillTimer(h, MORE);
            }
            look_now(h, false);
            around(h, false, true);
            0
        }
        WM_TIMER if wp == PAUSE => {
            KillTimer(h, PAUSE);
            acts::typed(h);
            0
        }
        WM_TIMER if wp == TIP => {
            tip(h);
            0
        }
        WM_SIZE => {
            arrange(h);
            all_again(h);
            0
        }
        WM_GETMINMAXINFO => {
            let dpi = GetDpiForWindow(h).max(96) as i32;
            (*(lp as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 380 * dpi / 96, y: 260 * dpi / 96 };
            0
        }
        WM_DPICHANGED => {
            with(|a| {
                a.dpi = i32::from(wp as u16);
                rust_explorer::lend::scale(a.dpi as u32);
                paint::fonts(a);
                for p in a.pages.all() {
                    p.edit.margin(a.px(14));
                }
                for f in a.fields {
                    SendMessageW(f, WM_SETFONT, a.ui_font as usize, 1);
                }
            });
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            arrange(h);
            all_again(h);
            0
        }
        WM_SETFOCUS => {
            if let Some(Some(e)) = with(|a| a.edit()) {
                SetFocus(e.0);
            }
            0
        }
        WM_ACTIVATE => {
            let done = DefWindowProcW(h, m, wp, lp);
            if wp as u16 != 0 {
                acts::ask_disk(h);
            } else {
                rust_explorer::lend::tip(h, "", RECT::default());
            }
            done
        }
        // both come while something is being done to the text, so they are only noted
        WM_COMMAND if lp != 0 => {
            let (what, of) = ((wp >> 16) as u32, lp as HWND);
            const EN_CHANGE: u32 = 0x0300;
            if what == EN_CHANGE {
                let mut class = [0u16; 8];
                GetClassNameW(of, class.as_mut_ptr(), 8);
                if class.starts_with(&[b'R' as u16]) {
                    WRITTEN.set(true);
                    look_soon(h);
                } else {
                    PostMessageW(h, WM_TYPED, 0, 0);
                }
            }
            0
        }
        WM_COMMAND => {
            acts::command(h, wp & 0xFFFF);
            0
        }
        WM_NOTIFY => {
            const EN_SELCHANGE: u32 = 0x0702;
            if (*(lp as *const NMHDR)).code == EN_SELCHANGE {
                look_soon(h);
            }
            0
        }
        WM_LOOK => {
            LOOKING.set(false);
            look_now(h, WRITTEN.take());
            0
        }
        edit::WM_PAINTED => {
            let moved = with(|a| {
                let e = a.edit().filter(|e| e.0 as usize == wp)?;
                let now = e.scrolled();
                (std::mem::replace(&mut a.scroll, now) != now).then(|| a.places())
            });
            match moved {
                Some(Some(p)) => {
                    again(h, p.down);
                    again(h, p.across);
                }
                Some(None) => {}
                None => _ = PostMessageW(h, m, wp, lp),
            }
            0
        }
        edit::WM_ASKED => {
            acts::context(h, lp);
            0
        }
        edit::WM_ZOOMED => {
            acts::command(h, if wp != 0 { keys::LARGER } else { keys::SMALLER });
            0
        }
        WM_TYPED => {
            if with(|a| a.at.all > LARGE) == Some(true) {
                SetTimer(h, PAUSE, 250, None);
            } else {
                acts::typed(h);
            }
            0
        }
        WM_CAME => {
            acts::came(h, *Box::from_raw(wp as *mut Came));
            0
        }
        WM_STAMP => {
            acts::stamped(h, wp, *Box::from_raw(lp as *mut Option<file::Stamp>));
            0
        }
        drop::WM_FILES => {
            acts::open(h, *Box::from_raw(wp as *mut Vec<PathBuf>));
            0
        }
        WM_DROPFILES => {
            let files = drop::paths(wp as _);
            DragFinish(wp as _);
            SetForegroundWindow(h);
            acts::open(h, files);
            0
        }
        WM_COPYDATA => have(h, lp) as LRESULT,
        WM_CTLCOLOREDIT => {
            let Some(brush) = with(|a| a.brush) else { return DefWindowProcW(h, m, wp, lp) };
            SetTextColor(wp as HDC, style::pal().text);
            SetBkColor(wp as HDC, paint::field());
            brush as LRESULT
        }
        WM_MEASUREITEM | WM_DRAWITEM if rust_explorer::shared_menu::message(h, m, lp) => 1,
        WM_MOUSEMOVE => {
            let (x, y) = point(lp);
            pointed(h, x, y);
            0
        }
        WM_MOUSELEAVE => {
            with(|a| a.hot = Hot::None);
            KillTimer(h, TIP);
            rust_explorer::lend::tip(h, "", RECT::default());
            all_again(h);
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = point(lp);
            pressed(h, x, y);
            0
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => {
            if with(|a| a.held.take().is_some() | a.pulled.take().is_some()) == Some(true) {
                if m == WM_LBUTTONUP {
                    ReleaseCapture();
                }
                all_again(h);
            }
            0
        }
        WM_MBUTTONUP => {
            let (x, y) = point(lp);
            if let Some(Hot::Tab(i) | Hot::Close(i)) = with(|a| a.hit(x, y)) {
                acts::close(h, i);
            }
            0
        }
        // the wheel turns what is under it, also beside the text
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            if let Some(Some(e)) = with(|a| a.edit()) {
                SendMessageW(e.0, m, wp, lp);
            }
            0
        }
        WM_SYSCOMMAND if wp & 0xFFF0 == SC_KEYMENU as usize && lp == 0 => {
            acts::menu(h, Hot::File);
            0
        }
        WM_EXITSIZEMOVE => {
            with(|a| {
                a.kept.place = remember::place_of(h);
                remember::save(&a.kept);
            });
            0
        }
        WM_CLOSE => {
            if acts::may_end(h) {
                with(|a| {
                    a.kept.place = remember::place_of(h);
                    remember::save(&a.kept);
                });
                DestroyWindow(h);
            } else {
                ShutdownBlockReasonDestroy(h);
            }
            0
        }
        WM_QUERYENDSESSION => {
            if with(|a| a.pages.all().iter().any(|p| p.dirty)) == Some(false) {
                return 1;
            }
            // Windows shows this sentence, and comes back here if the user does
            ShutdownBlockReasonCreate(h, wide(tr("There are changes that are not saved")).as_ptr());
            PostMessageW(h, WM_CLOSE, 0, 0);
            0
        }
        WM_DESTROY => {
            APP.with(|a| a.borrow_mut().take());
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}
unsafe fn look_soon(h: HWND) {
    if !LOOKING.replace(true) {
        PostMessageW(h, WM_LOOK, 0, 0);
    }
}

/// The notepad until its window is closed, with these files. `lang` says which language the bar speaks now.
/// `icon`: its picture in this size, as width, height and premultiplied BGRA.
pub fn run(files: Vec<PathBuf>, lang: fn() -> &'static str, icon: Picture) {
    let _ = LANGUAGE.set(lang);
    let _ = ICON.set(icon);
    smooth_core::i18n::set_language(language());
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        OleInitialize(null());
        let mut files: Vec<PathBuf> = files.into_iter().map(|f| std::path::absolute(&f).unwrap_or(f)).collect();
        // one that is open already is not opened a second time
        let all = files.len();
        files.retain(|f| !elsewhere(null_mut(), f));
        if all > 0 && files.is_empty() {
            return;
        }
        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());
        let instance = GetModuleHandleW(null());
        let class = wide(CLASS);
        let others = !FindWindowW(class.as_ptr(), null()).is_null();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..std::mem::zeroed() });
        let dpi = GetDpiForSystem() as i32;
        let p = winrust_common::place::centered(900 * dpi / 96, 640 * dpi / 96);
        // without WS_CLIPCHILDREN: the glass under the text is ours to paint
        let h = CreateWindowExW(0, class.as_ptr(), wide(NAME).as_ptr(), WS_OVERLAPPEDWINDOW, p.x, p.y, p.w, p.h, null_mut(), null_mut(), instance, null());
        if h.is_null() {
            return;
        }
        let dpi = GetDpiForWindow(h).max(96) as i32;
        rust_explorer::lend::scale(dpi as u32);
        let field = || CreateWindowExW(0, wide("EDIT").as_ptr(), null(), WS_CHILD | WS_CLIPSIBLINGS | ES_AUTOHSCROLL as u32, 0, 0, 10, 10, h, null_mut(), instance, null());
        let mut app = App {
            window: h,
            pages: Default::default(), next: 0, kept: remember::load(), dpi, ui_font: null_mut(), small_font: null_mut(), icon_font: null_mut(), sign_fonts: [null_mut(); 3],
            face: face(&["Cascadia Mono", "Consolas"]), words: [0; 3], menus: [0; 3], hot: Hot::None, open: None, moves: Default::default(), strip: Strip::None,
            fields: [field(), field()], empty: [true; 2], brush: null_mut(), case: false, found: None, sought: None, scroll: Scroll::default(),
            at: At::default(), items: vec![], held: None, pulled: None,
        };
        paint::fonts(&mut app);
        if app.add(h).is_none() {
            DestroyWindow(h);
            return;
        }
        let place = app.kept.place;
        APP.with(|a| *a.borrow_mut() = Some(app));
        dress(h);
        DragAcceptFiles(h, 1);
        let late = acts::open_first(h, files);
        rust_explorer::lend::show_painted(h, || {
            remember::show(h, place, if others { 28 * dpi / 96 } else { 0 });
            // not before: shown in a window that is not, the text field never paints itself
            shown(h);
        });
        if GetForegroundWindow() != h {
            winrust_common::fg::force(h);
        }
        with(|a| a.edit()).flatten().map(|e| SetFocus(e.0));
        acts::complain(h, late);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && !msg.hwnd.is_null() && GetAncestor(msg.hwnd, GA_ROOT) == h && key(h, msg.hwnd, msg.wParam as u16) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
