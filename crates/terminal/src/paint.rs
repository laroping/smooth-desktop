//! Drawing: the tabs and the grid of characters, into one picture that is copied to the window at once.
use crate::moves::What;
use crate::{App, Hot};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use winrust_common::ice::FAINT;
use winrust_common::style::{mix, pal, rgb, style};

/// The sixteen colours programs name, on dark and on light ground.
const DARK: [u32; 16] = [0x2e2e36, 0xf7768e, 0x6fd58a, 0xe6c06a, 0x7aa2f7, 0xbb9af7, 0x62cfe0, 0xc8c8d2, 0x6b6b7a, 0xff94a6, 0x8ef0a6, 0xffd98a, 0x9dbcff, 0xd2b8ff, 0x8ce8f5, 0xffffff];
const LIGHT: [u32; 16] = [0x1f1f24, 0xc4264a, 0x1c7c3c, 0x8a6200, 0x2458c4, 0x7b3fc0, 0x0b7285, 0x6b6b73, 0x55555e, 0xd83a5e, 0x23914a, 0xa37400, 0x2f6ae0, 0x8e50d8, 0x0f869c, 0x2a2a30];

/// `0xRRGGBB` as GDI wants it.
fn hex(c: u32) -> u32 {
    rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub fn color(c: vt100::Color, default: u32, bold: bool, light: bool) -> u32 {
    let named = if light { &LIGHT } else { &DARK };
    match c {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => rgb(r, g, b),
        vt100::Color::Idx(i) if i < 16 => hex(named[usize::from(if bold && i < 8 { i + 8 } else { i })]),
        vt100::Color::Idx(i) if i < 232 => {
            let step = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
            let i = i - 16;
            rgb(step(i / 36), step(i / 6 % 6), step(i % 6))
        }
        vt100::Color::Idx(i) => {
            let v = 8 + (i - 232) * 10;
            rgb(v, v, v)
        }
    }
}

/// What the terminal is written on: the dark theme's ground, taken further towards black.
pub fn ground() -> u32 {
    let p = pal();
    if style().light() { p.bg } else { mix(p.bg, 0, 0.45) }
}

unsafe fn fill(dc: HDC, r: RECT, c: u32) {
    unsafe {
        SetBkColor(dc, c);
        ExtTextOutW(dc, 0, 0, ETO_OPAQUE, &r, null(), 0, null());
    }
}

/// A smooth rounded rectangle.
unsafe fn round(dc: HDC, r: RECT, c: u32, radius: i32) {
    unsafe {
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
            return fill(dc, r, c);
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        // From edge to edge of its pixels: otherwise it lies half a pixel beside the sign in it.
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let mut path: *mut GpPath = null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        let (wide, tall) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let d = (winrust_common::home::rounded(wide, tall, radius as f32, GetDeviceCaps(dc, LOGPIXELSY as i32) as f32 / 96.0) * 2.0).min(wide).min(tall);
        if d < 1.0 {
            GdipDeletePath(path);
            GdipDeleteGraphics(g);
            return fill(dc, r, c);
        }
        let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        let mut brush: *mut GpSolidFill = null_mut();
        let argb = 0xFF00_0000 | (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF);
        GdipCreateSolidFill(argb, &mut brush);
        GdipFillPath(g, brush as *mut GpBrush, path);
        GdipDeleteBrush(brush as *mut GpBrush);
        GdipDeletePath(path);
        GdipDeleteGraphics(g);
    }
}

unsafe fn label(dc: HDC, s: &str, mut r: RECT, font: HFONT, c: u32, how: u32) {
    unsafe {
        let text: Vec<u16> = s.encode_utf16().collect();
        SelectObject(dc, font);
        SetTextColor(dc, c);
        SetBkMode(dc, TRANSPARENT as i32);
        DrawTextW(dc, text.as_ptr(), text.len() as i32, &mut r, how | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
    }
}

/// Lines through `points`, with round ends, around the middle of `r`. Signs drawn like this are in the middle to the pixel, which
/// those of a font are not.
unsafe fn strokes(dc: HDC, r: RECT, scale: f32, points: &[[(f32, f32); 2]], c: u32) {
    unsafe {
        let mut g: *mut GpGraphics = null_mut();
        if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
            return;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let argb = 0xFF00_0000 | (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF);
        let mut pen: *mut GpPen = null_mut();
        GdipCreatePen1(argb, 1.25 * scale, UnitPixel, &mut pen);
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        let (x, y) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
        for [a, b] in points {
            GdipDrawLine(g, pen, x + a.0 * scale, y + a.1 * scale, x + b.0 * scale, y + b.1 * scale);
        }
        GdipDeletePen(pen);
        GdipDeleteGraphics(g);
    }
}
const CROSS: [[(f32, f32); 2]; 2] = [[(-3.5, -3.5), (3.5, 3.5)], [(-3.5, 3.5), (3.5, -3.5)]];
const PLUS: [[(f32, f32); 2]; 2] = [[(-5.0, 0.0), (5.0, 0.0)], [(0.0, -5.0), (0.0, 5.0)]];

/// Everything below the title bar; `dc` has its origin there. Says whether something is still moving.
pub unsafe fn draw(app: &mut App, h: HWND, dc: HDC, width: i32, height: i32) -> bool {
    unsafe {
        let ground = ground();
        fill(dc, RECT { left: 0, top: 0, right: width, bottom: height }, ground);
        app.moves.busy = false;
        tabs(app, dc, width, ground);
        grid(app, h, dc, width, height, ground);
        app.moves.busy
    }
}

/// The light on such a rectangle, where there is glass.
unsafe fn ice(dc: HDC, r: RECT, radius: i32, much: f32, scale: f32) {
    let across = winrust_common::home::rounded((r.right - r.left) as f32, (r.bottom - r.top) as f32, radius as f32, scale) * 2.0;
    unsafe { winrust_common::ice::shine(dc, r, across.round() as i32, much, scale) };
}

/// Round enough for a tab to be a pill, as long as the corners of the settings are.
const PILL: i32 = 20;

unsafe fn tabs(app: &mut App, dc: HDC, width: i32, ground: u32) {
    unsafe {
        let (p, scale, l) = (pal(), app.dpi as f32 / 96.0, app.layout(width));
        let mut end = app.px(12) as f32;
        for (i, r) in l.tabs.iter().enumerate() {
            let id = app.tabs[i].id;
            let hot = app.hot == Hot::Tab(i) || app.hot == Hot::Close(i);
            // A new one grows out of the one before it.
            let wide = (r.right - r.left) as f32;
            let first = if app.tabs.len() == 1 { wide } else { wide * 0.35 };
            let (x, w) = (app.moves.to(What::X(id), r.left as f32, r.left as f32), app.moves.to(What::W(id), first, wide));
            let on = app.moves.to(What::On(id), if app.tabs.len() == 1 { 1.0 } else { 0.0 }, (i == app.active) as u8 as f32);
            let lit = app.moves.to(What::Hot(id), 0.0, hot as u8 as f32);
            let cross = app.moves.to(What::Cross(id), 0.0, (app.hot == Hot::Close(i)) as u8 as f32);
            let r = RECT { left: x.round() as i32, right: (x + w).round() as i32, ..*r };
            let back = mix(mix(ground, p.hover, lit), winrust_common::ice::open(ground), on);
            if on > 0.01 || lit > 0.01 {
                round(dc, r, back, app.px(PILL));
                ice(dc, r, app.px(PILL), on.max(FAINT * lit), scale);
            }
            let (at, room) = (l.closes[i], l.tabs[i].right - l.closes[i].right);
            let close = RECT { left: r.right - room - (at.right - at.left), right: r.right - room, ..at };
            let text = RECT { left: r.left + app.px(14), right: close.left - app.px(4), ..r };
            if text.right > text.left {
                label(dc, app.tabs[i].name, text, app.ui_font, mix(p.dim, p.text, on.max(lit)), DT_LEFT);
            }
            if cross > 0.01 {
                round(dc, close, mix(back, p.text, 0.15 * cross), app.px(8));
                ice(dc, close, app.px(8), FAINT * cross, scale);
            }
            strokes(dc, close, scale, &CROSS, mix(mix(ground, p.dim, 0.75), p.text, cross.max(0.6 * on)));
            end = end.max(x + w + app.px(6) as f32);
        }
        let x = app.moves.to(What::Buttons, l.add.left as f32, l.add.left as f32).max(end.min(l.add.left as f32));
        let shift = x.round() as i32 - l.add.left;
        for (r, what, hot) in [(l.add, What::Add, Hot::Add), (l.choose, What::Choose, Hot::Choose)] {
            // Square, so that the sign has as much room on every side.
            let side = r.right - r.left;
            let top = r.top + (r.bottom - r.top - side) / 2;
            let r = RECT { left: r.left + shift, top, right: r.right + shift, bottom: top + side };
            let lit = app.moves.to(what, 0.0, (app.hot == hot || hot == Hot::Choose && app.menu.is_some()) as u8 as f32);
            if lit > 0.01 {
                round(dc, r, mix(ground, p.hover, lit), app.px(10));
                ice(dc, r, app.px(10), FAINT * lit, scale);
            }
            let ink = mix(mix(ground, p.text, 0.75), p.text, lit);
            if what == What::Add {
                strokes(dc, r, scale, &PLUS, ink);
            } else {
                // It turns over while the list is open.
                let y = 2.0 - 4.0 * app.moves.to(What::Menu, 0.0, app.menu.is_some() as u8 as f32).clamp(0.0, 1.0);
                strokes(dc, r, scale, &[[(-4.0, -y), (0.0, y)], [(0.0, y), (4.0, -y)]], ink);
            }
        }
    }
}

/// One row of the grid at `y`.
unsafe fn line(app: &App, dc: HDC, row: u16, y: i32, ground: u32) {
    unsafe {
        let (p, light) = (pal(), style().light());
        let Some(tab) = app.tabs.get(app.active) else { return };
        let screen = tab.parser.screen();
        let cols = screen.size().1;
        let ox = app.origin().0;
        let (cw, ch) = (app.cell.0, app.cell.1);
        let mut col = 0;
        while col < cols {
            let look = |c: u16| {
                let cell = screen.cell(row, c)?;
                let mut fg = color(cell.fgcolor(), p.text, cell.bold(), light);
                let mut bg = color(cell.bgcolor(), ground, false, light);
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }
                if cell.dim() {
                    fg = mix(fg, ground, 0.4);
                }
                if app.selected(row, c) {
                    bg = p.active;
                }
                Some((fg, bg, cell.bold(), cell.underline()))
            };
            let Some(now) = look(col) else { break };
            let start = col;
            // cells that look alike are written at once, each character on its own place in the grid
            let (mut text, mut steps, mut blank): (Vec<u16>, Vec<i32>, bool) = (vec![], vec![], true);
            while col < cols && look(col) == Some(now) {
                let Some(cell) = screen.cell(row, col) else { break };
                if !cell.is_wide_continuation() {
                    let s = if cell.has_contents() { cell.contents() } else { " " };
                    blank &= s == " ";
                    let wide = if cell.is_wide() { 2 * cw } else { cw };
                    for (n, unit) in s.encode_utf16().enumerate() {
                        text.push(unit);
                        steps.push(if n == 0 { wide } else { 0 });
                    }
                }
                col += 1;
            }
            let (fg, bg, bold, underline) = now;
            let r = RECT { left: ox + i32::from(start) * cw, top: y, right: ox + i32::from(col) * cw, bottom: y + ch };
            if bg != ground {
                fill(dc, r, bg);
            }
            // Most of a screen is empty.
            if !blank {
                SelectObject(dc, if bold { app.bold_font } else { app.font });
                SetTextColor(dc, fg);
                SetBkMode(dc, TRANSPARENT as i32);
                ExtTextOutW(dc, r.left, y, 0, null(), text.as_ptr(), text.len() as u32, steps.as_ptr());
            }
            if underline {
                fill(dc, RECT { top: r.bottom - app.px(1).max(1), ..r }, fg);
            }
        }
    }
}

unsafe fn grid(app: &mut App, h: HWND, dc: HDC, width: i32, height: i32, ground: u32) {
    unsafe {
        let (ox, oy) = app.origin();
        let (cw, ch) = (app.cell.0, app.cell.1);
        let to = app.back as f32;
        let at = app.moves.to(What::Lines, to, to).max(0.0);
        let Some(tab) = app.tabs.get_mut(app.active) else { return };
        // Between two lines: the upper one is the first of the grid, moved up a little, and one more comes in from below.
        let upper = at.ceil() as usize;
        tab.parser.screen_mut().set_scrollback(upper);
        let moved = ((upper as f32 - at) * ch as f32).round() as i32;
        let (rows, _) = tab.parser.screen().size();
        let bottom = (oy + i32::from(rows) * ch).min(height);
        let saved = SaveDC(dc);
        IntersectClipRect(dc, 0, oy, width, bottom);
        for row in 0..rows {
            line(app, dc, row, oy + i32::from(row) * ch - moved, ground);
        }
        if moved > 0 {
            app.tabs[app.active].parser.screen_mut().set_scrollback(upper - 1);
            line(app, dc, rows - 1, oy + i32::from(rows) * ch - moved, ground);
        }
        RestoreDC(dc, saved);
        let back = app.back;
        let screen = app.tabs[app.active].parser.screen_mut();
        screen.set_scrollback(back);
        if !screen.hide_cursor() && back == 0 && moved == 0 {
            let (row, col) = screen.cursor_position();
            let (tx, ty) = ((ox + i32::from(col) * cw) as f32, (oy + i32::from(row) * ch) as f32);
            // It glides along with what is typed. To another place far away it jumps, as when the screen is cleared.
            if app.caret.is_none_or(|(r, c)| r.abs_diff(row) > 1 || c.abs_diff(col) > 12) {
                app.moves.set(What::CaretX, tx);
                app.moves.set(What::CaretY, ty);
            }
            app.caret = Some((row, col));
            let (x, y) = (app.moves.to(What::CaretX, tx, tx).round() as i32, app.moves.to(What::CaretY, ty, ty).round() as i32);
            let focused = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetFocus() == h;
            let thick = app.px(2).max(2);
            let c = pal().accent;
            if focused {
                round(dc, RECT { left: x, top: y + app.px(1), right: x + thick, bottom: y + ch - app.px(1) }, c, 1);
            } else {
                fill(dc, RECT { left: x, top: y + ch - thick, right: x + cw, bottom: y + ch }, c);
            }
        }

/// How much of the list stays over what is behind the window, of 255: nearly all. Its glass is for what is written in the window; with
/// the desktop in it, it looked like a hole.
const DENSE: u8 = 234;
/// Of black, right at the edge of the list, and how far its shadow goes.
const SHADE: f32 = 0.10;
const FAR: i32 = 18;

/// The list as it was painted, until the window under it is ready.
pub struct List {
    at: RECT,
    ground: Vec<u32>,
    drawn: Vec<u32>,
    radius: f32,
    shown: f32,
    glass: bool,
    reach: i32,
}

fn channel(c: u32, s: u32) -> f32 {
    (c >> s & 255) as f32
}
/// How far the middle of a pixel is outside of a `w` by `h` box with round corners (negative: inside).
fn outside(x: i32, y: i32, w: i32, h: i32, r: f32) -> f32 {
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    let (qx, qy) = ((x as f32 + 0.5 - hw).abs() - hw + r, (y as f32 + 0.5 - hh).abs() - hh + r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}
/// Each pixel becomes the middle of those around it, along rows and then along columns.
fn blur(px: &mut [u32], w: usize, h: usize, by: usize) {
    let mut line = vec![];
    for (count, long, step, next) in [(h, w, 1, w), (w, h, w, 1)] {
        for n in 0..count {
            line.clear();
            line.extend((0..long).map(|i| px[n * next + i * step]));
            let (mut sum, mut many) = ([0u32; 3], 0);
            let add = |sum: &mut [u32; 3], c: u32, plus: bool| for (k, v) in sum.iter_mut().enumerate() {
                let part = c >> (8 * k) & 255;
                *v = if plus { *v + part } else { *v - part };
            };
            for c in line.iter().take(by.min(long)) {
                add(&mut sum, *c, true);
                many += 1;
            }
            for i in 0..long {
                if i + by < long {
                    add(&mut sum, line[i + by], true);
                    many += 1;
                }
                if i > by {
                    add(&mut sum, line[i - by - 1], false);
                    many -= 1;
                }
                px[n * next + i * step] = (sum[0] / many) | (sum[1] / many) << 8 | (sum[2] / many) << 16;
            }
        }
    }
}

/// The list of shells, over everything, shaped like the menus of the file manager and of the same glass: what is written under
/// it shines through, blurred. It opens downwards, and goes the same way back. `pixels` are those of `dc`.
pub unsafe fn menu(app: &mut App, dc: HDC, pixels: &mut [u32], width: i32, height: i32, glass: bool) -> Option<List> {
    let t = app.moves.to(What::Menu, 0.0, app.menu.is_some() as u8 as f32).clamp(0.0, 1.0);
    if t < 0.01 {
        return None;
    }
    if let Some(i) = app.menu {
        app.marked = i;
    }
    let (panel, rows) = app.menu_rects(width);
    let row = rows.get(app.marked).copied()?;
    let top = if app.menu.is_some() && t < 0.05 { app.moves.set(What::Mark, row.top as f32); row.top as f32 } else { app.moves.to(What::Mark, row.top as f32, row.top as f32) };
    let p = pal();
    let scale = app.dpi as f32 / 96.0;
    let high = ((panel.bottom - panel.top) as f32 * (0.35 + 0.65 * t)).round() as i32;
    let at = RECT { bottom: (panel.top + high).min(height), right: panel.right.min(width), ..panel };
    let (w, h) = ((at.right - at.left).max(0) as usize, (at.bottom - at.top).max(0) as usize);
    if w == 0 || h == 0 {
        return None;
    }
    let tint = mix(p.bg, p.text, 0.12);
    let spot = |y: usize| (at.top as usize + y) * width as usize + at.left as usize;
    unsafe {
        GdiFlush();
        let under: Vec<u32> = (0..h).flat_map(|y| pixels[spot(y)..][..w].to_vec()).collect();
        let mut ground = under.clone();
        for _ in 0..3 {
            blur(&mut ground, w, h, app.px(7).max(1) as usize);
        }
        // COLORREF and pixels have red and blue the other way round
        let own = (tint & 0xFF) << 16 | (tint & 0xFF00) | (tint >> 16 & 0xFF);
        for c in &mut ground {
            *c = [0, 8, 16].into_iter().map(|s| ((channel(*c, s) * 0.5 + channel(own, s) * 0.5).round() as u32) << s).sum();
        }
        for (y, line) in ground.chunks(w).enumerate() {
            pixels[spot(y)..][..w].copy_from_slice(line);
        }
        let saved = SaveDC(dc);
        IntersectClipRect(dc, at.left, at.top, at.right, at.bottom);
        let y = top.round() as i32;
        let round_by = app.px(9);
        round(dc, RECT { top: y, bottom: y + row.bottom - row.top, ..row }, p.active, round_by);
        for (r, shell) in rows.iter().zip(&app.shells) {
            let glyph = RECT { left: r.left + app.px(8), right: r.left + app.px(28), ..*r };
            strokes(dc, glyph, scale, &[[(-5.0, -3.5), (-1.5, 0.0)], [(-1.5, 0.0), (-5.0, 3.5)], [(0.5, 4.0), (5.0, 4.0)]], p.dim);
            label(dc, shell.name, RECT { left: glyph.right + app.px(8), ..*r }, app.ui_font, p.text, DT_LEFT);
        }
        RestoreDC(dc, saved);
        GdiFlush();
        let drawn = (0..h).flat_map(|y| pixels[spot(y)..][..w].to_vec()).collect();
        for (y, line) in under.chunks(w).enumerate() {
            pixels[spot(y)..][..w].copy_from_slice(line);
        }
        Some(List { at, ground, drawn, radius: winrust_common::home::rounded(w as f32, h as f32, (round_by + row.left - panel.left) as f32, scale), shown: t, glass, reach: app.px(FAR) })
    }
}

impl List {
    /// Puts it over the finished picture of the window, whose pixels are premultiplied by now, with its shadow.
    pub fn lay(&self, pixels: &mut [u32], width: i32, height: i32) {
        let (w, h) = (self.at.right - self.at.left, self.at.bottom - self.at.top);
        for y in (-self.reach).max(-self.at.top)..(h + self.reach).min(height - self.at.top) {
            for x in (-self.reach).max(-self.at.left)..(w + self.reach).min(width - self.at.left) {
                let d = outside(x, y, w, h, self.radius);
                let (inside, near) = ((0.5 - d).clamp(0.0, 1.0), (1.0 - d.max(0.0) / self.reach as f32).max(0.0));
                let p = &mut pixels[((self.at.top + y) * width + self.at.left + x) as usize];
                let shade = SHADE * near * near * near * (1.0 - inside) * self.shown;
                let over = inside * self.shown;
                let own = if over > 0.0 && (0..w).contains(&x) && (0..h).contains(&y) { self.pixel((y * w + x) as usize) } else { [0.0; 4] };
                let mut out = 0;
                for (k, v) in own.into_iter().enumerate() {
                    let s = 8 * k as u32;
                    let was = channel(*p, s) * (1.0 - shade) + if k == 3 && self.glass { 255.0 * shade } else { 0.0 };
                    out |= ((was + (v - was) * over).round() as u32) << s;
                }
                *p = out;
            }
        }
    }
    /// Blue, green, red and alpha: the further from the ground, the more solid, as `frost::alpha` has it.
    fn pixel(&self, i: usize) -> [f32; 4] {
        const APART: f32 = 200.0;
        let (c, g) = (self.drawn[i], self.ground[i]);
        let parts = [0, 8, 16].map(|s| (channel(c, s), channel(g, s)));
        if !self.glass {
            return [parts[0].0, parts[1].0, parts[2].0, 0.0];
        }
        let far = parts.iter().map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        let open = (255.0 - f32::from(winrust_common::frost::tinted(DENSE))) * (APART - far).max(0.0) / APART;
        let a = 255.0 - open;
        let m = parts.map(|(c, g)| (c - g * open / 255.0).clamp(0.0, a));
        [m[0], m[1], m[2], a]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_blur_keeps_what_is_even_and_spreads_what_is_not() {
        let mut p = vec![0x0010_2030; 30 * 20];
        blur(&mut p, 30, 20, 5);
        assert!(p.iter().all(|c| *c == 0x0010_2030));
        p[10 * 30 + 15] = 0x00FF_FFFF;
        blur(&mut p, 30, 20, 3);
        assert!(p[10 * 30 + 15] & 255 < 0x40 && p[10 * 30 + 13] & 255 > 0x30);
    }
    #[test]
    fn the_list_has_round_corners_glass_and_a_shadow() {
        let (w, h) = (60, 40);
        let list = List { at: RECT { left: 30, top: 30, right: 90, bottom: 70 }, ground: vec![0x0020_2020; w * h], drawn: vec![0x0020_2020; w * h], radius: 12.0, shown: 1.0, glass: true, reach: 10 };
        let mut px = vec![0xFF10_1010u32; 120 * 100];
        list.lay(&mut px, 120, 100);
        let at = |x: usize, y: usize| px[y * 120 + x];
        assert_eq!(at(60, 50) >> 24, u32::from(DENSE));
        assert!(at(31, 31) >> 24 == 255 && at(31, 31) & 255 <= 0x10, "the corner is the window, in the shadow");
        assert!(at(60, 72) & 255 < 0x10 && at(5, 5) == 0xFF10_1010);
        // premultiplied: no channel is above the alpha
        assert!(px.iter().all(|v| [16, 8, 0].iter().all(|s| (v >> s & 255) <= v >> 24)));
    }
}
