//! What is the same the next time: where the window was, whether long lines are wrapped, and the zoom. In a small file of its own.
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Kept {
    /// Maximized or not, and the place it has when it is not: left, top, right, bottom.
    pub place: Option<(bool, [i32; 4])>,
    pub wrap: bool,
    pub zoom: i32,
    /// Of the letters, in pixels at 100 %.
    pub size: i32,
}
impl Default for Kept {
    fn default() -> Self {
        Kept { place: None, wrap: true, zoom: 100, size: 15 }
    }
}

fn file() -> Option<PathBuf> {
    winrust_common::home::dir().map(|d| d.join("notepad.txt"))
}
pub fn load() -> Kept {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map_or_else(Kept::default, |s| parse(&s))
}
pub fn save(k: &Kept) {
    if let Some(f) = file() {
        let _ = std::fs::write(f, text(k));
    }
}

fn text(k: &Kept) -> String {
    let place = k.place.map_or(String::new(), |(max, r)| format!("place {} {} {} {} {}\n", max as u8, r[0], r[1], r[2], r[3]));
    format!("{place}wrap {}\nzoom {}\nsize {}\n", k.wrap as u8, k.zoom, k.size)
}
fn parse(s: &str) -> Kept {
    let mut k = Kept::default();
    for line in s.lines() {
        let mut words = line.split_whitespace();
        let name = words.next().unwrap_or_default();
        let n: Vec<i32> = words.filter_map(|w| w.parse().ok()).collect();
        match (name, n.as_slice()) {
            ("place", &[max, l, t, r, b]) if r - l >= 200 && b - t >= 150 && [l, t, r, b].iter().all(|v| v.abs() < 100_000) => k.place = Some((max != 0, [l, t, r, b])),
            ("wrap", &[on]) => k.wrap = on != 0,
            ("zoom", &[z]) if (50..=500).contains(&z) => k.zoom = z,
            ("size", &[s]) if (8..=72).contains(&s) => k.size = s,
            _ => {}
        }
    }
    k
}

pub unsafe fn place_of(h: HWND) -> Option<(bool, [i32; 4])> {
    unsafe {
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..std::mem::zeroed() };
        if GetWindowPlacement(h, &mut p) == 0 {
            return None;
        }
        let r = p.rcNormalPosition;
        // as an icon it remembers what it was before
        let max = p.showCmd == SW_SHOWMAXIMIZED as u32 || p.showCmd == SW_SHOWMINIMIZED as u32 && p.flags & WPF_RESTORETOMAXIMIZED != 0;
        Some((max, [r.left, r.top, r.right, r.bottom]))
    }
}
/// Shows the window where it was. Windows brings it back onto a screen if that one is gone. `beside`: another one lies there.
pub unsafe fn show(h: HWND, place: Option<(bool, [i32; 4])>, beside: i32) {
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
    fn it_comes_back() {
        for k in [Kept::default(), Kept { place: Some((true, [-900, 20, 300, 700])), wrap: false, zoom: 150, size: 20 }] {
            assert_eq!(parse(&text(&k)), k);
        }
    }
    #[test]
    fn nonsense_changes_nothing() {
        for s in ["", "place 1 2 3", "place 0 0 0 10 10\nzoom 7", "zoom\nwrap x\n\u{0}", "place 0 0 0 999999 900"] {
            assert_eq!(parse(s), Kept::default(), "{s:?}");
        }
    }
}
