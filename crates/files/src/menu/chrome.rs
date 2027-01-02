//! Custom chrome trim for rust-explorer's native popup menus.
//!
//! Windows draws its popup frame inside the `#32768` window. On current Windows 11 dark menus that leaves a light rim
//! of three pixels on every side; DWM border attributes are ignored there. Clip the rim with a rounded window region,
//! and reserve the clipped amount as invisible ownerdraw spacer rows at both ends so the visible menu keeps its full
//! original height, padding and row geometry. Only hooks in upstream `menu.rs` call into this module.

use super::*;

/// Pixels trimmed from every side of a popup. Two DIP covers thicker frames at high DPI; never fewer than the three
/// physical pixels measured on Windows 11 26H2 at 200%.
pub(super) fn frame_inset() -> i32 { sc(2).max(3) }

/// Recognises the invisible spacer rows created here. Original `Entry` has no custom padding flag: an empty, disabled,
/// glyph-less owner-draw row that is not a separator, submenu or Shell conversion is ours. No user-visible row matches.
pub(super) fn is_pad(e: &Entry) -> bool {
    e.off && !e.sep && !e.sub && !e.shell && e.glyph.is_empty() && e.msaa_len == 0 && e.bitmap.is_null() && e.label.as_slice() == [0]
}

/// Height of one spacer row reported to the native menu layout through `WM_MEASUREITEM`: what the region cuts off, and as
/// much room as the rows have at their sides. So the round corners never reach into a row; Windows fades the picked one out
/// from a copy of it, in which whatever was cut off is white.
pub(super) fn pad_height() -> u32 { (frame_inset() - RIM + sc(draw::PAD)) as u32 }
/// What Windows itself leaves free round the rows, at any scaling.
const RIM: i32 = 3;

unsafe fn insert_pad(m: HMENU, pos: u32) {
    let mut e = Box::new(Entry {
        msaa_sig: 0xAA0D_F00D, msaa_len: 0, msaa_text: ptr::null(), label: vec![0u16; 1],
        glyph: "", checked: false, shell: false, default: false, bitmap: ptr::null_mut(), icon: None, width: None, checkmarks: [ptr::null_mut(); 2],
        sep: false, sub: false, off: true, bare: false,
    });
    e.msaa_text = e.label.as_ptr();
    let mut mi: MENUITEMINFOW = std::mem::zeroed();
    mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
    mi.fMask = MIIM_FTYPE | MIIM_ID | MIIM_DATA | MIIM_STATE;
    mi.fType = MFT_OWNERDRAW;
    mi.fState = MFS_DISABLED;
    mi.wID = 0;
    mi.dwItemData = &*e as *const Entry as usize;
    InsertMenuItemW(m, pos, 1, &mi);
    ITEMS.with_borrow_mut(|v| v.push(e));
}

/// Wraps every popup (and each of its existing submenus) in a clipped-away spacer row at top and bottom. The system
/// draws its frame inside the window rect; enlarging the menu by the pixels the region cuts leaves the full original
/// height and rows visible. Idempotent: a menu is padded only once.
unsafe fn pad_menu(m: HMENU) {
    if m.is_null() { return; }
    let count = GetMenuItemCount(m);
    if count < 0 { return; }
    for pos in 0..count as u32 {
        let sub = GetSubMenu(m, pos as i32);
        if !sub.is_null() { pad_menu(sub); }
    }
    if count > 0 {
        let mut mi: MENUITEMINFOW = std::mem::zeroed();
        mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
        mi.fMask = MIIM_DATA;
        if GetMenuItemInfoW(m, 0, 1, &mut mi) != 0 && ours(ODT_MENU, mi.dwItemData).is_some_and(is_pad) { return; }
    }
    no_icons(m, count);
    insert_pad(m, 0);
    insert_pad(m, GetMenuItemCount(m).max(0) as u32);
}

/// Where no row of a menu has an icon no room is kept for one: the words begin at its left edge.
unsafe fn no_icons(m: HMENU, count: i32) {
    let mut rows = vec![];
    for pos in 0..count as u32 {
        let mut mi: MENUITEMINFOW = std::mem::zeroed();
        mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
        mi.fMask = MIIM_DATA;
        if GetMenuItemInfoW(m, pos, 1, &mut mi) == 0 { return; }
        let Some(e) = ours(ODT_MENU, mi.dwItemData) else { return };
        // those of other programs get theirs late, or paint them themselves
        if e.shell || !e.glyph.is_empty() || !e.bitmap.is_null() || e.icon.is_some() || e.checkmarks.iter().any(|c| !c.is_null()) { return; }
        rows.push(mi.dwItemData);
    }
    ITEMS.with_borrow_mut(|v| for e in v.iter_mut() { if rows.contains(&(&**e as *const Entry as usize)) { e.bare = true; } });
}

/// Called before a menu is shown: reserves the pixels `trim` removes. Works for our own and themed Shell menus.
pub(super) unsafe fn prepare(m: HMENU) { halo::no_system_shadow(); pad_menu(m); }

/// The ground lets through what is behind it, blurred, as that of the windows does.
pub(super) fn glassy() -> bool { winrust_common::home::look().is_some_and(|l| l.clear) }
/// With glass the corners go round those of the highlight: as much further out as there is room beside it.
pub(super) fn radius() -> i32 { 
    let r = if winrust_common::style::style().square() { 0 } else if glassy() { draw::hover_r() + sc(draw::PAD) } else { sc(7) };
    (r as f32 * winrust_common::home::look().map_or(1.0, |l| l.corners)).round() as i32
}

/// The colour of the glass, and how much of it lies over the blur, of 255. Nothing else is painted on its ground, so the
/// pieces at the corners are the same glass.
pub(super) fn tint() -> u32 { winrust_common::style::mix(pal().bg, pal().text, 0.07) }
pub(super) const DENSE: u8 = 140;

/// Called after a popup has its final window size: trims the native light frame and rounds its corners.
pub(super) unsafe fn trim(hwnd: HWND, w: i32, h: i32) {
    let (inset, r) = (frame_inset(), radius());
    let whole = if glassy() { h } else { sc(draw::PAD) }; // the rows lie inside of such corners anyway
    SetWindowRgn(hwnd, halo::region(w, h, inset, r, whole), TRUE); // the window owns the region from here on
    // what of its client area is cut off with the frame
    let (mut at, mut out) = (POINT::default(), RECT::default());
    ClientToScreen(hwnd, &mut at);
    GetWindowRect(hwnd, &mut out);
    CUT.set((inset - (at.x - out.left), inset - (at.y - out.top)));
    glaze(hwnd);
}
thread_local!(static CUT: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((0, 0)) });
/// Is it the glass of Windows with its grain, which has the colour in it? The plain blur has none: there the rows paint it.
fn grainy() -> bool { winrust_common::home::look().is_some_and(|l| l.blur >= 2) }
/// The same glass as the windows have.
pub(super) unsafe fn glaze(hwnd: HWND) {
    if !glassy() || grainy() {
        winrust_common::style::set_glass(hwnd, tint(), glassy().then_some(winrust_common::frost::tinted(DENSE)));
    } else {
        winrust_common::frost::blur(hwnd, 2 + u32::from(winrust_common::home::look().map_or(1, |l| l.blur)));
    }
}
/// How much of its ground a menu of glass keeps, of 255.
pub(super) fn kept() -> u32 { if grainy() { 0 } else { winrust_common::frost::tinted(DENSE).into() } }
/// The same, 0 to 1, whichever glass it is.
pub(super) fn dense() -> f32 { f32::from(winrust_common::frost::tinted(DENSE)) / 255.0 }
pub(super) const GLOSS: f32 = 0.8;
/// The light along the edge of the whole menu, as far as it lies in the row that is painted.
pub(super) unsafe fn gloss(m: HMENU, wide: i32, dc: HDC) {
    let h = draw::window_of(m);
    if grainy() || h.is_null() { return; }
    let mut all = RECT::default();
    GetClientRect(h, &mut all);
    let (x, y) = CUT.get();
    let r = RECT { left: x, top: y, right: wide - x, bottom: all.bottom - y };
    winrust_common::ice::shine(dc, r, 2 * radius(), GLOSS, crate::ui::SCALE.get());
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipped_pixel_padding_wraps_each_menu_and_submenu_once() {
        unsafe {
            crate::ui::set_dpi(192);
            let m = CreatePopupMenu();
            let sub = CreatePopupMenu();
            item(m, 7, "", "Paste", false);
            sep(m);
            item(m, 8, "", "Refresh", false);
            submenu(m, "", "More", sub);
            item(sub, 9, "", "Icons", false);
            sep(sub);
            item(sub, 10, "", "List", false);
            pad_menu(m);
            assert!(ITEMS.with_borrow(|v| v.iter().filter(|e| !is_pad(e)).all(|e| e.bare)), "no icon in them, and no room for one");
            pad_menu(m); // tracking must not stack a second pair of spacers
            assert_eq!(GetMenuItemCount(m), 6);
            assert_eq!(GetMenuItemCount(sub), 5);
            for menu in [m, sub] {
                for pos in [0, GetMenuItemCount(menu) - 1] {
                    let mut mi: MENUITEMINFOW = std::mem::zeroed();
                    mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
                    mi.fMask = MIIM_FTYPE | MIIM_STATE | MIIM_DATA;
                    assert_ne!(GetMenuItemInfoW(menu, pos as u32, 1, &mut mi), 0);
                    assert_eq!(mi.fType, MFT_OWNERDRAW);
                    assert_ne!(mi.fState & MFS_DISABLED, 0);
                    let e = ours(ODT_MENU, mi.dwItemData).unwrap();
                    assert!(is_pad(e) && e.off && !e.sep);
                    let mut measure: MEASUREITEMSTRUCT = std::mem::zeroed();
                    measure.CtlType = ODT_MENU;
                    measure.itemData = mi.dwItemData;
                    assert!(message(ptr::null_mut(), WM_MEASUREITEM, &mut measure as *mut _ as LPARAM));
                    assert_eq!(measure.itemHeight, pad_height());
                }
            }
            // real rows and commands keep their order and IDs behind the leading spacer
            assert_eq!(GetMenuItemID(m, 1), 7);
            assert_eq!(GetMenuItemID(m, 3), 8);
            assert_eq!(GetSubMenu(m, 4), sub);
            assert_eq!(GetMenuItemID(sub, 1), 9);
            assert_eq!(GetMenuItemID(sub, 3), 10);
            DestroyMenu(m);
            ITEMS.with_borrow_mut(Vec::clear);
        }
    }
}
