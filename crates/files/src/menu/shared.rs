//! The same menu for the other windows of the program: the Task Manager.
use super::*;

pub enum Row<'a> {
    Item { id: usize, glyph: &'static str, label: &'a str, checked: bool, off: bool },
    Sep,
    Sub(&'static str, &'a str, Vec<Row<'a>>),
}

unsafe fn build(rows: &[Row]) -> HMENU {
    let m = CreatePopupMenu();
    let bare = !rows.iter().any(|r| matches!(r, Row::Item { glyph, .. } | Row::Sub(glyph, ..) if !glyph.is_empty()));
    for r in rows {
        let sub = if let Row::Sub(.., inner) = r { build(inner) } else { ptr::null_mut() };
        BARE.set(bare);
        match r {
            Row::Item { id, glyph, label, checked, off } => insert_as(m, *id, label, glyph, *checked, false, sub, *off),
            Row::Sep => sep(m),
            Row::Sub(glyph, label, _) => submenu(m, glyph, label, sub),
        }
        BARE.set(false);
    }
    m
}

/// Shows it at a point of the screen, or right under a button, along its right edge. Returns the picked id, 0 for none.
pub fn show(h: HWND, rows: &[Row], at: POINT, button: Option<RECT>) -> i32 {
    unsafe {
        let m = build(rows);
        if button.is_some() { under(button.map(|b| (b, true)), || track(h, m)) } else { track_at(h, m, Some(at)) }
    }
}

/// Right under a button, along its left edge: a menu of a menu row.
pub fn drop(h: HWND, rows: &[Row], button: RECT) -> i32 {
    unsafe { let m = build(rows); under(Some((button, false)), || track(h, m)) }
}

/// For a menu that is shown in another way: `track` returns the picked id.
pub fn picked(track: impl FnOnce() -> i32) -> i32 { unsafe { ghost::picked(track) } }

/// For WM_MEASUREITEM and WM_DRAWITEM of the window that shows it.
pub fn message(h: HWND, m: u32, lp: LPARAM) -> bool { unsafe { super::message(h, m, lp) } }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_for_icons_only_where_there_are_any() {
        unsafe {
            let item = |glyph, label| Row::Item { id: 1, glyph, label, checked: false, off: false };
            let m = build(&[item("\u{E711}", "End task"), Row::Sub("\u{E9D9}", "Priority", vec![item("", "End task")])]);
            let width = |m: HMENU, pos| {
                let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_DATA, ..Default::default() };
                GetMenuItemInfoW(m, pos, 1, &mut mi);
                let mut e: MEASUREITEMSTRUCT = std::mem::zeroed();
                (e.CtlType, e.itemData) = (ODT_MENU, mi.dwItemData);
                assert!(message(ptr::null_mut(), WM_MEASUREITEM, &mut e as *mut _ as LPARAM));
                e.itemWidth
            };
            assert!(width(GetSubMenu(m, 1), 0) < width(m, 0));
            assert!(!BARE.get());
            DestroyMenu(m);
            ITEMS.with_borrow_mut(Vec::clear);
        }
    }
}
