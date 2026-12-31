//! Pictures that come with Smooth Desktop, to choose from in Appearance.
use smooth_platform::image::Pixels;
use smooth_platform::util::data_dir;
use std::path::PathBuf;

pub struct Wallpaper {
    /// What it is called in Settings.
    pub name: &'static str,
    /// The name of the file where Windows keeps it.
    pub file: &'static str,
    /// The picture on the desktop: 3840 x 2160, JPEG.
    pub full: &'static [u8],
    /// A small copy for the list in Settings.
    pub thumb: &'static [u8],
}

macro_rules! picture {
    ($name:literal, $file:literal) => {
        Wallpaper {
            name: $name,
            file: $file,
            full: include_bytes!(concat!("../assets/wallpapers/", $file)),
            thumb: include_bytes!(concat!("../assets/wallpapers/thumbs/", $file)),
        }
    };
}

pub const ALL: [Wallpaper; 6] = [
    picture!("Violet", "violet.jpg"),
    picture!("Rose", "rose.jpg"),
    picture!("Ember", "ember.jpg"),
    picture!("Dusk", "dusk.jpg"),
    picture!("Ocean", "ocean.jpg"),
    picture!("Jade", "jade.jpg"),
];

/// Where a picture is kept once it is used: %LOCALAPPDATA%\Smooth Desktop\wallpapers.
pub fn path(i: usize) -> Option<PathBuf> {
    Some(data_dir().join("wallpapers").join(ALL.get(i)?.file))
}

/// Writes the picture to its place if it is not there yet, and returns the file to give Windows.
pub fn place(i: usize) -> Option<PathBuf> {
    let w = ALL.get(i)?;
    let p = path(i)?;
    let same = std::fs::metadata(&p).is_ok_and(|m| m.len() == w.full.len() as u64);
    if !same {
        std::fs::create_dir_all(p.parent()?).ok()?;
        // A part file goes first, so Windows never sees half a picture.
        let part = p.with_extension("part");
        std::fs::write(&part, w.full).ok()?;
        std::fs::rename(&part, &p).ok()?;
    }
    Some(p)
}

/// The small picture for the list in Settings.
pub fn thumb(i: usize) -> Option<Pixels> {
    smooth_platform::image::decode(ALL.get(i)?.thumb, 0).ok()
}

/// The built-in picture Windows shows, if the desktop uses one of them.
pub fn showing(file: &str) -> Option<usize> {
    (0..ALL.len()).find(|i| path(*i).is_some_and(|p| p.to_string_lossy().eq_ignore_ascii_case(file)))
}
