//! Which keys do what.
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

pub const NEW: usize = 1;
pub const OPEN: usize = 2;
pub const SAVE: usize = 3;
pub const SAVE_AS: usize = 4;
pub const CLOSE: usize = 5;
pub const UNDO: usize = 10;
pub const REDO: usize = 11;
pub const CUT: usize = 12;
pub const COPY: usize = 13;
pub const PASTE: usize = 14;
pub const DELETE: usize = 15;
pub const ALL: usize = 16;
pub const FIND: usize = 20;
pub const REPLACE: usize = 21;
pub const NEXT: usize = 22;
pub const BEFORE: usize = 23;
pub const LINE: usize = 24;
pub const DATE: usize = 25;
pub const WRAP: usize = 30;
pub const LARGER: usize = 31;
pub const SMALLER: usize = 32;
pub const MENU: usize = 33;
pub const BOLD: usize = 35;
pub const ITALIC: usize = 36;
pub const STRUCK: usize = 37;
pub const LINK: usize = 38;
pub const PLAIN: usize = 39;
pub const NEXT_TAB: usize = 40;
pub const TAB_BEFORE: usize = 41;
/// And the digit that was pressed.
pub const TAB: usize = 50;
/// And its place among those to choose from.
pub const ENCODING: usize = 100;
pub const ENDS: usize = 120;
/// And which one it is to be, 0 for none.
pub const HEADING: usize = 130;
pub const BULLETS: usize = 140;
pub const NUMBERS: usize = 141;
/// And how many columns.
pub const TABLE: usize = 150;
/// And how large, in pixels.
pub const SIZE: usize = 200;
/// And how many percent.
pub const ZOOM: usize = 1000;

/// The command behind a key, if it is one of ours.
pub fn command(vk: u16, ctrl: bool, shift: bool, alt: bool) -> Option<usize> {
    Some(match (vk, ctrl, shift, alt) {
        (0x54 | 0x4E, true, false, false) => NEW,
        (0x4F, true, false, false) => OPEN,
        (0x53, true, false, false) => SAVE,
        (0x53, true, true, false) => SAVE_AS,
        (0x57 | VK_F4, true, false, false) => CLOSE,
        (0x5A, true, false, false) => UNDO,
        (0x59, true, false, false) | (0x5A, true, true, false) => REDO,
        (0x58, true, false, false) | (VK_DELETE, false, true, false) => CUT,
        (0x43 | VK_INSERT, true, false, false) => COPY,
        (0x56, true, _, false) | (VK_INSERT, false, true, false) => PASTE,
        (0x41, true, false, false) => ALL,
        (0x46, true, false, false) => FIND,
        (0x48, true, false, false) => REPLACE,
        (VK_F3, false, false, false) => NEXT,
        (VK_F3, false, true, false) => BEFORE,
        (0x47, true, false, false) => LINE,
        (VK_F5, false, false, false) => DATE,
        (0x42, true, false, false) => BOLD,
        (0x49, true, false, false) => ITALIC,
        (0x5A, false, false, true) => WRAP,
        (VK_OEM_PLUS | VK_ADD, true, _, false) => LARGER,
        (VK_OEM_MINUS | VK_SUBTRACT, true, _, false) => SMALLER,
        (0x30 | VK_NUMPAD0, true, false, false) => ZOOM + 100,
        (0x31..=0x39, true, false, false) => TAB + usize::from(vk - 0x30),
        (VK_TAB, true, false, false) => NEXT_TAB,
        (VK_TAB, true, true, false) => TAB_BEFORE,
        (VK_F10, false, false, false) => MENU,
        _ => return None,
    })
}

/// Keys the text field would take for the look of a letter or a line, such as Ctrl+5 or Ctrl+Shift+A: a plain text has none.
pub fn stray(vk: u16, ctrl: bool, shift: bool, alt: bool) -> bool {
    // With AltGr both are down, and a character is typed.
    if ctrl && alt {
        return false;
    }
    let moves = matches!(vk, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_BACK | VK_DELETE);
    let held = matches!(vk, VK_CONTROL | VK_SHIFT | VK_MENU | VK_LCONTROL | VK_RCONTROL | VK_LSHIFT | VK_RSHIFT | VK_PROCESSKEY | VK_PACKET);
    // Alt+X makes a character of a number, and Insert would begin to write over what is there
    ctrl && !moves && !held || alt && vk == 0x58 || vk == VK_INSERT && !ctrl && !shift
}

/// The next step of the zoom, in percent.
pub fn zoom(now: i32, larger: bool) -> i32 {
    const STEPS: [i32; 15] = [50, 60, 70, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];
    if larger {
        STEPS.into_iter().find(|s| *s > now).unwrap_or(500)
    } else {
        STEPS.into_iter().rev().find(|s| *s < now).unwrap_or(50)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_as_everywhere() {
        let c = |vk| command(vk, true, false, false);
        assert_eq!([c(0x54), c(0x4E), c(0x53), c(0x46), c(0x39), c(0x30)], [Some(NEW), Some(NEW), Some(SAVE), Some(FIND), Some(TAB + 9), Some(ZOOM + 100)]);
        assert_eq!((command(0x53, true, true, false), command(0x5A, false, false, true)), (Some(SAVE_AS), Some(WRAP)));
        assert_eq!((command(VK_F3, false, true, false), command(VK_TAB, true, true, false)), (Some(BEFORE), Some(TAB_BEFORE)));
        // AltGr+E is a letter in many languages, and so is every key alone
        assert_eq!((command(0x53, true, false, true), command(0x53, false, false, false)), (None, None));
    }
    #[test]
    fn what_the_text_field_is_not_to_get() {
        for vk in [0x31, 0x45, 0x4C, 0xDE, VK_RETURN, VK_SPACE] {
            assert!(stray(vk, true, false, false), "{vk:x}");
            assert!(!stray(vk, false, false, false) && !stray(vk, true, false, true), "{vk:x}");
        }
        assert!(stray(VK_INSERT, false, false, false) && stray(0x41, true, true, false));
        assert!(!stray(VK_LEFT, true, true, false) && !stray(VK_BACK, true, false, false) && !stray(VK_SHIFT, true, true, false));
    }
    #[test]
    fn zoom_goes_in_steps_and_ends() {
        assert_eq!((zoom(100, true), zoom(100, false), zoom(103, false)), (110, 90, 100));
        assert_eq!((zoom(500, true), zoom(50, false)), (500, 50));
    }
}
