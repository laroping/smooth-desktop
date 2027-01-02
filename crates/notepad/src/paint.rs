//! Where everything is around the text, and how it is drawn: the tabs, the strip for finding, the scrollbars and the line below.
use crate::moves::What;
use crate::{App, Strip};
use smooth_core::i18n::{percent, plural, tr};
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use winrust_common::scrollbar::Bar;
use winrust_common::ice::{self, FAINT};
use winrust_common::signs::{fill, ice, label, round, strokes, CROSS, PLUS};
use winrust_common::style::{icon_face, mix, pal, style};
use winrust_common::{caption, frost, glyph};

/// What the pointer can be over.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hot {
    None,
    Tab(usize),
    Close(usize),
    Add,
    /// The row of menus, and what puts signs into the text.
    File,
    Edit,
    View,
    Heading,
    List,
    Bold,
    Italic,
    Struck,
    Link,
    Table,
    Plain,
    Gear,
    /// The strip for finding.
    Case,
    Before,
    Next,
    Replace,
    All,
    Shut,
    /// What another program did to the file: read it again, or leave it.
    Again,
    Leave,
    /// The line below.
    Line,
    Zoom,
    Ends,
    Encoding,
    /// The thumb of a scrollbar, and the strip it runs in.
    Down,
    Across,
}
/// From the left. Where there is no room for all of them, the last ones go.
const SIGNS: [Hot; 8] = [Hot::Heading, Hot::List, Hot::Bold, Hot::Italic, Hot::Struck, Hot::Link, Hot::Table, Hot::Plain];
pub const MENUS: [(Hot, &str); 3] = [(Hot::File, "File"), (Hot::Edit, "Edit"), (Hot::View, "View")];

/// The ground of the bars, as in the file manager.
pub fn ground() -> u32 {
    pal().bg
}
/// The ground of the text, as of its lists.
pub fn sheet() -> u32 {
    rust_explorer::lend::list_ground()
}
/// A field to write in.
pub fn field() -> u32 {
    mix(ground(), pal().text, 0.07)
}

/// Where things are in the client area.
#[derive(Default)]
pub struct Places {
    pub tabs: Vec<RECT>,
    pub closes: Vec<RECT>,
    /// As far as the tabs may go.
    pub end: i32,
    pub add: RECT,
    pub icon: RECT,
    /// Everything with a ground of its own under the pointer, below the title bar.
    pub buttons: Vec<(Hot, RECT)>,
    pub news: RECT,
    /// The fields of the strip, with their grounds.
    pub fields: Vec<RECT>,
    /// From here to the line below is the ground of the text.
    pub sheet: RECT,
    pub text: RECT,
    pub down: RECT,
    pub across: RECT,
    pub line: RECT,
}

/// The title bar with the tabs.
pub const TITLE: i32 = 40;
const MENU: i32 = 34;
const BELOW: i32 = 32;
const ROW: i32 = 36;
/// What the thin bars run in.
const BAR: i32 = 12;
/// Room for the number of places that were found, at the end of the field.
pub const FOUND: i32 = 76;
/// The three buttons of every window.
const WINDOW: i32 = 3 * 46;

pub fn inside(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
pub fn client(h: HWND) -> RECT {
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(h, &mut r);
        r
    }
}

impl App {
    pub fn places(&self) -> Places {
        let px = |v| self.px(v);
        let (c, title) = (client(self.window), caption::height(self.window));
        let (w, h) = (c.right, c.bottom);
        // Heights and buttons have an odd number of pixels: the lines of a sign have a middle one.
        let (gap, side, close, edge) = (px(4), px(30) | 1, px(20) | 1, px(12));
        let high = winrust_common::signs::tab_height(self.dpi as f32 / 96.0);
        let top = (title - high) / 2;
        let (bottom, inset) = (top + high, (high - close) / 2);
        let (size, first) = (px(18), px(42));
        let icon = RECT { left: edge, top: (title - size) / 2, right: edge + size, bottom: (title - size) / 2 + size };
        // behind the tabs there is always something to hold the window by
        let end = (w - px(WINDOW) - px(40) - side - gap).max(first + px(44));
        let n = self.pages.len().max(1) as i32;
        let room = end - first;
        let wide = ((room + gap) / n - gap).min(px(220)).max(px(76));
        // More of them than there is room for: the one that is shown is in sight.
        let over = ((self.pages.at() as i32 + 1) * (wide + gap) - gap - room).max(0);
        let mut p = Places { icon, end, ..Default::default() };
        for i in 0..self.pages.len() as i32 {
            let left = first + i * (wide + gap) - over;
            p.tabs.push(RECT { left, top, right: left + wide, bottom });
            p.closes.push(RECT { left: left + wide - inset - close, top: top + inset, right: left + wide - inset, bottom: top + inset + close });
        }
        let after = p.tabs.last().map_or(first, |t| t.right + gap).min(end + gap);
        p.add = RECT { left: after, top, right: after + winrust_common::signs::plus_width(self.dpi as f32 / 96.0), bottom };
        self.menu_row(&mut p, title, w);
        let mut y = title + px(MENU);
        if self.pages.now().is_some_and(|p| p.news) {
            y += px(3);
            p.news = RECT { left: edge, top: y, right: w - edge, bottom: y + side };
            let shut = RECT { left: w - edge - side, ..p.news };
            p.buttons.extend([(Hot::Leave, shut), (Hot::Again, RECT { left: shut.left - gap - self.words[2], right: shut.left - gap, ..shut })]);
            y += px(ROW);
        }
        if self.strip != Strip::None {
            y += px(3);
            let replaces = self.strip == Strip::Replace;
            let signs = if self.strip == Strip::Line { 1 } else { 4 };
            let free = w - 2 * edge - signs * (side + gap);
            let free = if replaces { free.min(w - 2 * edge - 2 * gap - self.words[0] - self.words[1]) } else { free };
            let wide = free.min(px(if self.strip == Strip::Line { 200 } else { 420 })).max(px(60));
            let first = RECT { left: edge, top: y, right: edge + wide, bottom: y + side };
            p.fields.push(first);
            let mut x = first.right + gap;
            let signs: &[Hot] = if signs == 1 { &[] } else { &[Hot::Case, Hot::Before, Hot::Next] };
            for what in signs {
                p.buttons.push((*what, RECT { left: x, right: x + side, ..first }));
                x += side + gap;
            }
            p.buttons.push((Hot::Shut, RECT { left: w - edge - side, right: w - edge, ..first }));
            y += px(ROW);
            if replaces {
                let second = RECT { top: y, bottom: y + side, ..first };
                p.fields.push(second);
                let mut x = second.right + gap;
                for (what, wide) in [(Hot::Replace, self.words[0]), (Hot::All, self.words[1])] {
                    p.buttons.push((what, RECT { left: x, right: x + wide, ..second }));
                    x += wide + gap;
                }
                y += px(ROW);
            }
            y += px(1);
        }
        p.line = RECT { left: 0, top: (h - px(BELOW)).max(y), right: w, bottom: h.max(y) };
        p.sheet = RECT { left: 0, top: y, right: w, bottom: p.line.top };
        // with what a line has above its letters, as far from the top as they are from the side
        let y = (y + px(12)).min(p.line.top);
        let (right, end) = ((w - px(BAR)).max(1), (p.line.top - px(BAR)).max(y + 1));
        p.text = RECT { left: 0, top: y, right, bottom: end };
        p.down = RECT { left: right, top: p.sheet.top, right: w, bottom: end };
        p.across = RECT { left: 0, top: end, right, bottom: p.line.top };
        p
    }
    fn menu_row(&self, p: &mut Places, title: i32, w: i32) {
        let px = |v| self.px(v);
        let high = px(28) | 1;
        let top = title + (px(MENU) - high) / 2;
        let at = |left, wide| RECT { left, top, right: left + wide, bottom: top + high };
        let gear = at(w - px(8) - high, high);
        let mut x = px(8);
        for ((what, _), wide) in MENUS.into_iter().zip(self.menus) {
            p.buttons.push((what, at(x, wide)));
            x += wide + px(2);
        }
        x += px(14);
        for what in SIGNS {
            let wide = if has_arrow(what) { high + px(14) } else { high };
            if x + wide > gear.left - px(8) {
                break;
            }
            p.buttons.push((what, at(x, wide)));
            x += wide + px(4);
        }
        p.buttons.push((Hot::Gear, gear));
    }

    /// The two scrollbars, down and across, in the numbers of what the text field said last.
    pub fn bars(&self, p: &Places) -> [Bar; 2] {
        let end = self.px(4);
        let bar = |from: i32, to: i32, page, max| Bar { top: from + end, len: to - from - 2 * end, page, max, min_thumb: self.px(32) };
        let s = self.scroll;
        [bar(p.down.top, p.down.bottom, s.page.1, s.most.1), bar(p.across.left + self.px(10), p.across.right, s.page.0, s.most.0)]
    }

    pub fn hit(&self, x: i32, y: i32) -> Hot {
        let p = self.places();
        let on = |r: &RECT| inside(r, x, y);
        if let Some(b) = p.buttons.iter().chain(&self.items).find(|b| on(&b.1)) {
            return b.0;
        }
        if on(&p.add) {
            return Hot::Add;
        }
        for (what, r, bar) in [(Hot::Down, p.down, 0), (Hot::Across, p.across, 1)] {
            if on(&r) {
                return if self.bars(&p)[bar].thumb(0).is_some() { what } else { Hot::None };
            }
        }
        if x >= p.end || x < p.icon.right + self.px(8) {
            return Hot::None;
        }
        match (p.closes.iter().position(on), p.tabs.iter().position(on)) {
            (Some(i), _) => Hot::Close(i),
            (_, Some(i)) => Hot::Tab(i),
            _ => Hot::None,
        }
    }
    /// The box of something that can be pointed at.
    pub fn place_of(&self, what: Hot) -> Option<RECT> {
        let p = self.places();
        match what {
            Hot::Tab(i) => p.tabs.get(i).copied(),
            Hot::Close(i) => p.closes.get(i).copied(),
            Hot::Add => Some(p.add),
            _ => p.buttons.iter().chain(&self.items).find(|b| b.0 == what).map(|b| b.1),
        }
    }
}
/// It opens a list.
fn has_arrow(what: Hot) -> bool {
    matches!(what, Hot::Heading | Hot::List | Hot::Table)
}

pub unsafe fn wide(dc: HDC, font: HFONT, s: &str) -> i32 {
    let text: Vec<u16> = s.encode_utf16().collect();
    let mut size = SIZE { cx: 0, cy: 0 };
    unsafe {
        SelectObject(dc, font);
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
    }
    size.cx
}

/// The title bar: our sign and the tabs, into the picture that is made for it.
pub unsafe fn title(app: &mut App, dc: HDC) {
    unsafe {
        let font = SelectObject(dc, GetStockObject(DEFAULT_GUI_FONT));
        app.moves.busy = false;
        let p = app.places();
        icon(dc, p.icon);
        tabs(app, dc, &p);
        SelectObject(dc, font);
        if app.moves.busy {
            winrust_common::frames::next(app.window, crate::NEXT);
        }
    }
}
/// Round enough for a tab to be a pill, as long as the corners of the settings are.
const PILL: i32 = 20;
/// How much of the text and its ground stays over the glass, of 255. They are one layer, and letters have to be strong.
pub fn kept() -> u8 {
    even(frost::over(206), sheet())
}
/// As much as `kept`, or nearly so, but such that `ground` comes out in whole numbers. The text is a layer, which Windows works out more
/// finely than the pixels beside it can be painted: with half a number left they would be another shade than that, as a margin.
fn even(kept: u8, ground: u32) -> u8 {
    let off = |k: u8| [0, 8, 16].iter().map(|s| { let v = (ground >> s & 255) as f32 * f32::from(k) / 255.0; (v - v.round()).abs() }).fold(0.0, f32::max);
    let far = |k: u8| f32::from(k.abs_diff(kept)) * 0.004;
    (kept.saturating_sub(8)..=kept.saturating_add(8)).min_by(|a, b| (off(*a) + far(*a)).total_cmp(&(off(*b) + far(*b)))).unwrap_or(kept)
}
/// The colour of the text. As it lies on the glass it is a little weaker than elsewhere, and so it begins stronger.
pub fn ink() -> u32 {
    let p = pal();
    if winrust_common::ice::on() { mix(p.text, if style().light() { 0 } else { 0x00FF_FFFF }, 0.7) } else { p.text }
}
/// The picture that the bar shows for it, or a tile with lines if there is none.
unsafe fn icon(dc: HDC, r: RECT) {
    thread_local!(static KEPT: std::cell::RefCell<(i32, Option<(i32, i32, Vec<u8>)>)> = const { std::cell::RefCell::new((0, None)) });
    let side = r.right - r.left;
    let drawn = KEPT.with_borrow_mut(|k| {
        if k.0 != side {
            *k = (side, crate::ICON.get().and_then(|f| f(side)));
        }
        k.1.as_ref().is_some_and(|(w, h, bgra)| unsafe { picture(dc, r, *w, *h, bgra) })
    });
    if drawn {
        return;
    }
    let side = side as f32;
    unsafe {
        round(dc, r, if style().light() { 0x0048_3A3A } else { 0x0052_4444 }, (side * 0.26).round() as i32);
        let (x, y) = (side * 0.22, side * 0.17);
        strokes(dc, r, 1.0, &[[(-x, -y), (x, -y)], [(-x, 0.0), (x, 0.0)], [(-x, y), (side * 0.03, y)]], 0x00FF_F4F4);
    }
}

unsafe fn picture(dc: HDC, r: RECT, w: i32, h: i32, bgra: &[u8]) -> bool {
    if w <= 0 || h <= 0 || bgra.len() < (w * h * 4) as usize {
        return false;
    }
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = std::ptr::null_mut();
        let (mem, bmp) = (CreateCompatibleDC(dc), CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0));
        let ok = !bmp.is_null() && !bits.is_null();
        if ok {
            std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits as *mut u8, (w * h * 4) as usize);
            let old = SelectObject(mem, bmp as HGDIOBJ);
            SetStretchBltMode(dc, HALFTONE);
            GdiAlphaBlend(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, mem, 0, 0, w, h, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 });
            SelectObject(mem, old);
        }
        DeleteObject(bmp as HGDIOBJ);
        DeleteDC(mem);
        ok
    }
}

/// Paints what Windows asks for below the title bar. Everything is put together out of sight first.
pub unsafe fn window(app: &mut App, h: HWND, dc: HDC, part: RECT) {
    unsafe {
        let part = RECT { top: part.top.max(caption::height(h)), ..part };
        let (w, tall) = (part.right - part.left, part.bottom - part.top);
        if w <= 0 || tall <= 0 {
            return;
        }
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -tall, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let mem = CreateCompatibleDC(dc);
        let picture = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !picture.is_null() {
            let old = SelectObject(mem, picture as HGDIOBJ);
            let font = SelectObject(mem, GetStockObject(DEFAULT_GUI_FONT));
            SetViewportOrgEx(mem, -part.left, -part.top, null_mut());
            let p = app.places();
            fill(mem, part, ground());
            fill(mem, p.sheet, sheet());
            app.moves.busy = false;
            buttons(app, mem, &p);
            strip(app, mem, &p);
            bars(app, mem, &p);
            below(app, mem, &p);
            GdiFlush();
            if frost::on(h) {
                let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * tall) as usize);
                for (y, row) in (part.top..).zip(pixels.chunks_exact_mut(w as usize)) {
                    if y < p.sheet.top || y >= p.sheet.bottom {
                        frost::alpha(row, &[ground()], frost::bars());
                        continue;
                    }
                    // what is read for long is on a thicker glass
                    frost::alpha(row, &[sheet()], kept().into());
                    if y >= p.text.top && y < p.text.bottom {
                        // The text field is a layer with a ground of its own: nothing but the glass is under it.
                        let (from, to) = ((p.text.left - part.left).clamp(0, w), (p.text.right - part.left).clamp(0, w));
                        row[from as usize..to as usize].fill(0);
                    }
                }
            } else {
                for c in app.children(&p) {
                    ExcludeClipRect(dc, c.left, c.top, c.right, c.bottom);
                }
            }
            SetViewportOrgEx(mem, 0, 0, null_mut());
            BitBlt(dc, part.left, part.top, w, tall, mem, 0, 0, SRCCOPY);
            SelectObject(mem, font);
            SelectObject(mem, old);
            DeleteObject(picture as HGDIOBJ);
        }
        DeleteDC(mem);
        if app.moves.busy {
            winrust_common::frames::next(h, crate::NEXT);
        }
    }
}

/// A box in the middle of `r` that is as wide as it is high, so that a sign has as much room on every side.
fn square(r: RECT) -> RECT {
    let side = (r.right - r.left).min(r.bottom - r.top);
    let top = r.top + (r.bottom - r.top - side) / 2;
    RECT { top, bottom: top + side, ..r }
}

unsafe fn tabs(app: &mut App, dc: HDC, l: &Places) {
    unsafe {
        let (p, scale, ground) = (pal(), app.dpi as f32 / 96.0, ground());
        let saved = SaveDC(dc);
        IntersectClipRect(dc, l.icon.right + app.px(8), l.add.top, l.end, l.add.bottom);
        let (n, now) = (app.pages.len(), app.pages.at());
        for (i, r) in l.tabs.iter().enumerate() {
            let (id, name, dirty) = { let t = &app.pages.all()[i]; (t.id, t.name(), t.dirty) };
            let hot = app.hot == Hot::Tab(i) || app.hot == Hot::Close(i);
            // A new one grows out of the one before it.
            let whole = (r.right - r.left) as f32;
            let first = if n == 1 { whole } else { whole * 0.35 };
            let (x, w) = (app.moves.to(What::X(id), r.left as f32, r.left as f32), app.moves.to(What::W(id), first, whole));
            let on = app.moves.to(What::On(id), if n == 1 { 1.0 } else { 0.0 }, (i == now) as u8 as f32);
            let lit = app.moves.to(What::Hot(id), 0.0, hot as u8 as f32);
            let cross = app.moves.to(What::Cross(id), 0.0, (app.hot == Hot::Close(i)) as u8 as f32);
            let (at, room) = (l.closes[i], r.right - l.closes[i].right);
            let r = RECT { left: x.round() as i32, right: (x + w).round() as i32, ..*r };
            let back = mix(mix(ground, p.hover, lit), ice::open(ground), on);
            if on > 0.01 || lit > 0.01 {
                round(dc, r, back, app.px(PILL));
                ice(dc, r, app.px(PILL), on.max(FAINT * lit), scale);
            }
            let close = RECT { left: r.right - room - (at.right - at.left), right: r.right - room, ..at };
            let text = RECT { left: r.left + app.px(14), right: close.left - app.px(4), ..r };
            if text.right - text.left > app.px(8) {
                label(dc, &name, text, app.ui_font, mix(p.dim, p.text, on.max(lit)), DT_LEFT);
            }
            if cross > 0.01 {
                // on glass a small round one
                let (r, radius) = if winrust_common::ice::on() { (RECT { left: close.left + app.px(2), top: close.top + app.px(2), right: close.right - app.px(2), bottom: close.bottom - app.px(2) }, app.px(20)) } else { (close, app.px(8)) };
                round(dc, r, mix(back, p.text, 0.15 * cross), radius);
                ice(dc, r, radius, ice::CROSS * cross, scale);
            }
            let ink = mix(mix(ground, p.dim, 0.75), p.text, cross.max(0.6 * on));
            if dirty && !hot {
                // what is not saved yet has a dot where the cross is
                let d = app.px(8) | 1;
                let (x, y) = ((close.left + close.right - d) / 2, (close.top + close.bottom - d) / 2);
                round(dc, RECT { left: x, top: y, right: x + d, bottom: y + d }, ink, d);
            } else {
                strokes(dc, close, scale, &CROSS, ink);
            }
        }
        RestoreDC(dc, saved);
        let x = app.moves.to(What::Add, l.add.left as f32, l.add.left as f32).round() as i32;
        let add = RECT { left: x, right: x + l.add.right - l.add.left, ..l.add };
        let add = square(add);
        if ice::on() {
            let lit = app.moves.to(What::Lit(Hot::Add), 0.0, (app.hot == Hot::Add) as u8 as f32);
            winrust_common::signs::plus(dc, add, scale, ground, lit);
        } else {
            let lit = button(app, dc, Hot::Add, add, false);
            strokes(dc, add, scale, &PLUS, lit);
        }
    }
}

/// The row with the menus, and the buttons that put signs into the text.
unsafe fn buttons(app: &mut App, dc: HDC, l: &Places) {
    unsafe {
        let scale = app.dpi as f32 / 96.0;
        let free = app.pages.now().is_some_and(|p| !p.binary && p.rest.is_none());
        for (what, r) in l.buttons.clone() {
            if let Some((_, s)) = MENUS.iter().find(|m| m.0 == what) {
                let ink = button(app, dc, what, r, false);
                label(dc, tr(s), r, app.ui_font, ink, DT_CENTER);
                continue;
            }
            if !SIGNS.contains(&what) && what != Hot::Gear {
                continue;
            }
            let ink = button(app, dc, what, r, false);
            let ink = if free || what == Hot::Gear { ink } else { mix(ground(), pal().dim, 0.5) };
            let arrow = if has_arrow(what) { app.px(14) } else { 0 };
            let on = RECT { right: r.right - arrow, ..r };
            match what {
                Hot::Heading => label(dc, "H1", RECT { left: on.left + app.px(4), ..on }, app.ui_font, ink, DT_CENTER),
                Hot::Bold => label(dc, "B", on, app.sign_fonts[0], ink, DT_CENTER),
                Hot::Italic => label(dc, "I", on, app.sign_fonts[1], ink, DT_CENTER),
                Hot::Struck => label(dc, "S", on, app.sign_fonts[2], ink, DT_CENTER),
                Hot::List => {
                    let on = RECT { left: on.left + app.px(4), ..on };
                    strokes(dc, on, scale, &[-4.0, 0.0, 4.0].map(|y| [(-2.5, y), (6.0, y)]), ink);
                    strokes(dc, on, scale * 1.5, &[-4.0, 0.0, 4.0].map(|y| [(-4.0, y / 1.5), (-3.95, y / 1.5)]), ink);
                }
                Hot::Table => {
                    let on = RECT { left: on.left + app.px(4), ..on };
                    let (x, y) = (6.0, 5.0);
                    strokes(dc, on, scale, &[[(-x, -y), (x, -y)], [(x, -y), (x, y)], [(x, y), (-x, y)], [(-x, y), (-x, -y)], [(-x, -1.0), (x, -1.0)], [(0.0, -y), (0.0, y)]], ink);
                }
                Hot::Link => sign(app, dc, "\u{E71B}", on, ink),
                Hot::Plain => sign(app, dc, "\u{E75C}", on, ink),
                _ => sign(app, dc, "\u{E713}", on, ink),
            }
            if arrow > 0 {
                let on = RECT { left: r.right - arrow - app.px(4), right: r.right - app.px(2), ..r };
                strokes(dc, on, scale, &[[(-2.5, -1.25), (0.0, 1.25)], [(0.0, 1.25), (2.5, -1.25)]], mix(ground(), ink, 0.75));
            }
        }
    }
}

/// The ground of a button with a sign, and the colour of that.
unsafe fn button(app: &mut App, dc: HDC, what: Hot, r: RECT, held: bool) -> u32 {
    let (p, ground) = (pal(), ground());
    let lit = app.moves.to(What::Lit(what), 0.0, (app.hot == what || held || app.open == Some(what)) as u8 as f32);
    if lit > 0.01 {
        unsafe {
            round(dc, r, mix(ground, p.hover, lit), app.px(10));
            ice(dc, r, app.px(10), FAINT * lit, app.dpi as f32 / 96.0);
        }
    }
    mix(mix(ground, p.text, 0.75), p.text, lit)
}
unsafe fn sign(app: &App, dc: HDC, s: &str, r: RECT, ink: u32) {
    unsafe {
        SelectObject(dc, app.icon_font);
        if !glyph::centred(dc, s, r, ink) {
            label(dc, s, r, app.icon_font, ink, DT_CENTER);
        }
    }
}
/// A button with a word on it.
unsafe fn word(app: &mut App, dc: HDC, what: Hot, r: RECT, s: &str, font: HFONT, rest: f32, radius: i32) {
    let (p, ground) = (pal(), ground());
    let lit = app.moves.to(What::Lit(what), 0.0, (app.hot == what) as u8 as f32);
    let back = mix(mix(ground, p.text, rest), p.hover, lit);
    unsafe {
        if rest > 0.0 || lit > 0.01 {
            round(dc, r, back, app.px(radius));
        }
        if rest > 0.0 {
            ice(dc, r, app.px(radius), FAINT * lit, app.dpi as f32 / 96.0);
        }
        label(dc, s, r, font, if rest > 0.0 { p.text } else { mix(p.dim, p.text, lit) }, DT_CENTER);
    }
}

unsafe fn strip(app: &mut App, dc: HDC, l: &Places) {
    unsafe {
        let (p, scale) = (pal(), app.dpi as f32 / 96.0);
        if l.news.right > l.news.left {
            let end = l.buttons.iter().find(|b| b.0 == Hot::Again).map_or(l.news.right, |b| b.1.left);
            label(dc, tr("Another program changed this file"), RECT { left: l.news.left + app.px(2), right: end - app.px(8), ..l.news }, app.ui_font, p.text, DT_LEFT);
        }
        for (i, r) in l.fields.iter().enumerate() {
            round(dc, *r, field(), app.px(10));
            let hint = match (app.strip, i) {
                (Strip::Line, _) => tr("Line number"),
                (_, 0) => tr("Find"),
                _ => tr("Replace with"),
            };
            let on = RECT { left: r.left + app.px(11), right: r.right - app.px(8), ..*r };
            if app.empty[i] {
                label(dc, hint, on, app.ui_font, mix(field(), p.dim, 0.8), DT_LEFT);
            }
            if i == 0 {
                let (ink, s) = match app.found {
                    Some((_, 0)) => (mix(crate::RED, p.text, 0.25), "0/0".to_string()),
                    Some((crate::acts::DONE, n)) => (p.dim, format!("✓ {n}")),
                    Some((at, n)) => (p.dim, format!("{at}/{n}")),
                    None => continue,
                };
                label(dc, &s, on, app.small_font, ink, DT_RIGHT);
            }
        }
        for (what, r) in l.buttons.clone() {
            match what {
                Hot::Replace => word(app, dc, what, r, tr("Replace"), app.ui_font, 0.07, 10),
                Hot::All => word(app, dc, what, r, tr("Replace all"), app.ui_font, 0.07, 10),
                Hot::Again => word(app, dc, what, r, tr("Read again"), app.ui_font, 0.07, 10),
                Hot::Case => {
                    if app.case {
                        round(dc, square(r), ice::open(ground()), app.px(10));
                        ice(dc, square(r), app.px(10), 1.0, scale);
                        label(dc, "Aa", r, app.ui_font, p.text, DT_CENTER);
                    } else {
                        let ink = button(app, dc, what, square(r), false);
                        label(dc, "Aa", r, app.ui_font, ink, DT_CENTER);
                    }
                }
                Hot::Before | Hot::Next | Hot::Shut | Hot::Leave => {
                    let r = square(r);
                    let ink = button(app, dc, what, r, false);
                    let up = [[(-4.0, 2.0), (0.0, -2.0)], [(0.0, -2.0), (4.0, 2.0)]];
                    let down = [[(-4.0, -2.0), (0.0, 2.0)], [(0.0, 2.0), (4.0, -2.0)]];
                    strokes(dc, r, scale, match what { Hot::Before => &up, Hot::Next => &down, _ => &CROSS }, ink);
                }
                _ => {}
            }
        }
    }
}

unsafe fn bars(app: &mut App, dc: HDC, l: &Places) {
    let (ground, p) = (sheet(), pal());
    let [down, across] = app.bars(l);
    for (what, bar, at) in [(Hot::Down, down, app.scroll.at.1), (Hot::Across, across, app.scroll.at.0)] {
        let held = app.held.is_some_and(|g| g.0 == what);
        let lit = app.moves.to(What::Lit(what), 0.0, (held || app.hot == what) as u8 as f32);
        let Some((from, to)) = bar.thumb(at) else { continue };
        // as beside the places in the file manager: thin, and wider under the pointer
        let w = app.px(4) + (app.px(4) as f32 * lit).round() as i32;
        let r = if what == Hot::Down {
            let right = l.down.right - app.px(2);
            RECT { left: right - w, top: from, right, bottom: to }
        } else {
            let bottom = l.across.bottom - app.px(2);
            RECT { left: from, top: bottom - w, right: to, bottom }
        };
        unsafe { round(dc, r, mix(ground, p.text, if held { 0.55 } else { 0.28 + 0.14 * lit }), (w + 1) / 2) };
    }
}

unsafe fn below(app: &mut App, dc: HDC, l: &Places) {
    unsafe {
        let (p, font) = (pal(), app.small_font);
        fill(dc, RECT { bottom: l.line.top + 1, ..l.line }, p.line);
        app.items.clear();
        let Some(page) = app.pages.now() else { return };
        let (at, pad, inset) = (app.at, app.px(10), app.px(4));
        let on = |left: i32, right: i32| RECT { left, top: l.line.top + 1 + inset, right, bottom: l.line.bottom - inset };
        let between = |x: i32| RECT { left: x, top: l.line.top + app.px(9), right: x + 1, bottom: l.line.bottom - app.px(8) };
        let ends = match page.ends {
            _ if page.mixed.is_some() => format!("{} +", page.ends.name()),
            e => e.long().into(),
        };
        let (mut items, mut lines) = (vec![], vec![]);
        let mut right = l.line.right - app.px(4);
        for (what, s) in [(Hot::Encoding, page.encoding.name().to_string()), (Hot::Ends, ends), (Hot::Zoom, percent(app.kept.zoom))] {
            let w = wide(dc, font, &s) + 2 * pad;
            items.push((what, on(right - w, right), s));
            right -= w + app.px(3);
            lines.push(right);
            right -= app.px(2);
        }
        let place = match page.coming() {
            Some(done) => tr("Opening… {}").replace("{}", &percent(done)),
            None => tr("Ln {}, Col {}").replacen("{}", &at.line.to_string(), 1).replacen("{}", &at.column.to_string(), 1),
        };
        let n = if at.marked > 0 { at.marked } else { at.all };
        let count = plural(n as u64, "character", "characters");
        let count = if at.marked > 0 { format!("{count} / {}", at.all) } else { count };
        let kind = if page.binary { tr("Not a text, read only") } else if page.markdown() { "Markdown" } else { tr("Plain text") };
        let mut x = l.line.left + app.px(4);
        for (i, s) in [place, count, kind.into()].into_iter().enumerate() {
            let w = wide(dc, font, &s) + 2 * pad;
            // what does not fit is left out, and nothing is cut in the middle
            if x + w + app.px(5) > right {
                break;
            }
            if i > 0 {
                lines.push(x);
                x += app.px(3);
            }
            if i == 0 {
                items.push((Hot::Line, on(x, x + w), s));
            } else {
                label(dc, &s, RECT { left: x + pad, right: x + w, ..on(0, 0) }, font, p.dim, DT_LEFT);
            }
            x += w + app.px(2);
        }
        for x in lines {
            fill(dc, between(x), p.line);
        }
        for (what, r, s) in items {
            word(app, dc, what, r, &s, font, 0.0, 8);
            app.items.push((what, r));
        }
    }
}

/// The fonts of everything around the text, for a scale.
pub unsafe fn fonts(app: &mut App) {
    unsafe {
        for f in [app.ui_font, app.small_font, app.icon_font].into_iter().chain(app.sign_fonts) {
            if !f.is_null() {
                DeleteObject(f);
            }
        }
        let made = |face: &str, px: i32, (weight, italic, struck): (i32, u32, u32)| {
            let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
            // the letters of the file manager
            CreateFontW(-app.px(px), 0, 0, 0, weight, italic, 0, struck, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, name.as_ptr())
        };
        let font = |face: &str, px: i32| made(face, px, (400, 0, 0));
        let face = winrust_common::style::ui_face();
        let signs = [(700, 0, 0), (400, 1, 0), (400, 0, 1)].map(|how| made(face, 14, how));
        let [ui, small, icons] = [font(face, 13), font(face, 12), font(icon_face(), 16)];
        (app.ui_font, app.small_font, app.icon_font, app.sign_fonts) = (ui, small, icons, signs);
        let dc = GetDC(null_mut());
        let old = SelectObject(dc, app.ui_font);
        app.words = ["Replace", "Replace all", "Read again"].map(|s| wide(dc, app.ui_font, tr(s)) + 2 * app.px(12));
        app.menus = MENUS.map(|m| wide(dc, app.ui_font, tr(m.1)) + 2 * app.px(10));
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
    }
}

#[cfg(test)]
mod shades {
    #[test]
    fn the_margins_have_the_shade_of_the_text_field() {
        for c in [0x0014_1414u32, 0x0016_1616, 0x0018_1616, 0x0020_2020, 0x0025_2525] {
            for k in [150u8, 206, 230] {
                let e = super::even(k, c);
                let v = (c & 255) as f32 * f32::from(e) / 255.0;
                // one with a colour cannot be met in all of its parts
                let near = if [8, 16].iter().all(|s| c >> s & 255 == c & 255) { 0.12 } else { 0.25 };
                assert!(e.abs_diff(k) <= 8 && (v - v.round()).abs() < near, "{c:x} {k}: {e} {v}");
            }
        }
    }
}
