//! Follow Windows with a pair of saved looks or built-in styles.
use super::{Style, Theme, mix, rgb, themes};
use smooth_shapes::color::{Color, Palette, rgb as hex};
use std::{
    io,
    sync::{LazyLock, Mutex},
};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowsLooks {
    pub light: String,
    pub dark: String,
}

impl WindowsLooks {
    /// Saved look names cannot contain tabs (the delimiter in themes.txt).
    pub fn builtin_key(style: Style) -> String {
        format!("\t{}", style.name())
    }

    pub fn builtin_style(key: &str) -> Option<Style> {
        let id = key.strip_prefix('\t')?;
        super::ALL.iter().copied().find(|s| s.name() == id)
    }

    fn parse(text: &str) -> Self {
        let mut result = Self::default();
        for (key, name) in text.lines().filter_map(|line| line.split_once('=')) {
            match key {
                "light" => result.light = name.into(),
                "dark" => result.dark = name.into(),
                _ => {}
            }
        }
        result
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    pub style: Style,
    pub colors: [u32; 7],
    pub opacity: u8,
}

impl From<&Theme> for Look {
    fn from(value: &Theme) -> Self {
        Self { style: value.style, colors: value.colors, opacity: value.opacity }
    }
}

#[derive(Default)]
struct Selection {
    pair: Option<[Look; 2]>,
    light: bool,
}

impl Selection {
    fn read() -> Self {
        let pair = if std::env::var_os("WINRUST_STYLE").is_some() {
            None // a process's existing preview override takes priority
        } else {
            let names = windows_looks();
            if let Some(l) = host(&names) { return Self { light: l.light, pair: Some([(Style::Win11Light, false), (Style::Normal, true)].map(|(style, dark)| Look { style, colors: host_colors(dark, l), opacity: 100 })) }; }
            if names.light.is_empty() || names.dark.is_empty() { None } else { find_pair(&names, &themes()) }
        };
        Self { light: pair.is_some() && windows_is_light(), pair }
    }

    fn active(&self) -> Option<Look> {
        self.pair.map(|pair| pair[usize::from(!self.light)])
    }
}

static STATE: LazyLock<Mutex<Selection>> = LazyLock::new(|| Mutex::new(Selection::read()));

pub fn windows_looks() -> WindowsLooks {
    let text = super::read_file("windows-looks.txt").unwrap_or_default();
    WindowsLooks::parse(&text)
}

/// The look of the larger program, as long as no other was picked here.
fn host(names: &WindowsLooks) -> Option<crate::home::Look> {
    let picked = !names.light.is_empty() && !names.dark.is_empty() || super::read_file("style.txt").is_some();
    crate::home::look().filter(|_| !picked)
}

/// The colours of its windows, in the order of `Pal`: ground, line, hover, active, accent, text, dim. Mostly only the accent is
/// its own. See-through windows take the palette of the bar, laid over its opaque ground, but the one it would have for ice: glass has
/// no colour, only what is behind it. The accent stays with the signs.
fn host_colors(dark: bool, l: crate::home::Look) -> [u32; 7] {
    if !l.clear {
        let mut colors = [u32::MAX; 7];
        colors[4] = l.accent;
        return colors;
    }
    let [r, g, b, _] = l.accent.to_le_bytes().map(u32::from);
    const ICE: u32 = 0x86_90_9C;
    let (p, own) = (Palette::new(dark, hex(ICE), l.tint), Palette::new(dark, hex(r << 16 | g << 8 | b), l.tint));
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let flat = |c: Color| rgb(byte(c.r), byte(c.g), byte(c.b));
    let bg = flat(p.solid);
    let over = |c: Color| mix(bg, flat(c), c.a);
    let accent = flat(own.accent);
    let active = mix(over(if dark { p.raised } else { p.well }), flat(p.text), if dark { 0.10 } else { 0.06 });
    // Grey on glass is soon as bright as what is behind it: there what matters less is not that much darker.
    let dim = if dark { mix(over(p.dim), flat(p.text), 0.3) } else { over(p.dim) };
    [bg, over(p.line), over(p.track), active, accent, flat(p.text), dim]
}

fn find_pair(names: &WindowsLooks, themes: &[Theme]) -> Option<[Look; 2]> {
    let find = |name: &str| match WindowsLooks::builtin_style(name) {
        Some(style) => Some(Look { style, colors: [u32::MAX; 7], opacity: 100 }),
        None => themes.iter().find(|t| t.name == name).map(Look::from),
    };
    Some([find(names.light.as_str())?, find(names.dark.as_str())?])
}

pub(super) fn windows_is_light() -> bool {
    crate::reg::get_dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme").unwrap_or(1) != 0
}

pub(super) fn active() -> Option<Look> {
    STATE.lock().unwrap().active()
}

pub fn following_windows() -> bool {
    active().is_some()
}

pub(super) fn reload() -> bool {
    let next = Selection::read();
    let mut state = STATE.lock().unwrap();
    let changed = state.active() != next.active();
    *state = next;
    changed
}

/// Update the effective look on a Windows appearance notification: whether this program looks different now. No settings are written.
pub fn refresh_windows_look() -> bool {
    let shared = refresh_shared();
    super::own::refresh().unwrap_or(shared)
}

fn refresh_shared() -> bool {
    let mut state = STATE.lock().unwrap();
    let before = state.active();
    if before.is_none() { return false; }
    crate::home::refresh_look();
    state.light = host(&windows_looks()).map_or_else(windows_is_light, |l| l.light);
    state.active() != before
}

fn save(names: &WindowsLooks) -> io::Result<()> {
    super::write_file("windows-looks.txt", &format!("light={}\ndark={}\n", names.light, names.dark))
}

pub fn set_windows_looks(names: &WindowsLooks) -> io::Result<()> {
    save(names)?;
    reload();
    super::broadcast();
    Ok(())
}

pub(super) fn clear() {
    if windows_looks() != WindowsLooks::default() {
        let _ = save(&WindowsLooks::default());
    }
    *STATE.lock().unwrap() = Selection::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_see_through_windows_take_the_tint_of_the_bar() {
        let mut l = crate::home::Look { notepad: false, terminal: false, blur: 1, strength: 0.5, cover: 0.5, gloss: 0.5, frost: 0.0, white: 0.5, tiles: true, light: false, accent: rgb(160, 130, 240), lang: crate::Lang::En, clear: false, glass: true, tint: 0.62, corners: 1.0, typing_filters: false, view_first: false, graphics: false, preview: 1.0, flies: false };
        assert_eq!(host_colors(true, l).map(|c| c == u32::MAX), [true, true, true, true, false, true, true]);
        l.clear = true;
        for dark in [true, false] {
            let [bg, _, hover, active, _, text, _] = host_colors(dark, l);
            assert!((bg >> 16 & 255) > (bg >> 8 & 255), "cool as ice");
            assert_eq!(host_colors(dark, crate::home::Look { accent: rgb(240, 90, 40), ..l })[0], bg, "whatever the accent is");
            assert!(bg != hover && hover != active && bg != text);
        }
    }

    #[test]
    fn builtins_need_no_saved_looks_and_can_pair_with_one() {
        let day = WindowsLooks::builtin_key(Style::Win11Light);
        let night = WindowsLooks::builtin_key(Style::Win11Dark);
        let names = WindowsLooks::parse(&format!("light={day}\ndark={night}\n"));
        let pair = find_pair(&names, &[]).unwrap();
        assert!(pair[0].style == Style::Win11Light && pair[1].style == Style::Win11Dark);
        let saved = Theme { name: "night".into(), style: Style::Road, colors: [42; 7], opacity: 74 };
        let mixed = WindowsLooks { dark: saved.name.clone(), ..names };
        let pair = find_pair(&mixed, &[saved]).unwrap();
        assert_eq!(pair[1].opacity, 74);
        assert_eq!(pair[0].colors, [u32::MAX; 7]);
    }

    #[test]
    fn switches_between_named_looks_and_requires_both_to_exist() {
        let themes = [
            Theme { name: "Day = ivory".into(), style: Style::Road, colors: [1; 7], opacity: 100 },
            Theme { name: "Night = ink".into(), style: Style::Dock, colors: [2; 7], opacity: 85 },
        ];
        let names = WindowsLooks::parse("light=Day = ivory\r\ndark=Night = ink\r\n");
        let pair = find_pair(&names, &themes).unwrap();
        assert_eq!(Selection { pair: Some(pair), light: true }.active().unwrap().colors, [1; 7]);
        assert_eq!(Selection { pair: Some(pair), light: false }.active().unwrap().opacity, 85);
        assert!(find_pair(&names, &themes[..1]).is_none());
        assert!(find_pair(&WindowsLooks::default(), &themes).is_none());
    }
}
