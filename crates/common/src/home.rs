//! Where the parts of a larger program keep what they remember: one folder of that program instead of several of their own.
use std::{ffi::OsString, path::PathBuf, sync::OnceLock};

static DIR: OnceLock<PathBuf> = OnceLock::new();

/// Call it first. Without it everything stays where the separate programs have it.
pub fn set(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    let _ = DIR.set(dir);
}

pub fn dir() -> Option<&'static PathBuf> {
    DIR.get()
}

/// How the larger program looks and what it speaks. Taken where the user has chosen nothing here.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub light: bool,
    /// 0x00BBGGRR
    pub accent: u32,
    pub lang: crate::Lang,
    /// Whether the bars of the file manager and the terminal let what is behind them through, in the colours of the bar.
    pub clear: bool,
    /// Is there glass at all, and how dark is it?
    pub glass: bool,
    pub tint: f32,
    /// 0: what is behind the glass is as sharp as it is, 1: a smooth blur, 2: the one of Windows with its grain.
    pub blur: u8,
    /// How strong the smooth one is: 0 to 1, in the middle as Windows has it.
    pub strength: f32,
    /// How much a list covers the glass, and how strong the gloss of its tiles is: 0 to 1, usually in the middle.
    pub cover: f32,
    pub gloss: f32,
    /// How white its tiles of ice are, 0 to 1, as they were meant in the middle.
    pub white: f32,
    /// How white the glass is, as if there were frost on it: 0 to 1, usually none.
    pub frost: f32,
    /// Are there tiles of ice on the glass?
    pub tiles: bool,
    /// How round corners are there, 0 to 1. Those of the windows themselves stay as they are.
    pub corners: f32,
    /// Letters typed in a folder leave only the names with them. Otherwise they go to the next name that begins with them.
    pub typing_filters: bool,
    /// The menu of the desktop begins with how things look, and not with what can be made.
    pub view_first: bool,
    /// The app of the graphics card is in there.
    pub graphics: bool,
    /// How much larger than usual the space bar shows a video or a file, from 1.
    pub preview: f32,
    /// The terminal in here opens where one of Windows was meant.
    pub terminal: bool,
    /// New windows fly out of the bar there.
    pub flies: bool,
    /// Text files for which Windows would start its Notepad open in ours.
    pub notepad: bool,
}
static ASK: OnceLock<fn() -> Look> = OnceLock::new();
static LOOK: std::sync::Mutex<Option<Look>> = std::sync::Mutex::new(None);

/// `ask` is called again on every `style::msg()`.
pub fn set_look(ask: fn() -> Look) {
    let _ = ASK.set(ask);
    refresh_look();
}

pub fn look() -> Option<Look> {
    *LOOK.lock().unwrap()
}

/// Corners of `radius` on a box of that size, as round as those of the bar. A circle stays one, and so does what is as thin as a
/// switch, a line or a dot. All in pixels; `scale` is how many of them there are to one at 100 %.
pub fn rounded(w: f32, h: f32, radius: f32, scale: f32) -> f32 {
    rounded_by(look().map_or(1.0, |l| l.corners), w, h, radius, scale)
}
fn rounded_by(part: f32, w: f32, h: f32, radius: f32, scale: f32) -> f32 {
    let least = w.min(h);
    let whole = radius * 2.0 >= least - 0.5;
    if part >= 1.0 || least <= 12.0 * scale || whole && (least <= 26.0 * scale || (w - h).abs() < 1.0) {
        radius
    } else {
        radius.min(least / 2.0) * part.max(0.0)
    }
}
#[cfg(test)]
mod tests {
    use super::rounded_by;
    #[test]
    fn corners_follow_those_of_the_bar() {
        assert_eq!(rounded_by(1.0, 200.0, 30.0, 99.0, 1.0), 99.0, "nothing changes unless it was chosen");
        assert_eq!((rounded_by(0.5, 200.0, 30.0, 9.0, 1.0), rounded_by(0.0, 200.0, 30.0, 9.0, 1.0)), (4.5, 0.0));
        assert_eq!(rounded_by(0.5, 200.0, 30.0, 99.0, 1.0), 7.5);
        // a dot, a scrollbar, a switch and a round button
        for (w, h) in [(8.0, 8.0), (4.0, 300.0), (40.0, 24.0), (36.0, 36.0)] {
            assert_eq!(rounded_by(0.0, w, h, 18.0, 1.0), 18.0, "{w} x {h}");
        }
        assert_eq!(rounded_by(0.0, 80.0, 48.0, 24.0, 2.0), 24.0, "the same switch on a screen with 200 %");
    }
}

pub(crate) fn refresh_look() {
    if let Some(ask) = ASK.get() {
        let now = ask();
        *LOOK.lock().unwrap() = Some(now);
    }
}

/// In place of %APPDATA%.
pub fn roaming() -> Option<OsString> {
    dir().map(|d| d.clone().into_os_string()).or_else(|| std::env::var_os("APPDATA"))
}

/// In place of %LOCALAPPDATA%.
pub fn local() -> Option<OsString> {
    dir().map(|d| d.clone().into_os_string()).or_else(|| std::env::var_os("LOCALAPPDATA"))
}

/// In place of %ProgramData%.
pub fn shared() -> PathBuf {
    dir().cloned().unwrap_or_else(|| crate::launch::program_data_dir().into())
}
