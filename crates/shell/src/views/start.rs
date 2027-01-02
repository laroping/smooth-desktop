//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::config::StartView;
use smooth_core::i18n::tr;
use smooth_core::start::{Target, Tile};
use smooth_core::{rect, Rect};
use smooth_platform::apps::App;
use std::collections::HashSet;

const PAD: f32 = 18.0;
const COLS: usize = 6;
const TILE: f32 = 92.0;
const FOLDER_COLS: usize = 4;
pub const ICON_SIZE: f32 = 40.0;
pub const FOLDER_RADIUS: f32 = 13.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 202.0;
const LINE: f32 = 36.0;

/// How many pins are next to each other, in Start itself and in a folder.
pub fn cols(st: &State, folder: bool) -> usize {
    Tiles::of(st, folder).cols
}
fn pins_h(st: &State) -> f32 {
    Tiles::of(st, false).height(st.start_pins().0.len())
}

/// How apps are laid out: how many are beside each other, how high each is, its icon and where that is.
struct Tiles {
    cols: usize,
    h: f32,
    icon: f32,
    top: f32,
    /// The name stands beside the icon and not under it.
    line: bool,
    font: f32,
}
impl Tiles {
    fn of(st: &State, folder: bool) -> Tiles {
        let usual = Tiles { cols: if folder { FOLDER_COLS } else { COLS }, h: TILE, icon: ICON_SIZE, top: 12.0, line: false, font: 12.0 };
        if folder {
            return usual;
        }
        let z = st.cfg.bar.start_size.factor();
        let t = match st.cfg.bar.start_view {
            StartView::Grid => usual,
            StartView::List => Tiles { cols: 2, h: 46.0, icon: 26.0, line: true, font: 13.5, ..usual },
            StartView::Compact => Tiles { cols: 8, h: 74.0, icon: 30.0, top: 8.0, font: 11.5, ..usual },
        };
        Tiles { h: (t.h * z).round(), icon: (t.icon * z).round(), top: (t.top * z).round(), ..t }
    }
    /// How high `n` of them are together. One row stays when there is none.
    fn height(&self, n: usize) -> f32 {
        n.div_ceil(self.cols).max(1) as f32 * self.h
    }
    /// The icon inside the clickable area.
    fn icon(&self, spot: Rect) -> Rect {
        if self.line {
            return rect(spot.x + 12.0, spot.cy() - self.icon / 2.0, self.icon, self.icon);
        }
        rect(spot.cx() - self.icon / 2.0, spot.y + self.top, self.icon, self.icon)
    }
    /// Whether all of a name is to be seen there.
    fn fits(&self, ui: &Ui, r: Rect, name: &str) -> bool {
        let room = if self.line { r.right() - 24.0 - self.icon(r.inset(4.0, 3.0)).right() } else { r.w - 18.0 };
        ui.p.measure(name, self.font, 400) <= room
    }
    fn name(&self, ui: &Ui, r: Rect, name: &str) {
        let c = ui.c.text;
        if self.line {
            let x = self.icon(r.inset(4.0, 3.0)).right() + 12.0;
            return ui.text(name, rect(x, r.y, r.right() - 12.0 - x, r.h), self.font, 400, c);
        }
        // Under the icon, as far from it as in the usual layout.
        let y = r.bottom() - 31.0 + (TILE - ICON_SIZE - self.h + self.icon - 12.0 + self.top) / 2.0;
        ui.center(name, rect(r.x + 9.0, y.min(r.bottom() - 21.0), r.w - 18.0, 20.0), self.font, 400, c);
    }
}
/// The heading of a letter.
const LETTER: f32 = 26.0;
/// The listed apps by their first letter. What begins with something else comes first, under one sign.
fn letters<'a>(listed: &[&'a App]) -> Vec<(char, Vec<&'a App>)> {
    let mut v: std::collections::BTreeMap<char, Vec<_>> = Default::default();
    for &a in listed {
        // An Ł is found under the L.
        let first = a.name.trim_start().chars().next().map(smooth_core::search::fold).and_then(|c| c.to_uppercase().next());
        v.entry(first.filter(|c| c.is_alphabetic()).unwrap_or('#')).or_default().push(a);
    }
    v.into_iter().collect()
}
/// How high the list of all apps is, without its heading.
fn list_h(st: &State, listed: &[&App]) -> f32 {
    let t = Tiles::of(st, false);
    if st.cfg.search.letters { letters(listed).iter().map(|l| LETTER + t.height(l.1.len())).sum() } else { t.height(listed.len()) }
}
/// Where in the scrolled part the apps with that letter begin.
pub fn letter_at(st: &State, c: char) -> Option<f32> {
    let t = Tiles::of(st, false);
    let above = 30.0 + pins_h(st) + groups_h(st) + if recent(st) > 0 { 34.0 + recent(st).div_ceil(2) as f32 * 48.0 } else { 0.0 } + 34.0;
    let all = letters(&listed(st));
    let n = all.iter().position(|l| l.0 == c)?;
    Some(above + all[..n].iter().map(|l| LETTER + t.height(l.1.len())).sum::<f32>())
}
/// What is hidden from Start, to be looked up quickly.
fn hidden(st: &State) -> HashSet<&str> {
    st.cfg.bar.start_hidden.iter().map(String::as_str).collect()
}
/// The groups somebody has made, without what is hidden. One of which nothing is left is not shown either.
fn groups(st: &State) -> Vec<(&str, Vec<&str>)> {
    let hidden = hidden(st);
    let all = st.cfg.bar.start_groups.iter().filter_map(|g| {
        let left: Vec<&str> = g.apps.iter().map(String::as_str).filter(|a| !hidden.contains(a)).collect();
        (g.apps.is_empty() || !left.is_empty()).then_some((g.name.as_str(), left))
    });
    all.collect()
}
/// How high they are, with their headings.
fn groups_h(st: &State) -> f32 {
    groups(st).iter().map(|g| 34.0 + Tiles::of(st, false).height(g.1.len())).sum()
}

/// The apps listed below the pins.
fn listed(st: &State) -> Vec<&App> {
    if !st.cfg.search.all_apps {
        return vec![];
    }
    let hidden = hidden(st);
    st.apps.iter().filter(|a| !hidden.contains(a.id.as_str())).collect()
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = ((st.results.len() as f32).min(ROWS as f32 + 0.5) * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        return (800.0f32.min(ctx.w - 24.0), PAD + 48.0 + 12.0 + list + 12.0 + 20.0 + PAD);
    }
    let (tiles, z) = (Tiles::of(st, false), st.cfg.bar.start_size.factor());
    let pins = pins_h(st).min(3.0 * TILE * z);
    let recent = if st.cfg.search.recent { st.recent.len().min(6).div_ceil(2) as f32 } else { 0.0 };
    // Pins, recent files and the beginning of all apps, so that it is clear there is more below.
    let apps = if listed(st).is_empty() { 0.0 } else { 34.0 + (2.4 * TILE * z / tiles.h).floor() * tiles.h + 0.4 * tiles.h };
    let list = 30.0 + pins + groups_h(st) + if recent > 0.0 { 34.0 + recent * 48.0 } else { 0.0 } + apps;
    ((640.0 * z).min(ctx.w - 24.0), (PAD + 48.0 + 12.0 + list + 10.0 + 40.0 + PAD).min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let top = a.cut_top(48.0);
    ui.field(top, Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    a.cut_top(12.0);
    if searching(st) {
        return results(ui, a);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    let listed = listed(st);
    let list = 30.0
        + pins_h(st)
        + groups_h(st)
        + if recent(st) > 0 { 34.0 + recent(st).div_ceil(2) as f32 * 48.0 } else { 0.0 }
        + if listed.is_empty() { 0.0 } else { 34.0 + list_h(st, &listed) };
    if st.cfg.search.letters && !listed.is_empty() {
        // All letters there are, one above the other. The list gives them a narrow strip.
        let strip = a.cut_right(20.0);
        let all = letters(&listed);
        let each = (strip.h / all.len() as f32).min(19.0);
        let mut y = strip.cy() - each * all.len() as f32 / 2.0;
        for (c, _) in all {
            let r = rect(strip.x, y, strip.w, each);
            ui.spot(r, &c.to_string(), 6.0, Act::Letter(c));
            ui.center(&c.to_string(), r, (each * 0.62).clamp(7.0, 11.0), 600, ui.c.dim);
            y += each;
        }
    }
    ui.out.body = Some((a, list));

    use smooth_platform::util::Folder as F;
    let s = &st.cfg.search;
    let shortcuts: Vec<_> = [
        (s.videos, g::VIDEO, tr("Videos"), F::Videos),
        (s.pictures, g::PICTURE, tr("Pictures"), F::Pictures),
        (s.documents, g::FILE, tr("Documents"), F::Documents),
        (s.downloads, g::DOWNLOAD, tr("Downloads"), F::Downloads),
        (s.explorer, g::FOLDER, tr("File Explorer"), F::Explorer),
    ]
    .into_iter()
    .filter_map(|(on, gl, l, f)| on.then_some((gl, l, f)))
    .collect();
    let me = foot.cut_left(if shortcuts.is_empty() { 260.0 } else { 200.0 });
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    let name = st.name();
    match st.cfg.general.account_picture.then(|| st.icon(crate::icons::ME)).flatten() {
        Some(b) => ui.p.image(&b, pic, 15.0, 1.0),
        None => {
            ui.p.fill(pic, 15.0, c.accent);
            let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
            ui.center(&initial, pic, 13.5, 600, c.on_accent);
        }
    }
    ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    let named = (30.0 + 10.0 + ui.p.measure(name, 13.0, 600) + 14.0).min(me.w);
    ui.spot(rect(me.x - 4.0, me.y + 1.0, named + 4.0, me.h - 2.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        let b = foot.cut_right(40.0).center(36.0, 36.0);
        ui.sign(gl, b, 16.0, c.dim);
        ui.spot(b, l, 18.0, act).tip = Some(l.into());
    }
    if !shortcuts.is_empty() {
        let sep = foot.cut_right(12.0);
        ui.p.fill(rect(sep.cx() - 0.5, sep.y + 10.0, 1.0, sep.h - 20.0), 0.5, c.line);
        for (gl, l, f) in shortcuts {
            let b = foot.cut_right(38.0).center(34.0, 34.0);
            ui.sign(gl, b, 15.5, c.dim);
            ui.spot(b, l, 17.0, Act::Folder(f)).tip = Some(l.into());
        }
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn app_icon(ui: &Ui, r: Rect, id: &str) {
    let key = ui.st.cfg.bar.icons.get(id).map_or(id, |s| s.as_str());
    ui.picture(&IconRef::App(key.into()), r);
}

/// The plate of a folder is a little larger than the icon of an app: most of those are round or have air around them.
fn plate(icon: Rect) -> Rect {
    icon.inset(-3.0, -3.0)
}
/// Apps go into a folder from the left to the right and from the top to the bottom, in places that never move. Two alone
/// stand across from each other, so that no half of it is empty.
fn miniature(r: Rect, count: usize, i: usize) -> Rect {
    let (size, step) = match count {
        1 => (26.0, 0.0),
        2 => (18.0, 9.0),
        _ => (16.0, 9.5),
    };
    let (right, low) = if count == 2 { (i == 1, i == 1) } else { (i % 2 == 1, i >= 2) };
    // As large as the plate is.
    let k = r.w / (ICON_SIZE + 6.0);
    let (size, step) = (size * k, step * k);
    let side = |on: bool| if on { step } else { -step };
    r.center(size, size).offset(side(right), side(low))
}

fn folder_icon<'a>(ui: &Ui, icon: Rect, apps: impl Iterator<Item = &'a str> + Clone) {
    let r = plate(icon);
    if !ui.p.sees(r) {
        return;
    }
    // Clear glass: hardly a colour of its own, and light only along its upper edge.
    let (top, bottom, rim) = if ui.c.dark { (0.17, 0.09, 0.16) } else { (0.78, 0.52, 0.95) };
    if !ui.c.dark {
        ui.p.fill(r.inset(-0.5, -0.5).offset(0.0, 0.7), FOLDER_RADIUS + 0.5, Color::BLACK.alpha(0.09));
    }
    ui.p.fill_gradient(r, FOLDER_RADIUS, &[(0.0, Color::WHITE.alpha(top)), (1.0, Color::WHITE.alpha(bottom))], false);
    ui.p.stroke(r.inset(0.5, 0.5), FOLDER_RADIUS - 0.5, 1.0, Color::WHITE.alpha(rim));
    let preview = apps.take(4);
    let count = preview.clone().count();
    for (i, id) in preview.enumerate() {
        app_icon(ui, miniature(r, count, i), id);
    }
}

pub fn drag_icon(ui: &Ui, tile: &Tile) {
    let r = ui.p.area().center(ICON_SIZE, ICON_SIZE);
    match tile {
        Tile::App(id) => app_icon(ui, r, id),
        Tile::Folder(id) => {
            if let Some(f) = ui.st.start_pins().folder(*id) {
                folder_icon(ui, r, f.apps.iter().map(String::as_str));
            }
        }
    }
}

pub fn folder_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let count = st.start_folder().map_or(0, |f| f.apps.len());
    let rows = count.div_ceil(FOLDER_COLS).clamp(1, 3);
    (436.0, (80.0 + TILE * rows as f32).min(size(st, ctx).1 - 32.0))
}

pub fn folder(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area().inset(PAD, PAD);
    let header = a.cut_top(38.0);
    if ui.st.field == Some(Field::FolderName) {
        ui.field(header.inset(24.0, 0.0), Field::FolderName, tr("Folder name"), None, 16.0);
    } else {
        let width = (ui.p.measure(&f.name, 16.0, 600) + 32.0).clamp(72.0, header.w);
        let title = header.center(width, header.h);
        ui.spot(title, &f.name, 12.0, Act::EditFolder(f.id)).tip = Some(tr("Rename").into());
        ui.center(&f.name, title.inset(8.0, 0.0), 16.0, 600, ui.c.text);
    }
    a.cut_top(6.0);
    ui.out.body = Some((a, TILE * f.apps.len().div_ceil(FOLDER_COLS).max(1) as f32));
}

pub fn folder_body(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area();
    grid(ui, &mut a, Some(f.id));
}

/// The plate a folder opens out of.
pub fn folder_plate(st: &State, spot: Rect) -> Rect {
    plate(Tiles::of(st, false).icon(spot))
}

/// Draw both the static tiles and their individual layers during a drag.
pub fn paint_tile(ui: &Ui, r: Rect, tile: &Tile, group: Option<&str>, in_folder: bool) {
    let q = r.inset(4.0, 3.0);
    let tiles = Tiles::of(ui.st, in_folder);
    let icon = tiles.icon(q);
    let pins = ui.st.start_pins();
    match (tile, group) {
        (Tile::App(id), None) => {
            app_icon(ui, icon, id);
            tiles.name(ui, r, &ui.st.app_name(id));
        }
        (Tile::App(id), Some(held)) => {
            folder_icon(ui, icon, [id.as_str(), held].into_iter());
            let base = tr("New folder");
            let name = pins.folder_name(base);
            tiles.name(ui, r, &name);
        }
        (Tile::Folder(id), _) => {
            let Some(f) = pins.folder(*id) else { return };
            folder_icon(ui, icon, f.apps.iter().map(String::as_str).chain(group));
            tiles.name(ui, r, &f.name);
        }
    }
    if group.is_some() {
        ui.p.stroke(q.inset(1.0, 1.0), 15.0, 2.0, ui.c.accent);
    }
}

/// The pins next to each other, in Start itself or in one of its folders. While one is moved, the others are layers of
/// their own, so here only their places are left.
fn grid(ui: &mut Ui, a: &mut Rect, folder: Option<u32>) {
    let st = ui.st;
    let Tiles { cols, h, .. } = Tiles::of(st, folder.is_some());
    let drag = st.pin_drag.as_ref().filter(|d| d.folder == folder);
    let pins = st.start_pins();
    let tiles = pins.tiles(folder).unwrap_or_default();
    if tiles.is_empty() && folder.is_none() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(h).inset(6.0, 0.0), 13.0, 400, ui.c.faint);
    }
    for row in tiles.chunks(cols) {
        for (i, r) in a.cut_top(h).columns(cols, 0.0).into_iter().enumerate() {
            ui.out.pin_cells.push(r);
            let Some(tile) = row.get(i).filter(|_| drag.is_none()) else { continue };
            let q = r.inset(4.0, 3.0);
            let act = Act::StartTile(tile.clone());
            match tile {
                Tile::App(id) => {
                    ui.spot(q, &st.app_name(id), 16.0, act).alt = Act::Open(What::Menu(Menu::StartApp(id.clone())));
                }
                Tile::Folder(id) => {
                    let Some(f) = pins.folder(*id) else { continue };
                    let s = ui.spot(q, &f.name, 16.0, act);
                    s.alt = Act::Open(What::Menu(Menu::StartFolder(*id)));
                    s.detail = tr("Folder").into();
                }
            }
            paint_tile(ui, r, tile, None, folder.is_some());
        }
    }
    if let Some(r) = drag.filter(|d| d.target == Target::Insert).and_then(|d| ui.out.pin_cells.get(d.gap)) {
        ui.p.fill(r.inset(5.0, 4.0), 16.0, ui.c.accent.alpha(0.13));
    }
}

fn tile(ui: &mut Ui, r: Rect, id: &str) {
    let name = ui.st.app_name(id);
    let q = r.inset(4.0, 3.0);
    let tiles = Tiles::of(ui.st, false);
    let cut = !tiles.fits(ui, r, &name);
    let s = ui.spot(q, &name, 16.0, Act::Launch(id.into()));
    s.alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    s.tip = cut.then(|| name.to_string());
    app_icon(ui, tiles.icon(q), id);
    tiles.name(ui, r, &name);
}
fn row_of<'a>(ui: &mut Ui, a: &mut Rect, ids: impl Iterator<Item = &'a str>) {
    let Tiles { cols, h, .. } = Tiles::of(ui.st, false);
    let ids: Vec<&str> = ids.collect();
    for row in ids.chunks(cols) {
        for (id, r) in row.iter().zip(a.cut_top(h).columns(cols, 0.0)) {
            tile(ui, r, id);
        }
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    if searching(st) {
        return found(ui);
    }
    let mut a = ui.p.area();
    ui.text(tr("Pinned"), a.cut_top(30.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    grid(ui, &mut a, None);
    for (name, apps) in groups(st) {
        ui.text(name, a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        if apps.is_empty() {
            ui.text(tr("Right-click an app to add it"), a.cut_top(Tiles::of(st, false).height(0)).inset(6.0, 0.0), 13.0, 400, c.faint);
        }
        row_of(ui, &mut a, apps.into_iter());
    }
    if recent(st) > 0 {
        let tiles = Tiles::of(st, false);
        ui.text(tr("Recent"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        for row in st.recent[..recent(st)].chunks(2) {
            let line = a.cut_top(48.0);
            for (i, (name, path)) in row.iter().enumerate() {
                // The pictures begin where those of the apps above do.
                let first = if tiles.line { 16.0 } else { line.w * 0.5 / tiles.cols as f32 - tiles.icon / 2.0 };
                let x = line.x + line.w * i as f32 / 2.0 + first;
                let mut r = rect(x - 8.0, line.y + 2.0, line.x + line.w * (i + 1) as f32 / 2.0 - 6.0 - x + 8.0, line.h - 4.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(26.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
    // The list takes a moment after the start.
    let listed = listed(st);
    if !listed.is_empty() {
        ui.text(tr("All apps"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    }
    if st.cfg.search.letters {
        for (c, apps) in letters(&listed) {
            ui.text(&c.to_string(), a.cut_top(LETTER).inset(6.0, 0.0), 12.5, 600, ui.c.accent);
            row_of(ui, &mut a, apps.iter().map(|a| a.id.as_str()));
        }
    } else {
        row_of(ui, &mut a, listed.iter().map(|a| a.id.as_str()));
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(20.0);
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        let k = foot.cut_left(w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.4);
    a.cut_right(14.0);
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    ui.out.body = Some((a, st.results.len() as f32 * ROW));
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    // The button is always lit: more room below it than between the lines.
    side.cut_top(4.0);
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(4.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}
/// The list of what was found.
fn found(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for (i, h) in st.results.iter().enumerate() {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 2.0);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        if !ui.p.sees(q) {
            continue;
        }
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_previews_keep_their_places_inside_the_plate() {
        let r = plate(rect(31.5, 72.0, ICON_SIZE, ICON_SIZE));
        for count in 1..=4 {
            let icons: Vec<_> = (0..count).map(|i| miniature(r, count, i)).collect();
            for (i, a) in icons.iter().enumerate() {
                assert!(a.x >= r.x + 4.0 && a.right() <= r.right() - 4.0 && a.y >= r.y + 4.0 && a.bottom() <= r.bottom() - 4.0, "{count} {a:?}");
                for b in &icons[i + 1..] {
                    assert!(a.right() <= b.x || b.right() <= a.x || a.bottom() <= b.y || b.bottom() <= a.y, "{count}: {a:?} {b:?}");
                }
            }
        }
        // The third and the fourth do not move those before them.
        assert_eq!([0, 1, 2].map(|i| miniature(r, 3, i)), [0, 1, 2].map(|i| miniature(r, 4, i)));
    }
    #[test]
    fn what_is_hidden_is_nowhere_in_start() {
        use smooth_core::config::StartGroup;
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.apps = ["Calculator", "Notepad", "Notion"].iter().map(|n| App { id: n.to_lowercase(), name: n.to_string(), ..Default::default() }).collect();
        st.taskbar_pins = vec!["calculator".into(), "notepad".into()];
        let group = |name: &str, apps: &[&str]| StartGroup { name: name.into(), apps: apps.iter().map(|a| a.to_string()).collect() };
        st.cfg.bar.start_groups = vec![group("Work", &["notion", "calculator"]), group("Sums", &["calculator"]), group("New", &[])];
        st.cfg.search.letters = true;
        let (before, all) = (list_h(&st, &listed(&st)), groups_h(&st));
        assert!(letter_at(&st, 'C').is_some());
        st.cfg.bar.start_hidden = vec!["calculator".into(), "gone".into()];
        let ids = |v: Vec<&App>| v.iter().map(|a| a.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(listed(&st)), ["notepad", "notion"]);
        // A letter without apps has no heading and takes no place.
        assert_eq!(letters(&listed(&st)).iter().map(|l| (l.0, l.1.len())).collect::<Vec<_>>(), [('N', 2)]);
        assert!(letter_at(&st, 'C').is_none() && list_h(&st, &listed(&st)) < before);
        // Nor does a group of which nothing is left. One that is still empty says how to fill it.
        assert_eq!(groups(&st), [("Work", vec!["notion"]), ("New", vec![])]);
        assert!(groups_h(&st) < all);
        // The pins of the bar are not chosen for Start. Those that are stay, until hiding takes them off.
        assert!(!st.start_pins().contains("calculator") && st.start_pins().contains("notepad") && st.pins().len() == 2);
        st.cfg.search.all_apps = false;
        assert!(listed(&st).is_empty());
        (st.cfg.search.all_apps, st.cfg.bar.start_hidden) = (true, vec![]);
        assert!(listed(&st).len() == 3 && groups(&st).len() == 3 && st.start_pins().contains("calculator"));
    }
    #[test]
    fn icons_and_names_stay_in_their_tiles_in_every_layout() {
        use smooth_core::config::{StartSize, StartView};
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        for view in StartView::ALL.iter().copied() {
            for size in StartSize::ALL.iter().copied() {
                (st.cfg.bar.start_view, st.cfg.bar.start_size) = (view, size);
                let t = Tiles::of(&st, false);
                let w = (640.0 * size.factor() - 2.0 * PAD) / t.cols as f32;
                let spot = rect(0.0, 0.0, w, t.h).inset(4.0, 3.0);
                let icon = plate(t.icon(spot));
                assert!(icon.x >= spot.x && icon.right() <= spot.right() && icon.y >= spot.y && icon.bottom() <= spot.bottom(), "{view:?} {size:?} {icon:?} {spot:?}");
                assert_eq!(t.height(0), t.h);
                assert_eq!(t.height(t.cols + 1), 2.0 * t.h);
                // A folder looks the same in all of them.
                assert_eq!((Tiles::of(&st, true).cols, Tiles::of(&st, true).h), (FOLDER_COLS, TILE));
            }
        }
    }
}
