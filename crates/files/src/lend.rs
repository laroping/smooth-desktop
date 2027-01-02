//! What the other windows of the program have from the file manager, next to its menus: its questions, its tips, and how a
//! window is shown without a flash.
use crate::*;
pub use ui::show_painted;

/// How many pixels there are to an inch where the window is. Call it at the start, and when that changes.
pub fn scale(dpi: u32) { ui::set_dpi(dpi); }

/// The ground of the lists of files, which is the one of a text, too.
pub fn list_ground() -> u32 { ui::listbg() }

/// A question over `h`: which of the buttons it was, and `None` when it was closed. The first one has the accent colour.
pub fn ask(h: HWND, title: &str, heading: &str, lines: &[String], buttons: &[&str]) -> Option<usize> {
    ask_box::show_as(h, &ask_box::Ask { title, heading, lines, check: None, buttons, first: 0 }, true).0
}

/// A tip under `r`, a box in the client area of `h`. Without a text it goes.
pub fn tip(h: HWND, text: &str, r: RECT) {
    unsafe { if text.is_empty() { ui::hide_tip(h) } else { ui::tip_at(h, text.to_owned(), r) } }
}
