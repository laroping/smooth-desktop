//! Where a window was and how large, for the next time it opens: a line for each, in a small file beside the other settings.
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Maximized or not, and the place it has when it is not: left, top, right, bottom.
pub type Place = (bool, [i32; 4]);

fn file(name: &str) -> Option<PathBuf> {
    let dir = crate::home::dir().cloned().or_else(|| crate::home::roaming().map(|r| PathBuf::from(r).join("WinRust")))?;
    Some(dir.join(format!("{name}-window.txt")))
}
fn parse(s: &str) -> Option<Place> {
    let n: Vec<i32> = s.split_whitespace().map(str::parse).collect::<Result<_, _>>().ok()?;
    let [max, l, t, r, b] = n[..] else { return None };
    (r.checked_sub(l)? >= 200 && b.checked_sub(t)? >= 150 && [l, t, r, b].iter().all(|v| v.abs() < 100_000)).then_some((max != 0, [l, t, r, b]))
}
pub fn load(name: &str) -> Option<Place> {
    parse(&std::fs::read_to_string(file(name)?).ok()?)
}
/// Call it when somebody has moved or sized the window, and when it closes.
pub fn keep(h: HWND, name: &str) {
    if let (Some((max, [l, t, r, b])), Some(f)) = (place_of(h), file(name)) {
        let _ = f.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(f, format!("{} {l} {t} {r} {b}", max as u8));
    }
}
pub fn place_of(h: HWND) -> Option<Place> {
    unsafe {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..std::mem::zeroed() };
        if GetWindowPlacement(h, &mut p) == 0 { return None; }
        let r = p.rcNormalPosition;
        // as an icon it remembers what it was before
        let max = p.showCmd == SW_SHOWMAXIMIZED as u32 || p.showCmd == SW_SHOWMINIMIZED as u32 && p.flags & WPF_RESTORETOMAXIMIZED != 0;
        Some((max, [r.left, r.top, r.right, r.bottom]))
    }
}
/// Shows the window where it was. Windows brings it back onto a screen if that one is gone. `beside`: another one lies there, and this
/// one goes so much further down and to the right.
pub fn show(h: HWND, place: Option<Place>, beside: i32) {
    unsafe {
        let Some((max, [l, t, r, b])) = place else {
            ShowWindow(h, SW_SHOWNORMAL);
            return;
        };
        let p = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            flags: 0,
            showCmd: if max { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL } as u32,
            ptMinPosition: POINT { x: -1, y: -1 },
            ptMaxPosition: POINT { x: -1, y: -1 },
            rcNormalPosition: RECT { left: l + beside, top: t + beside, right: r + beside, bottom: b + beside },
        };
        SetWindowPlacement(h, &p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_place_is_read_and_junk_is_not() {
        assert_eq!(parse("1 -900 20 300 700"), Some((true, [-900, 20, 300, 700])));
        for junk in ["", "1 2 3", "0 0 0 20 20", "0 0 0 x 900", "0 -2147483648 0 2147483647 900"] { assert_eq!(parse(junk), None, "{junk}"); }
    }
}
