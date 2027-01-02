//! Run, in place of the window of Windows, and no larger than that one: one line to type, what was typed before, and a way to
//! look for the file.
use crate::state::*;
use crate::ui::*;
use smooth_core::Rect;
use smooth_core::i18n::tr;

const W: f32 = 400.0;
const PAD: f32 = 14.0;
const HEAD: f32 = 26.0;
const FIELD: f32 = 38.0;
const BUTTON: f32 = 32.0;
const ROW: f32 = 30.0;
/// As many of the earlier lines are seen at once.
const MOST: usize = 7;

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let list = if st.ran_open { 8.0 + st.ran.len().min(MOST) as f32 * ROW } else { 0.0 };
    (W.min(ctx.w - 24.0), PAD + HEAD + FIELD + list + 12.0 + BUTTON + PAD)
}

/// A tile of ice as in the other windows, where there is glass. False: there is none.
fn tile(ui: &Ui, r: Rect, radius: f32, fill: f32, much: f32) -> bool {
    let l = &ui.st.cfg.look;
    if l.old_files || !l.tiles || l.glass == smooth_core::config::Glass::Solid {
        return false;
    }
    ui.p.fill(r, radius, ui.c.text.alpha(winrust_common::ice::white_by(l.tile_white, fill)));
    ui.p.ice(r, radius, much * winrust_common::ice::strength(l.gloss, 3.5) * if ui.st.pal.dark { 1.0 } else { 0.8 });
    true
}
fn button(ui: &mut Ui, r: Rect, label: &str, kind: Kind, act: Act) {
    let (fill, much) = if kind == Kind::Primary { (0.1, 0.75) } else { (0.055, 0.5) };
    let q = r.h / 2.0;
    if tile(ui, r, q, fill, much) {
        ui.center(label, r.inset(8.0, 0.0), 13.0, 600, ui.c.text);
        ui.spot(r, label, q, act);
    } else {
        ui.button(r, None, label, kind, act);
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    ui.text(tr("Run"), a.cut_top(HEAD).inset(4.0, 0.0).offset(0.0, -3.0), 14.0, 600, c.text);
    let field = a.cut_top(FIELD);
    let mut line = field;
    let more = if st.ran.is_empty() { None } else { Some(line.cut_right(FIELD + 2.0)) };
    ui.field(line, Field::Run, tr("Program, folder, file or address"), Some(g::PROMPT), 13.5);
    tile(ui, line, 14.0, 0.0, 0.4);
    if let Some(r) = more {
        let r = r.center(34.0, 34.0);
        let label = tr("Recent");
        ui.icon_button(r, if st.ran_open { g::UP } else { g::DOWN }, label, Act::RunList).tip = Some(label.into());
    }
    if st.ran_open {
        a.cut_top(8.0);
        let typed = st.draft(Field::Run);
        // The chosen one stays in sight.
        let at = st.ran.iter().position(|l| l == typed);
        let first = at.map_or(0, |i| (i + 1).saturating_sub(MOST));
        for (i, l) in st.ran.iter().enumerate().skip(first).take(MOST) {
            let r = a.cut_top(ROW);
            if at == Some(i) {
                ui.p.fill(r.inset(0.0, 1.0), 10.0, c.accent.alpha(0.22));
            }
            ui.spot(r.inset(0.0, 1.0), l, 10.0, Act::RunLine(l.clone(), false));
            let mut inner = r.inset(12.0, 0.0);
            ui.p.icon_mid(g::CLOCK, inner.cut_left(16.0), 12.5, c.faint);
            inner.cut_left(10.0);
            ui.text(l, inner, 13.0, 400, c.text);
        }
    }
    a.cut_top(12.0);
    let mut foot = a.cut_top(BUTTON);
    let typed = st.draft(Field::Run).trim().to_string();
    let w = ui.p.measure(tr("Open"), 13.0, 600) + 40.0;
    button(ui, foot.cut_right(w), tr("Open"), Kind::Primary, Act::RunLine(typed.clone(), false));
    foot.cut_right(8.0);
    let w = ui.p.measure(tr("Browse…"), 13.0, 600) + 36.0;
    button(ui, foot.cut_right(w), tr("Browse…"), Kind::Normal, Act::RunBrowse);
    let label = tr("Run as administrator");
    ui.icon_button(foot.cut_left(BUTTON), g::SHIELD, label, Act::RunLine(typed, true)).tip = Some(label.into());
}
