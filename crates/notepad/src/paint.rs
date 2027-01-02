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
    More,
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

/// The ground of the terminal: the one of the dark theme, taken further towards black.
pub fn ground() -> u32 {
    let p = pal();
    if style().light() { p.bg } else { mix(p.bg, 0, 0.45) }
}
/// A field to write in.
pub fn field() -> u32 {
    mix(ground(), pal().text, 0.07)
}

/// Where things are, from below the title bar.
#[derive(Default)]
pub struct Places {
    pub tabs: Vec<RECT>,
    pub closes: Vec<RECT>,
    pub add: RECT,
    pub more: RECT,
    pub news: RECT,
    /// The fields of the strip with their grounds, and its buttons.
    pub fields: Vec<RECT>,
    pub buttons: Vec<(Hot, RECT)>,
    pub text: RECT,
    pub down: RECT,
    pub across: RECT,
    pub line: RECT,
}

pub const TOP: i32 = 48;
pub const BELOW: i32 = 26; // as in the file manager
const ROW: i32 = 36;
/// What the thin bars run in.
const BAR: i32 = 12;
/// Room for the number of places that were found, at the end of the field.
pub const FOUND: i32 = 76;

pub fn inside(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

impl App {
    /// `w` by `h` is the client area below the title bar.
    pub fn places(&self, w: i32, h: i32) -> Places {
        let px = |v| self.px(v);
        // Heights and buttons have an odd number of pixels: the lines of a sign have a middle one.
        let (top, gap, side, close, edge) = (px(6), px(6), px(30) | 1, px(20) | 1, px(12));
        let bottom = top + (px(32) | 1);
        let inset = (bottom - top - close) / 2;
        let n = self.pages.len().max(1) as i32;
        let more = RECT { left: w - edge - side, top, right: w - edge, bottom };
        let room = more.left - 2 * gap - side - edge;
        let wide = (room / n - gap).min(px(200)).max(px(44));
        // More of them than there is room for: the one that is shown is in sight.
        let over = ((self.pages.at() as i32 + 1) * (wide + gap) - gap - room).max(0);
        let mut p = Places { more, ..Default::default() };
        for i in 0..self.pages.len() as i32 {
            let left = edge + i * (wide + gap) - over;
            p.tabs.push(RECT { left, top, right: left + wide, bottom });
            p.closes.push(RECT { left: left + wide - inset - close, top: top + inset, right: left + wide - inset, bottom: top + inset + close });
        }
        let after = p.tabs.last().map_or(edge, |t| t.right + gap).min(more.left - gap - side);
        p.add = RECT { left: after, top, right: after + side, bottom };
        let mut y = px(TOP);
        if self.pages.now().is_some_and(|p| p.news) {
            p.news = RECT { left: edge, top: y, right: w - edge, bottom: y + side };
            let shut = RECT { left: w - edge - side, ..p.news };
            p.buttons.extend([(Hot::Leave, shut), (Hot::Again, RECT { left: shut.left - gap - self.words[2], right: shut.left - gap, ..shut })]);
            y += px(ROW);
        }
        if self.strip != Strip::None {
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
            y += px(2);
        }
        p.line = RECT { left: 0, top: (h - px(BELOW)).max(y), right: w, bottom: h.max(y) };
        let (right, end) = ((w - px(BAR)).max(1), (p.line.top - px(BAR)).max(y + 1));
        p.text = RECT { left: 0, top: y, right, bottom: end };
        p.down = RECT { left: right, top: y, right: w, bottom: end };
        p.across = RECT { left: 0, top: end, right, bottom: p.line.top };
        p
    }

    /// The two scrollbars, down and across, in the numbers of what the text field said last.
    pub fn bars(&self, p: &Places) -> [Bar; 2] {
        let end = self.px(4);
        let bar = |from: i32, to: i32, page, max| Bar { top: from + end, len: to - from - 2 * end, page, max, min_thumb: self.px(32) };
        let s = self.scroll;
        [bar(p.down.top, p.down.bottom, s.page.1, s.most.1), bar(p.across.left + self.px(10), p.across.right, s.page.0, s.most.0)]
    }

    pub fn hit(&self, w: i32, h: i32, x: i32, y: i32) -> Hot {
        let p = self.places(w, h);
        let on = |r: &RECT| inside(r, x, y);
        if let Some(b) = p.buttons.iter().chain(&self.items).find(|b| on(&b.1)) {
            return b.0;
        }
        let narrow = p.tabs.first().is_some_and(|t| t.right - t.left < self.px(72));
        match () {
            _ if on(&p.more) => Hot::More,
            _ if on(&p.add) => Hot::Add,
            _ if x >= p.add.left => if on(&p.down) && self.bars(&p)[0].thumb(0).is_some() { Hot::Down } else { Hot::None },
            _ if on(&p.across) && self.bars(&p)[1].thumb(0).is_some() => Hot::Across,
            _ if on(&p.down) && self.bars(&p)[0].thumb(0).is_some() => Hot::Down,
            _ => match (p.closes.iter().position(on), p.tabs.iter().position(on)) {
                // where there is hardly room for a name, a click is meant for the tab, not for its end
                (Some(i), _) if !narrow || i == self.pages.at() => Hot::Close(i),
                (_, Some(i)) => Hot::Tab(i),
                _ => Hot::None,
            },
        }
    }
    /// The box of something that can be pointed at.
    pub fn place_of(&self, w: i32, h: i32, what: Hot) -> Option<RECT> {
        let p = self.places(w, h);
        match what {
            Hot::Tab(i) => p.tabs.get(i).copied(),
            Hot::Close(i) => p.closes.get(i).copied(),
            Hot::Add => Some(p.add),
            Hot::More => Some(p.more),
            _ => p.buttons.iter().chain(&self.items).find(|b| b.0 == what).map(|b| b.1),
        }
    }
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

/// Paints what Windows asks for. Everything is put together out of sight first.
pub unsafe fn window(app: &mut App, h: HWND, dc: HDC, part: RECT) {
    unsafe {
        let mut client: RECT = std::mem::zeroed();
        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(h, &mut client);
        let title = caption::height(h);
        let part = RECT { top: part.top.max(title), ..part };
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
            SetViewportOrgEx(mem, -part.left, title - part.top, null_mut());
            let p = app.places(client.right, client.bottom - title);
            fill(mem, RECT { left: part.left, top: part.top - title, right: part.right, bottom: part.bottom - title }, ground());
            app.moves.busy = false;
            tabs(app, mem, &p);
            strip(app, mem, &p);
            bars(app, mem, &p);
            below(app, mem, &p);
            GdiFlush();
            if frost::on(h) {
                let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (w * tall) as usize);
                frost::alpha(pixels, &[ground()], frost::kept(h));
                // The text field is a layer with a ground of its own: nothing but the glass is under it.
                let t = p.text;
                for y in (t.top + title).max(part.top)..(t.bottom + title).min(part.bottom) {
                    let row = &mut pixels[((y - part.top) * w) as usize..][..w as usize];
                    let (from, to) = ((t.left - part.left).clamp(0, w), (t.right - part.left).clamp(0, w));
                    row[from as usize..to as usize].fill(0);
                }
            } else {
                for c in app.children(&p) {
                    ExcludeClipRect(dc, c.left, c.top + title, c.right, c.bottom + title);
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
        IntersectClipRect(dc, 0, l.add.top, l.more.left - app.px(6), l.add.bottom);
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
            let narrow = r.right - r.left < app.px(72);
            let (at, room) = (l.closes[i], r.right - l.closes[i].right);
            let r = RECT { left: x.round() as i32, right: (x + w).round() as i32, ..*r };
            let back = mix(mix(ground, p.hover, lit), ice::open(ground), on);
            if on > 0.01 || lit > 0.01 {
                round(dc, r, back, app.px(11));
                ice(dc, r, app.px(11), on.max(FAINT * lit), scale);
            }
            let close = RECT { left: r.right - room - (at.right - at.left), right: r.right - room, ..at };
            let ends = !narrow || i == now;
            let before = app.px(if narrow { 8 } else { 14 });
            let text = RECT { left: r.left + before, right: if ends { close.left - app.px(4) } else { r.right - before }, ..r };
            if text.right - text.left > app.px(8) {
                label(dc, &name, text, app.ui_font, mix(p.dim, p.text, on.max(lit)), DT_LEFT);
            }
            if !ends {
                continue;
            }
            if cross > 0.01 {
                round(dc, close, mix(back, p.text, 0.15 * cross), app.px(8));
                ice(dc, close, app.px(8), FAINT * cross, scale);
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
        let lit = button(app, dc, Hot::Add, add, false);
        strokes(dc, square(add), scale, &PLUS, lit);
        let ink = button(app, dc, Hot::More, l.more, app.open);
        sign(app, dc, "\u{E712}", square(l.more), ink);
    }
}

/// The ground of a button with a sign, and the colour of that.
unsafe fn button(app: &mut App, dc: HDC, what: Hot, r: RECT, held: bool) -> u32 {
    let (p, ground) = (pal(), ground());
    let lit = app.moves.to(What::Lit(what), 0.0, (app.hot == what || held) as u8 as f32);
    if lit > 0.01 {
        unsafe {
            round(dc, square(r), mix(ground, p.hover, lit), app.px(10));
            ice(dc, square(r), app.px(10), FAINT * lit, app.dpi as f32 / 96.0);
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
                        let ink = button(app, dc, what, r, false);
                        label(dc, "Aa", r, app.ui_font, ink, DT_CENTER);
                    }
                }
                _ => {
                    let ink = button(app, dc, what, r, false);
                    let up = [[(-4.0, 2.0), (0.0, -2.0)], [(0.0, -2.0), (4.0, 2.0)]];
                    let down = [[(-4.0, -2.0), (0.0, 2.0)], [(0.0, 2.0), (4.0, -2.0)]];
                    strokes(dc, square(r), scale, match what { Hot::Before => &up, Hot::Next => &down, _ => &CROSS }, ink);
                }
            }
        }
    }
}

unsafe fn bars(app: &mut App, dc: HDC, l: &Places) {
    let (ground, p) = (ground(), pal());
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
        fill(dc, RECT { bottom: l.line.top + 1, ..l.line }, mix(ground(), p.line, 0.6));
        app.items.clear();
        let Some(page) = app.pages.now() else { return };
        let at = app.at;
        let (pad, inset) = (app.px(8), app.px(3));
        let mut right = l.line.right - app.px(6);
        let mut items = vec![];
        for (what, s) in [(Hot::Encoding, page.encoding.name().to_string()), (Hot::Ends, if page.mixed.is_some() { format!("{} + ", page.ends.name()) } else { page.ends.name().into() }), (Hot::Zoom, percent(app.kept.zoom))] {
            let s = s.trim_end().to_string();
            let w = wide(dc, font, &s) + 2 * pad;
            items.push((what, RECT { left: right - w, top: l.line.top + inset, right, bottom: l.line.bottom - inset + 1 }, s));
            right -= w + app.px(2);
        }
        let left = l.line.left + app.px(6);
        let place = match page.coming() {
            Some(done) => tr("Opening… {}").replace("{}", &percent(done)),
            None => tr("Line {}, column {}").replacen("{}", &at.line.to_string(), 1).replacen("{}", &at.column.to_string(), 1),
        };
        let w = wide(dc, font, &place) + 2 * pad;
        // what does not fit is left out, and nothing is cut in the middle
        let mut x = left;
        if left + w <= right {
            items.push((Hot::Line, RECT { left, top: l.line.top + inset, right: left + w, bottom: l.line.bottom - inset + 1 }, place));
            x += w + app.px(4);
        }
        let n = if at.marked > 0 { at.marked } else { at.all };
        let count = plural(n as u64, "character", "characters");
        let count = if at.marked > 0 { format!("{count} / {}", at.all) } else { count };
        for s in [Some(count), page.binary.then(|| tr("Not a text, read only").to_string())].into_iter().flatten() {
            let w = wide(dc, font, &s);
            if x + pad + w <= right {
                label(dc, &s, RECT { left: x + pad, top: l.line.top + inset, right: x + pad + w + 2, bottom: l.line.bottom - inset + 1 }, font, p.dim, DT_LEFT);
                x += w + 2 * pad;
            }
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
        for f in [app.ui_font, app.small_font, app.icon_font] {
            if !f.is_null() {
                DeleteObject(f);
            }
        }
        let font = |face: &str, px: i32| {
            let name: Vec<u16> = face.encode_utf16().chain([0]).collect();
            // the letters of the file manager
            CreateFontW(-app.px(px), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, CLEARTYPE_QUALITY as u32, 0, name.as_ptr())
        };
        let face = winrust_common::style::ui_face();
        (app.ui_font, app.small_font, app.icon_font) = (font(face, 13), font(face, 12), font(icon_face(), 16));
        let dc = GetDC(null_mut());
        let old = SelectObject(dc, app.ui_font);
        app.words = ["Replace", "Replace all", "Read again"].map(|s| wide(dc, app.ui_font, tr(s)) + 2 * app.px(12));
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
    }
}
