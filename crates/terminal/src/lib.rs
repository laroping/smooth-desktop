//! The terminal: tabs of PowerShell or Command Prompt in a window that looks like the rest of Smooth Desktop.
//! It runs in a process of its own, only while its window is open.
#![allow(unsafe_op_in_unsafe_fn)]
mod keys;
mod moves;
mod paint;
mod pty;

/// The class of its window, by which the bar knows it.
pub const CLASS: &str = "SmoothTerminal";

use pty::{Pty, WM_ENDED, WM_OUTPUT};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::{caption, frost, style};

const CF_TEXT_WIDE: u32 = 13;
const WM_MOUSE_LEFT: u32 = 0x02A3;
const FONT_SIZE: i32 = 15;

/// A shell that can be opened in a tab.
#[derive(Clone)]
struct Shell {
    name: &'static str,
    /// As `--shell=` has it.
    short: &'static str,
    command: String,
}

struct Tab {
    id: usize,
    name: &'static str,
    parser: vt100::Parser,
    pty: Pty,
}

#[derive(Clone, Copy, PartialEq)]
enum Hot {
    None,
    Tab(usize),
    Close(usize),
    Add,
    Choose,
    /// A row of the list of shells.
    Row(usize),
}

struct Layout {
    tabs: Vec<RECT>,
    closes: Vec<RECT>,
    add: RECT,
    choose: RECT,
}

struct App {
    shells: Vec<Shell>,
    tabs: Vec<Tab>,
    active: usize,
    next: usize,
    dpi: i32,
    zoom: i32,
    font: HFONT,
    bold_font: HFONT,
    ui_font: HFONT,
    /// Width and height of one character.
    cell: (i32, i32),
    hot: Hot,
    /// The list of shells is open, with this row marked.
    menu: Option<usize>,
    /// From where to where text is marked, as (row, column) of what is shown.
    selection: Option<((u16, u16), (u16, u16))>,
    selecting: bool,
    /// The first half of a character that comes in two.
    half: Option<u16>,
    wheel: i32,
    moves: moves::Moves,
    /// Lines scrolled back.
    back: usize,
    /// The row of the list of shells that is marked, also while the list goes.
    marked: usize,
    /// Where the caret was painted last, as (row, column).
    caret: Option<(u16, u16)>,
}

/// The timer of the next picture, while something moves.
const NEXT: usize = 7;

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

/// Runs `f` unless the window is already being worked on (Windows calls back into us).
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// What is typed has the colour of all other text, and not yellow for a command and grey for its options. Who has chosen colours
/// in a profile, which was read by then, keeps them.
const PLAIN: &str = concat!(
    " -NoExit -Command \"try { $e = [string][char]27; $o = Get-PSReadLineOption; if ($o.CommandColor -eq ($e + '[93m')) { $c = @{}; ",
    "foreach ($n in 'Command','Parameter','Operator','String','Number','Variable','Keyword','Member','Type') { $c[$n] = $e + '[39m' }; ",
    "Set-PSReadLineOption -Colors $c } } catch {}; Remove-Variable e,o,c,n -ErrorAction Ignore\""
);

fn shells() -> Vec<Shell> {
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mut v = vec![];
    let programs = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let new = format!(r"{programs}\PowerShell\7\pwsh.exe");
    if std::path::Path::new(&new).exists() {
        v.push(Shell { name: "PowerShell 7", short: "pwsh", command: format!("\"{new}\" -NoLogo{PLAIN}") });
    }
    v.push(Shell { name: "PowerShell", short: "powershell", command: format!("\"{system}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe\" -NoLogo{PLAIN}") });
    v.push(Shell { name: "Command Prompt", short: "cmd", command: format!("\"{system}\\System32\\cmd.exe\"") });
    v
}

/// What it was started with: `--shell=cmd`, and the folder to start in.
fn asked(args: impl Iterator<Item = String>) -> (Option<String>, Option<String>) {
    let (mut shell, mut dir) = (None, None);
    for a in args {
        match a.strip_prefix("--shell=") {
            Some(s) => shell = Some(s.to_lowercase()),
            None if !a.starts_with("--") && std::path::Path::new(&a).is_dir() => dir = Some(a),
            None => {}
        }
    }
    (shell, dir)
}

unsafe fn font(face: &str, px: i32, weight: i32) -> HFONT {
    let name = wide(face);
    // the letters of the file manager
    CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, name.as_ptr())
}

/// The first of `faces` that this computer has.
unsafe fn face(faces: &[&'static str]) -> &'static str {
    let dc = GetDC(null_mut());
    let mut found = faces[faces.len() - 1];
    for name in faces {
        let f = font(name, 14, 400);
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

    unsafe fn fonts(&mut self) {
        for f in [self.font, self.bold_font, self.ui_font] {
            if !f.is_null() {
                DeleteObject(f);
            }
        }
        let mono = face(&["Cascadia Mono", "Consolas"]);
        let size = self.px(FONT_SIZE + self.zoom);
        (self.font, self.bold_font) = (font(mono, size, 400), font(mono, size, 700));
        self.ui_font = font(style::ui_face(), self.px(13), 400);
        let dc = GetDC(null_mut());
        let old = SelectObject(dc, self.font);
        let mut tm: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut tm);
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
        self.cell = (tm.tmAveCharWidth.max(1), (tm.tmHeight + self.px(2)).max(1));
    }

    /// Where the grid begins, below the tabs.
    fn origin(&self) -> (i32, i32) {
        (self.px(14), self.px(48))
    }

    /// Columns and rows that fit a client area of this size, its title bar taken off.
    fn grid(&self, width: i32, height: i32) -> (u16, u16) {
        let (x, y) = self.origin();
        let cols = (width - 2 * x) / self.cell.0;
        let rows = (height - y - self.px(8)) / self.cell.1;
        (cols.clamp(10, 500) as u16, rows.clamp(2, 300) as u16)
    }

    fn layout(&self, width: i32) -> Layout {
        // Heights and buttons have an odd number of pixels: the lines of a sign have a middle one.
        let (top, gap, side, close) = (self.px(8), self.px(4), self.px(30) | 1, self.px(20) | 1);
        let bottom = top + winrust_common::signs::tab_height(self.dpi as f32 / 96.0);
        let inset = (bottom - top - close) / 2;
        let n = self.tabs.len().max(1) as i32;
        let w = ((width - self.px(24) - 2 * (side + gap)) / n - gap).min(self.px(220)).max(self.px(44));
        let mut x = self.px(12);
        let (mut tabs, mut closes) = (vec![], vec![]);
        for _ in &self.tabs {
            tabs.push(RECT { left: x, top, right: x + w, bottom });
            closes.push(RECT { left: x + w - inset - close, top: top + inset, right: x + w - inset, bottom: top + inset + close });
            x += w + gap;
        }
        // as wide as its round tile, so that it is as far from the tab as in the file manager
        let plus = winrust_common::signs::plus_width(self.dpi as f32 / 96.0);
        let add = RECT { left: x, top, right: x + plus, bottom };
        let choose = RECT { left: x + plus + gap, top, right: x + plus + side + gap, bottom };
        Layout { tabs, closes, add, choose }
    }

    /// The list under the arrow: its panel, and one row for each shell.
    fn menu_rects(&self, width: i32) -> (RECT, Vec<RECT>) {
        let choose = self.layout(width).choose;
        let (w, row, pad) = (self.px(196).min(width), self.px(34), self.px(5));
        let left = choose.left.min(width - w - self.px(8)).max(0);
        let top = choose.bottom + self.px(6);
        let rows = (0..self.shells.len() as i32).map(|i| RECT { left: left + pad, top: top + pad + i * row, right: left + w - pad, bottom: top + pad + (i + 1) * row }).collect();
        (RECT { left, top, right: left + w, bottom: top + 2 * pad + self.shells.len() as i32 * row }, rows)
    }

    /// What a click hits in the list that has just been closed.
    fn hit_open(&self, width: i32, x: i32, y: i32) -> Hot {
        let row = self.menu_rects(width).1.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
        row.map_or(Hot::None, Hot::Row)
    }

    fn hit(&self, width: i32, x: i32, y: i32) -> Hot {
        let l = self.layout(width);
        let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        if self.menu.is_some() {
            if let Some(i) = self.menu_rects(width).1.iter().position(inside) {
                return Hot::Row(i);
            }
        }
        if let Some(i) = l.closes.iter().position(inside) {
            Hot::Close(i)
        } else if let Some(i) = l.tabs.iter().position(inside) {
            Hot::Tab(i)
        } else if inside(&l.add) {
            Hot::Add
        } else if inside(&l.choose) {
            Hot::Choose
        } else {
            Hot::None
        }
    }

    /// The character under a point, kept inside the grid.
    fn cell_at(&self, x: i32, y: i32) -> (u16, u16) {
        let (ox, oy) = self.origin();
        let (rows, cols) = self.tabs.get(self.active).map_or((1, 1), |t| t.parser.screen().size());
        (((y - oy) / self.cell.1).clamp(0, i32::from(rows) - 1) as u16, ((x - ox) / self.cell.0).clamp(0, i32::from(cols) - 1) as u16)
    }

    fn selected(&self, row: u16, col: u16) -> bool {
        self.selection.is_some_and(|(a, b)| {
            let (a, b) = (a.min(b), a.max(b));
            a != b && (row, col) >= a && (row, col) <= b
        })
    }

    fn marked_text(&self) -> Option<String> {
        let (a, b) = self.selection?;
        let (a, b) = (a.min(b), a.max(b));
        if a == b {
            return None;
        }
        let screen = self.tabs.get(self.active)?.parser.screen();
        let (_, cols) = screen.size();
        let mut out = String::new();
        for row in a.0..=b.0 {
            let from = if row == a.0 { a.1 } else { 0 };
            let to = if row == b.0 { b.1 } else { cols - 1 };
            let mut line = String::new();
            for col in from..=to {
                match screen.cell(row, col) {
                    Some(c) if c.is_wide_continuation() => {}
                    Some(c) if c.has_contents() => line.push_str(c.contents()),
                    _ => line.push(' '),
                }
            }
            // a line that was only too long for the window goes on
            if row != b.0 && !screen.row_wrapped(row) {
                out.push_str(line.trim_end());
                out.push_str("\r\n");
            } else {
                out.push_str(&line);
            }
        }
        Some(out.trim_end().to_string())
    }

    /// What is typed goes to the shell, and brings its newest lines into sight.
    fn send(&mut self, bytes: &[u8]) {
        self.selection = None;
        if let Some(t) = self.tabs.get_mut(self.active) {
            t.parser.screen_mut().set_scrollback(0);
            t.pty.send(bytes);
            self.back = 0;
        }
    }

    /// The lines of another tab: at once, from the end.
    fn newest(&mut self) {
        self.back = 0;
        self.caret = None;
        self.moves.set(moves::What::Lines, 0.0);
    }

    fn scroll(&mut self, lines: i32) {
        self.selection = None;
        if let Some(t) = self.tabs.get_mut(self.active) {
            let s = t.parser.screen_mut();
            s.set_scrollback((self.back as i32 + lines).max(0) as usize);
            // As far as there are any.
            self.back = s.scrollback();
        }
    }

    unsafe fn open(&mut self, h: HWND, shell: usize, dir: Option<&str>) {
        let Some(shell) = self.shells.get(shell).cloned() else { return };
        let (w, ht) = below_title(h);
        let (cols, rows) = self.grid(w, ht);
        self.next += 1;
        match Pty::spawn(&shell.command, dir, cols, rows, h, self.next) {
            Ok(pty) => {
                self.tabs.push(Tab { id: self.next, name: shell.name, parser: vt100::Parser::new(rows, cols, 5000), pty });
                self.active = self.tabs.len() - 1;
                self.newest();
                self.selection = None;
            }
            Err(e) => {
                let text = wide(&format!("{} could not be started.\n\n{e}", shell.name));
                // shown later: a message box would call back into the window now
                PostMessageW(h, WM_APP + 3, Box::into_raw(Box::new(text)) as usize, 0);
            }
        }
    }

    /// The last tab takes the window with it.
    unsafe fn close(&mut self, h: HWND, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let gone = self.tabs.remove(i);
        self.moves.forget(gone.id);
        if self.active > i || self.active >= self.tabs.len() {
            self.active = self.active.saturating_sub(1);
        }
        self.newest();
        self.selection = None;
        if self.tabs.is_empty() {
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
    }

    unsafe fn resize(&mut self, h: HWND) {
        if IsIconic(h) != 0 {
            return;
        }
        let (w, ht) = below_title(h);
        let (cols, rows) = self.grid(w, ht);
        for t in &mut self.tabs {
            if t.parser.screen().size() != (rows, cols) {
                t.parser.screen_mut().set_size(rows, cols);
                t.pty.resize(cols, rows);
                self.selection = None;
            }
        }
    }
}

/// Width and height of the client area below the title bar.
unsafe fn below_title(h: HWND) -> (i32, i32) {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    (r.right, (r.bottom - caption::height(h)).max(0))
}

/// How much of the ground stays over the blur, of 255: more than of a title bar, as text is read on it for long.
const KEPT: u8 = 164;

/// Colours and glass, as the bar has them now.
unsafe fn dress(h: HWND) {
    style::reload();
    frost::frame(h);
    frost::set_kept(h, KEPT);
    let dark = i32::from(!style::style().light());
    DwmSetWindowAttribute(h, 20, &dark as *const _ as _, 4);
    // Without a border Windows would leave the corners as they are.
    let corners = if style::style().square() { 1i32 } else { 2 };
    DwmSetWindowAttribute(h, 33, &corners as *const _ as _, 4);
    caption::dress(h, paint::ground(), style::pal().text);
    RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_FRAME);
}

unsafe fn copy(h: HWND, text: &str) {
    let units = wide(text);
    if OpenClipboard(h) == 0 {
        return;
    }
    EmptyClipboard();
    let mem = GlobalAlloc(GMEM_MOVEABLE, units.len() * 2);
    let to = GlobalLock(mem) as *mut u16;
    if !to.is_null() {
        std::ptr::copy_nonoverlapping(units.as_ptr(), to, units.len());
        GlobalUnlock(mem);
        if SetClipboardData(CF_TEXT_WIDE, mem as HANDLE).is_null() {
            GlobalFree(mem);
        }
    }
    CloseClipboard();
}

unsafe fn clipboard(h: HWND) -> Option<String> {
    if OpenClipboard(h) == 0 {
        return None;
    }
    let mem = GetClipboardData(CF_TEXT_WIDE);
    let from = if mem.is_null() { null() } else { GlobalLock(mem as _) as *const u16 };
    let text = (!from.is_null()).then(|| {
        let most = GlobalSize(mem as _) / 2;
        let n = (0..most).take_while(|&i| *from.add(i) != 0).count();
        String::from_utf16_lossy(std::slice::from_raw_parts(from, n))
    });
    if !from.is_null() {
        GlobalUnlock(mem as _);
    }
    CloseClipboard();
    text
}

unsafe fn paste(h: HWND) {
    let Some(text) = clipboard(h) else { return };
    with(|a| {
        // nothing in it may pose as a key or end the bracket
        let text: String = text.replace("\r\n", "\r").replace('\n', "\r").chars().filter(|&c| c != '\x1b').collect();
        let bracketed = a.tabs.get(a.active).is_some_and(|t| t.parser.screen().bracketed_paste());
        let all = if bracketed { format!("\x1b[200~{text}\x1b[201~") } else { text };
        a.send(all.as_bytes());
    });
    InvalidateRect(h, null(), 0);
}

unsafe fn copy_marked(h: HWND) -> bool {
    let Some(Some(text)) = with(|a| a.marked_text()) else { return false };
    copy(h, &text);
    with(|a| a.selection = None);
    InvalidateRect(h, null(), 0);
    true
}

unsafe fn down(vk: u16) -> bool {
    GetKeyState(i32::from(vk)) < 0
}

/// A key before it becomes a character. True when nothing more is to happen with it.
unsafe fn key(h: HWND, vk: u16) -> bool {
    if with(|a| a.menu.is_some()) == Some(true) {
        menu_key(h, vk);
        return true;
    }
    let (ctrl, shift, alt) = (down(VK_CONTROL), down(VK_SHIFT), down(VK_MENU));
    if ctrl && !alt {
        match vk {
            0x54 if shift => {
                with(|a| {
                    a.open(h, 0, None);
                });
                InvalidateRect(h, null(), 0);
                return true;
            }
            0x57 if shift => {
                with(|a| a.close(h, a.active));
                InvalidateRect(h, null(), 0);
                return true;
            }
            0x09 => {
                with(|a| {
                    let n = a.tabs.len().max(1);
                    a.active = (a.active + if shift { n - 1 } else { 1 }) % n;
                    a.newest();
                    a.selection = None;
                });
                InvalidateRect(h, null(), 0);
                return true;
            }
            // without a marking, Ctrl+C stays what stops a program
            0x43 => return copy_marked(h) || shift,
            0x56 => {
                paste(h);
                return true;
            }
            0xBB | 0x6B | 0xBD | 0x6D | 0x30 => {
                with(|a| {
                    a.zoom = match vk {
                        0x30 => 0,
                        0xBB | 0x6B => (a.zoom + 1).min(24),
                        _ => (a.zoom - 1).max(-7),
                    };
                    a.fonts();
                    a.resize(h);
                });
                InvalidateRect(h, null(), 0);
                return true;
            }
            _ => {}
        }
    }
    if shift && !ctrl && !alt && matches!(vk, VK_PRIOR | VK_NEXT) {
        with(|a| {
            let page = a.tabs.get(a.active).map_or(1, |t| i32::from(t.parser.screen().size().0) - 1);
            a.scroll(if vk == VK_PRIOR { page } else { -page });
        });
        InvalidateRect(h, null(), 0);
        return true;
    }
    if alt && vk == VK_F4 {
        return false;
    }
    let mods = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let sent = with(|a| {
        let app = a.tabs.get(a.active).is_some_and(|t| t.parser.screen().application_cursor());
        keys::special(vk, mods, app).map(|s| a.send(s.as_bytes())).is_some()
    });
    if sent == Some(true) {
        InvalidateRect(h, null(), 0);
        return true;
    }
    false
}

/// Keys while the list of shells is open: none of them reaches the shell.
unsafe fn menu_key(h: HWND, vk: u16) {
    with(|a| {
        let (Some(at), n) = (a.menu, a.shells.len().max(1)) else { return };
        match vk {
            VK_UP => a.menu = Some((at + n - 1) % n),
            VK_DOWN => a.menu = Some((at + 1) % n),
            VK_RETURN => {
                a.menu = None;
                a.open(h, at, None);
            }
            VK_ESCAPE => a.menu = None,
            _ => {}
        }
    });
    InvalidateRect(h, null(), 0);
}

unsafe fn paint_window(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let window = BeginPaint(h, &mut ps);
    let (w, ht) = below_title(h);
    if w > 0 && ht > 0 {
        // Kept from one frame to the next: to get so much memory from Windows each time takes longer than much of what is drawn.
        thread_local!(static SHEET: std::cell::RefCell<Option<Sheet>> = const { std::cell::RefCell::new(None) });
        let made = SHEET.with_borrow_mut(|s| {
            if s.as_ref().is_none_or(|s| s.size != (w, ht)) {
                *s = None;
                *s = Sheet::new(window, w, ht);
            }
            s.as_ref().map(|s| (s.dc, s.bits))
        });
        if let Some((dc, bits)) = made {
            let old_font = SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * ht) as usize);
            with(|a| {
                let moves = paint::draw(a, h, dc, w, ht);
                let list = paint::menu(a, dc, pixels, w, ht, frost::on(h));
                GdiFlush();
                if frost::on(h) {
                    frost::alpha(pixels, &[paint::ground()], frost::kept(h));
                }
                if let Some(list) = list {
                    list.lay(pixels, w, ht);
                }
                if moves || a.moves.busy {
                    winrust_common::frames::next(h, NEXT);
                }
            });
            BitBlt(window, 0, caption::height(h), w, ht, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old_font);
        }
    }
    EndPaint(h, &ps);
}
/// What a frame is drawn on.
struct Sheet {
    dc: HDC,
    bmp: HGDIOBJ,
    bits: *mut std::ffi::c_void,
    size: (i32, i32),
}
impl Sheet {
    unsafe fn new(like: HDC, w: i32, h: i32) -> Option<Sheet> {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(like, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) as HGDIOBJ;
        if bmp.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(like);
        SelectObject(dc, bmp);
        Some(Sheet { dc, bmp, bits, size: (w, h) })
    }
}
impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc); // first: a bitmap still selected is not deleted
            DeleteObject(self.bmp);
        }
    }
}

/// The point of a mouse message, from the top of what lies below the title bar.
unsafe fn point(h: HWND, lp: LPARAM) -> (i32, i32) {
    (i32::from(lp as i16), i32::from((lp >> 16) as i16) - caption::height(h))
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == style::msg() && m != 0 {
        dress(h);
        return 0;
    }
    match m {
        WM_PAINT => {
            paint_window(h);
            0
        }
        WM_ERASEBKGND => 1,
        WM_TIMER if wp == NEXT => {
            InvalidateRect(h, null(), 0);
            0
        }
        WM_SIZE => {
            with(|a| a.resize(h));
            InvalidateRect(h, null(), 0);
            0
        }
        WM_DPICHANGED => {
            with(|a| {
                a.dpi = i32::from(wp as u16);
                a.fonts();
            });
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            0
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            if m == WM_KILLFOCUS {
                with(|a| a.menu = None);
            }
            InvalidateRect(h, null(), 0);
            0
        }
        WM_OUTPUT => {
            let shown = with(|a| {
                let active = a.active;
                let (i, t) = a.tabs.iter_mut().enumerate().find(|(_, t)| t.id == wp)?;
                let bytes = std::mem::take(&mut *t.pty.output.lock().unwrap());
                t.parser.process(&bytes);
                if i == active {
                    // Scrolled back, one goes on seeing the same lines.
                    let back = t.parser.screen().scrollback();
                    if back != a.back {
                        a.back = back;
                        a.moves.set(moves::What::Lines, back as f32);
                    }
                }
                Some(i == active)
            });
            if shown == Some(Some(true)) {
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_ENDED => {
            with(|a| {
                if let Some(i) = a.tabs.iter().position(|t| t.id == wp) {
                    a.close(h, i);
                }
            });
            InvalidateRect(h, null(), 0);
            0
        }
        _ if m == WM_APP + 3 => {
            let text = Box::from_raw(wp as *mut Vec<u16>);
            MessageBoxW(h, text.as_ptr(), wide("Terminal").as_ptr(), MB_ICONWARNING);
            if with(|a| a.tabs.is_empty()) == Some(true) {
                DestroyWindow(h);
            }
            0
        }
        WM_CHAR | WM_SYSCHAR => {
            let unit = wp as u16;
            // Alt+Space stays the window menu
            if m == WM_SYSCHAR && unit == u16::from(b' ') {
                return DefWindowProcW(h, m, wp, lp);
            }
            let (ctrl, alt) = (down(VK_CONTROL), down(VK_MENU));
            with(|a| {
                if (0xD800..0xDC00).contains(&unit) {
                    a.half = Some(unit);
                    return;
                }
                let units: Vec<u16> = a.half.take().into_iter().chain([unit]).collect();
                let Some(Ok(c)) = char::decode_utf16(units).next() else { return };
                let c = if c == ' ' && ctrl && !alt { '\0' } else { keys::typed(c) };
                let mut text = String::new();
                if m == WM_SYSCHAR {
                    text.push('\x1b');
                }
                text.push(c);
                a.send(text.as_bytes());
            });
            InvalidateRect(h, null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = point(h, lp);
            let width = below_title(h).0;
            let changed = with(|a| {
                if a.selecting {
                    let at = a.cell_at(x, y);
                    let Some(s) = a.selection.as_mut() else { return false };
                    return std::mem::replace(&mut s.1, at) != at;
                }
                let hot = a.hit(width, x, y);
                if let (Some(_), Hot::Row(i)) = (a.menu, hot) {
                    a.menu = Some(i);
                }
                std::mem::replace(&mut a.hot, hot) != hot
            });
            if changed == Some(true) {
                InvalidateRect(h, null(), 0);
            }
            let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut leave);
            0
        }
        WM_MOUSE_LEFT => {
            with(|a| a.hot = Hot::None);
            InvalidateRect(h, null(), 0);
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = point(h, lp);
            let width = below_title(h).0;
            with(|a| {
                // an open list takes the click: on a row it opens that shell, anywhere else it only closes
                if a.menu.take().is_some() {
                    if let Hot::Row(i) = a.hit_open(width, x, y) {
                        a.open(h, i, None);
                    }
                    return;
                }
                match a.hit(width, x, y) {
                Hot::Tab(i) => {
                    if i != a.active {
                        a.active = i;
                        a.newest();
                    }
                    a.selection = None;
                }
                Hot::Close(i) => a.close(h, i),
                Hot::Add => a.open(h, 0, None),
                Hot::Choose => a.menu = Some(0),
                Hot::None if y >= a.origin().1 => {
                    let at = a.cell_at(x, y);
                    a.selection = Some((at, at));
                    a.selecting = true;
                    SetCapture(h);
                }
                Hot::None | Hot::Row(_) => {}
                }
            });
            InvalidateRect(h, null(), 0);
            0
        }
        WM_LBUTTONUP => {
            if with(|a| std::mem::take(&mut a.selecting)) == Some(true) {
                ReleaseCapture();
            }
            0
        }
        WM_MBUTTONUP => {
            let (x, y) = point(h, lp);
            let width = below_title(h).0;
            with(|a| {
                if let Hot::Tab(i) | Hot::Close(i) = a.hit(width, x, y) {
                    a.close(h, i);
                }
            });
            InvalidateRect(h, null(), 0);
            0
        }
        // as in other terminals: copies what is marked, else pastes
        WM_RBUTTONUP => {
            if with(|a| a.menu.take().is_some()) == Some(true) {
                InvalidateRect(h, null(), 0);
            } else if !copy_marked(h) {
                paste(h);
            }
            0
        }
        WM_MOUSEWHEEL => {
            with(|a| {
                a.wheel += i32::from((wp >> 16) as i16);
                let notches = a.wheel / 120;
                a.wheel %= 120;
                a.scroll(notches * 3);
            });
            InvalidateRect(h, null(), 0);
            0
        }
        WM_EXITSIZEMOVE => {
            winrust_common::sizes::keep(h, "terminal");
            0
        }
        WM_DESTROY => {
            winrust_common::sizes::keep(h, "terminal");
            APP.with(|a| a.borrow_mut().take());
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());
        let instance = GetModuleHandleW(null());
        let class = wide(CLASS);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..std::mem::zeroed() });
        let dpi = GetDpiForSystem() as i32;
        let others = !FindWindowW(class.as_ptr(), null()).is_null();
        let h = CreateWindowExW(0, class.as_ptr(), wide("Smooth Terminal").as_ptr(), WS_OVERLAPPEDWINDOW, CW_USEDEFAULT, CW_USEDEFAULT, 980 * dpi / 96, 620 * dpi / 96, null_mut(), null_mut(), instance, null());
        if h.is_null() {
            return;
        }
        // The Command Prompt puts what is typed right behind its `>`. Whoever has a prompt of their own keeps that.
        if std::env::var_os("PROMPT").is_none() {
            std::env::set_var("PROMPT", "$P$G$S");
        }
        let mut app = App {
            shells: shells(), tabs: vec![], active: 0, next: 0, dpi: GetDpiForWindow(h).max(96) as i32, zoom: 0,
            font: null_mut(), bold_font: null_mut(), ui_font: null_mut(),
            cell: (8, 16), hot: Hot::None, menu: None, selection: None, selecting: false, half: None, wheel: 0,
            moves: Default::default(), back: 0, marked: 0, caret: None,
        };
        app.fonts();
        APP.with(|a| *a.borrow_mut() = Some(app));
        dress(h);
        // as large as the last time, and beside another one
        let (shell, dir) = asked(std::env::args().skip(1));
        // With its first tab and its glass from the first image on: it may be a picture that flies out of the bar.
        winrust_common::painted::show(h, || {
            winrust_common::sizes::show(h, winrust_common::sizes::load("terminal"), if others { 28 * dpi / 96 } else { 0 });
            with(|a| {
                let first = a.shells.iter().position(|s| Some(s.short) == shell.as_deref()).unwrap_or(0);
                a.open(h, first, dir.as_deref());
            });
        }, || {});
        SetFocus(h);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            // keys with a meaning of their own must not also arrive as characters
            if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && msg.hwnd == h && key(h, msg.wParam as u16) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
