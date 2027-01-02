//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(
    /// Where on the screen the bar is. At the left and the right it stands upright.
    Edge { Bottom, Top, Left, Right }
);
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Never, Covered, Always }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
choice!(
    /// The battery on the bar: the icon of Windows, a ring like the memory and the disk, or a filled one with round corners.
    BatteryLook { Classic, Ring, Rounded }
);
choice!(Glass { Live, Wallpaper, Solid });
choice!(
    /// What the glass of the windows does to what is behind it: nothing, a smooth blur, or the one of Windows with its grain.
    Blur { Smooth, Clear, Frosted }
);
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Springy, Calm });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave, Startpage, Own });
choice!(
    /// Where the quick search appears.
    FindAt { Upper, Middle, Top, Bottom, Left, Right, Pointer }
);
choice!(FindSize { Normal, Small, Large, Larger, Huge });
choice!(FindWidth { Normal, Narrow, Wide });
choice!(
    /// How Start lays out apps.
    StartView { Grid, List, Compact }
);
choice!(StartSize { Normal, Large, Larger });
choice!(
    /// The order of the to-dos.
    TodoSort { Own, Name, Date }
);
choice!(Repeat { Never, Daily, Weekly });
choice!(
    /// Whether the bar lies on one strip of glass from side to side: never, while a window is maximised, or always.
    Backing { Off, Filled, Always }
);
choice!(
    /// Where the bar starts to come in from behind its edge, and where it leaves last. Left and right are the top and the bottom
    /// of an upright one.
    ComesFrom { Auto, Middle, Left, Right, Pointer }
);

impl FindSize {
    pub fn factor(self) -> f32 {
        match self {
            FindSize::Small => 0.85,
            FindSize::Normal => 1.0,
            FindSize::Large => 1.25,
            FindSize::Larger => 1.5,
            FindSize::Huge => 1.8,
        }
    }
}
impl FindWidth {
    pub fn factor(self) -> f32 {
        match self {
            FindWidth::Narrow => 0.8,
            FindWidth::Normal => 1.0,
            FindWidth::Wide => 1.35,
        }
    }
}
impl StartSize {
    pub fn factor(self) -> f32 {
        match self {
            StartSize::Normal => 1.0,
            StartSize::Large => 1.2,
            StartSize::Larger => 1.4,
        }
    }
}

/// Apps that stand together in Start under a name of their own, such as games or work.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StartGroup {
    pub name: String,
    pub apps: Vec<String>,
}

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl ComesFrom {
    /// Not chosen, a bar that hides comes to the pointer, which called it. One that always stays comes out of its middle.
    pub fn for_bar(self, hide: Hide) -> ComesFrom {
        match (self, hide) {
            (ComesFrom::Auto, Hide::Never) => ComesFrom::Middle,
            (ComesFrom::Auto, _) => ComesFrom::Pointer,
            (chosen, _) => chosen,
        }
    }
}

impl SearchCfg {
    /// Where the chosen search engine looks for `q`. In an address of one's own `%s` is what was typed; without it that comes last.
    pub fn web(&self, q: &str) -> String {
        let q = crate::search::encode(q);
        match self.engine {
            Engine::Own if !self.engine_url.is_empty() => if self.engine_url.contains("%s") { self.engine_url.replace("%s", &q) } else { format!("{}{q}", self.engine_url) },
            e => e.base().to_string() + &q,
        }
    }
    pub fn engine_name(&self) -> String {
        match self.engine {
            Engine::Own => Self::site(&self.engine_url).unwrap_or(Engine::Google.name()).to_string(),
            e => e.name().to_string(),
        }
    }
    /// `https://www.example.com/find?q=%s` is `example.com`.
    fn site(url: &str) -> Option<&str> {
        let s = url.split_once("://")?.1.split(['/', '?', ':']).next()?;
        Some(s.strip_prefix("www.").unwrap_or(s)).filter(|s| !s.is_empty())
    }
    /// What was typed as an address of a search engine. Nothing but the web is opened with it.
    pub fn own_engine(typed: &str) -> String {
        let t = typed.trim();
        let low = t.to_ascii_lowercase();
        if t.is_empty() || low.starts_with("https://") || low.starts_with("http://") { t.into() } else if low.contains("://") { String::new() } else { format!("https://{t}") }
    }
}

impl Engine {
    fn base(self) -> &'static str {
        match self {
            Engine::Google | Engine::Own => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
            Engine::Startpage => "https://www.startpage.com/sp/search?query=",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google | Engine::Own => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
            Engine::Startpage => "Startpage",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Gpu,
    /// Another graphics card, where there is more than one.
    Gpu2,
    Disk,
    Network,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
    ShowDesktop,
}

impl Island {
    pub const ALL: &'static [Island] = &[
        Island::Status,
        Island::Pill,
        Island::Apps,
        Island::Memory,
        Island::Cpu,
        Island::Gpu,
        Island::Gpu2,
        Island::Disk,
        Island::Network,
        Island::Github,
        Island::ScreenTime,
        Island::Wallpaper,
        Island::Tray,
        Island::ShowDesktop,
    ];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// `auto`, or the code of one of the languages in `i18n`.
    pub language: String,
    pub name: String,
    /// The picture of the Windows account in Start, where there is one.
    pub account_picture: bool,
    pub size: Size,
    pub replace_taskbar: bool,
    pub win_key: bool,
    pub alt_tab: bool,
    /// The switcher shows only the windows of the screen it is used on.
    pub alt_tab_screen: bool,
    pub media_keys: bool,
    /// The pill shows the brightness when it changes.
    pub brightness: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    /// Three and four fingers on a precision touchpad. Not chosen: only where Windows has no gestures of its own, in Permanent mode.
    pub touchpad_gestures: Option<bool>,
    /// Folders and Win+E open the file manager in here.
    #[serde(alias = "own_apps")]
    pub own_files: bool,
    /// Typing in a folder of our file manager filters it. Otherwise it jumps to a name, as in Windows.
    pub typing_filters: bool,
    /// The menu of the desktop begins with "View" and "Sort by", and not with "New".
    pub desk_view_first: bool,
    /// The app of the graphics card is in the menu of the desktop.
    pub desk_graphics: bool,
    /// How large the space bar shows a video or a file.
    pub preview_size: StartSize,
    /// Ctrl+Shift+Esc and Ctrl+Alt+Del open the task manager in here.
    pub smooth_snip: Option<bool>,
    pub own_tasks: bool,
    /// The terminal in here: among the apps, in the menus, and with Ctrl+Alt+T.
    pub terminal: bool,
    /// It opens where Windows Terminal, PowerShell or the Command Prompt were meant. Not chosen: only in Permanent mode.
    pub replace_terminal: Option<bool>,
    /// The notepad in here: among the apps, in the menus, and for text files in our file manager.
    pub notepad: bool,
    /// It opens where the Notepad of Windows was meant. Not chosen: only in Permanent mode.
    pub replace_notepad: Option<bool>,
    /// Win+R opens the Run window in here.
    pub run_window: bool,
    /// The same, chosen since it comes by itself in Permanent mode. Not chosen: there, and where it was on before.
    pub own_run: Option<bool>,
    /// Win+X opens our menu; not chosen: in Permanent mode, where Windows has none.
    pub system_key: Option<bool>,
    /// What lets somebody choose a file, in any program, is the file manager in here. Not chosen: where it replaces
    /// that of Windows anyway.
    pub choose_files: Option<bool>,
    /// The bar takes the same share of each screen as of the main one, whatever their resolutions are.
    pub same_share: bool,
    /// Another task manager that opens instead of the built-in one. Empty: the built-in one.
    pub tasks_exe: String,
    /// A right click on the desktop opens the menu in here, and Ctrl+V there copies with us.
    pub own_desktop: bool,
    /// Alt+Space opens the quick search.
    pub find_key: bool,
    pub settings_key: u8,
    /// Keys chosen instead of the usual ones, as `keys::Key::Chord` has them; 0 for those.
    pub find_chord: u16,
    pub settings_chord: u16,
    pub clips_chord: u16,
    /// Besides Win+Shift+S.
    pub snip_chord: u16,
    /// Opens the home panel where it was left. None until it is chosen.
    pub home_chord: u16,
    pub clock: Clock,
    pub show_seconds: bool,
    /// A click on the clock opens a calendar, and not all that the pill has.
    pub clock_calendar: bool,
    pub uniform_clock_style: bool,
    pub clock_format: String,
    pub week_starts_monday: bool,
    /// New versions are fetched and put in place without a question.
    pub updates: bool,
    pub welcomed: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// How round the corners of islands, buttons, panels, menus and windows are, in per cent. At 0 they are square.
    pub corners: f32,
    /// The glass of the file manager and the other windows.
    pub blur: Blur,
    /// How strong the smooth one is, 0 to 1. In the middle it is the one of Windows.
    pub blur_strength: f32,
    /// How much the list of files covers the glass, 0 to 1. In the middle it is as it was meant.
    pub cover: f32,
    /// How strong the gloss along the edges of its tiles is, 0 to 1, with the usual one in the middle.
    pub gloss: f32,
    /// How white the tiles of ice on it are, 0 to 1, with the usual one in the middle.
    pub tile_white: f32,
    /// How white that glass is, 0 (clear) to 1.
    pub frost: f32,
    /// Of the islands and panels. 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    /// The same of the windows, from 0 (nothing but glass): clear, whatever the bar is like.
    pub window_tint: f32,
    /// The blur under the islands and panels, where Windows lets us choose: the one with its grain, or the smooth one.
    pub island_blur: Blur,
    /// The light along their edges, 0 to 1, and how white their glass is.
    pub island_gloss: f32,
    pub island_frost: f32,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub genie: bool,
    /// The file manager and the terminal are solid, as they were until 1.0.13. Otherwise their bars are see-through, in the
    /// colours of the bar. By another name than until 1.0.14: with 1.0.15 everybody sees the new look once, and can go back.
    #[serde(rename = "solid_files")]
    pub old_files: bool,
    /// Tabs, buttons and what is pointed at are tiles of ice in the windows of glass.
    pub tiles: bool,
    pub marquee: bool,
    pub album_colour: bool,
    /// The pill is equally wide for every song.
    pub steady_song: bool,
    pub shadow: Shadow,
}

/// What lies under the islands of the bar.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shadow {
    /// Not chosen: only in Permanent mode, see `on`.
    pub shown: Option<bool>,
    /// All in per cent of the usual, which goes with the scale of each screen: the islands and what is under them look the
    /// same on all of them.
    pub strength: f32,
    pub size: f32,
    /// How far below them it hangs.
    pub drop: f32,
}
impl Default for Shadow {
    fn default() -> Self {
        Shadow { shown: None, strength: 100.0, size: 100.0, drop: 100.0 }
    }
}
impl Shadow {
    pub const STRENGTH: (f32, f32) = (0.0, 300.0);
    pub const SIZE: (f32, f32) = (20.0, 200.0);
    pub const DROP: (f32, f32) = (0.0, 600.0);
    /// Where on a slider with these ends a value is: the usual one stands in the middle, however far it is from each of them.
    pub fn share(v: f32, (a, b): (f32, f32)) -> f32 {
        if v <= 100.0 { (v - a) / (100.0 - a) / 2.0 } else { 0.5 + (v - 100.0) / (b - 100.0) / 2.0 }
    }
    /// The value at that place. Close to the middle it is the usual one, which would be hard to hit otherwise.
    pub fn at(share: f32, (a, b): (f32, f32)) -> f32 {
        let s = (share.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        if (s - 0.5).abs() < 0.025 {
            100.0
        } else if s < 0.5 {
            a + (100.0 - a) * s * 2.0
        } else {
            100.0 + (b - 100.0) * (s - 0.5) * 2.0
        }
    }
    pub fn on(&self, permanent: bool) -> bool {
        self.shown.unwrap_or(permanent)
    }
    fn repair(&mut self) {
        let good = |v: f32, (a, b): (f32, f32), usual: f32| if v.is_finite() { v.clamp(a, b).round() } else { usual };
        self.strength = good(self.strength, Self::STRENGTH, 100.0);
        self.size = good(self.size, Self::SIZE, 100.0);
        self.drop = good(self.drop, Self::DROP, 100.0);
    }
}

/// Where an island stands: with the others in the middle, or apart from them where the bar starts or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Stand {
    Row,
    Start,
    End,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    pub all_screens: bool,
    /// Each screen has islands of its own: all but those in `without`, by the place of the screen.
    pub per_screen: bool,
    pub without: BTreeMap<String, std::collections::BTreeSet<Island>>,
    /// Pointing at an app shows its windows, and pointing at one of those shows it as it is.
    pub previews: bool,
    pub peek: bool,
    /// The wheel over an app on the bar changes the volume of that app, and Ctrl+click mutes it.
    pub app_volume: bool,
    /// The wheel over the bar makes it louder downwards.
    pub wheel_reversed: bool,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands. See `floats`.
    pub floating_panels: bool,
    /// The islands stay where they are: the pill does not move, and one that grows moves only those outside of it.
    pub locked: bool,
    /// How far from the middle of the screen the pill stood when they were locked, by the place of the screen.
    pub locked_at: BTreeMap<String, f32>,
    /// The pill is no taller than the other islands.
    pub same_height: bool,
    /// How much thicker than usual the bar is, in device-independent pixels.
    pub extra_height: u8,
    /// Islands can be drawn wider by their ends. Switched off, they are as wide as what is in them again.
    pub widen: bool,
    /// How much wider each of them was drawn.
    pub widths: BTreeMap<Island, u16>,
    /// Keep the pill's place in the saved order, but only show it during media playback.
    pub pill_only_playing: bool,
    pub hide: Hide,
    /// Each screen hides its bar in its own way: those in `hides`, by the place of the screen, and the others as `hide` says.
    pub hide_apart: bool,
    pub hides: BTreeMap<String, Hide>,
    pub backing: Backing,
    #[serde(rename = "comes_out_of")]
    pub comes_from: ComesFrom,
    /// The edge lights up where the pointer touches it to bring the bar back.
    pub edge_glow: bool,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    pub work_area_gap: u8,
    /// Maximised windows keep that gap on every side of the screen, not only to the bar.
    pub gap_around: bool,
    pub edge_gap: u8,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    pub magnify: bool,
    /// An app lights up under the pointer, as everything else does.
    pub app_glow: bool,
    /// The badges programs put on their buttons, such as the number of unread messages.
    pub badges: bool,
    pub middle_click_closes: bool,
    pub labels: bool,
    pub battery: BatteryLook,
    /// The keyboard layout stands beside the clock.
    pub layout: bool,
    /// So do a microphone and a camera while a program uses them.
    pub in_use: bool,
    /// A button that mutes every microphone.
    pub microphone: bool,
    pub disk: DiskShows,
    /// The graphics card that is measured, by its name. Empty: the one with the most memory of its own.
    pub card: String,
    /// The one of the second island. Empty: the best of the others.
    pub card2: String,
    /// Where islands stand that have been told. See `stand`.
    pub stands: BTreeMap<Island, Stand>,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    /// Start is at the end of the apps that is away from the pill, out of which it opens. See `start_left`.
    pub start_far: bool,
    /// Start opens out of its own button, and not out of the pill.
    pub start_at_button: bool,
    /// How it was said until 1.0.5, before Start went along with the pill.
    #[serde(skip_serializing)]
    start_on_left: Option<bool>,
    /// Where folders were kept before `start_pins` had them: the name of the folder of an app.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub start_folders: BTreeMap<String, String>,
    pub start_pins: Option<crate::start::StartPins>,
    /// Start shows the pins of the bar, whatever its own are. Those are kept.
    pub start_as_bar: bool,
    pub start_view: StartView,
    pub start_size: StartSize,
    pub start_groups: Vec<StartGroup>,
    /// Apps that Start leaves out of its list and of the groups. Searching still finds them.
    pub start_hidden: Vec<String>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
    pub all_tray_icons: bool,
    /// The icons somebody has dragged, and those that were beside them, from left to right. All others come after them.
    pub tray_order: Vec<String>,
}

/// Bring `key` to the place of `other`, which makes room. Icons that are not there at the moment keep theirs.
pub fn move_key(order: &mut Vec<String>, key: &str, other: &str) {
    let at = |o: &[String], k: &str| o.iter().position(|x| x == k);
    if let (Some(from), Some(to)) = (at(order, key), at(order, other)) {
        let k = order.remove(from);
        order.insert(to, k);
    }
}

/// The program an icon of the tray belongs to, without the number that it gave to the icon.
fn of_program(key: &str) -> Option<&str> {
    key.strip_prefix("app:").and_then(|k| k.rsplit_once(':')).map(|(p, _)| p)
}

impl Bar {
    /// Some programs give their icon another number at every start. A pinned one that is not there stands for the only other icon
    /// of its program, then. `icons`: the keys of those that are there. Says whether anything has changed.
    pub fn follow_tray(&mut self, icons: &[&str]) -> bool {
        let mut changed = false;
        for n in 0..self.tray_pins.len() {
            let key = self.tray_pins[n].clone();
            let Some(program) = of_program(&key).filter(|_| !icons.contains(&key.as_str())) else { continue };
            let missing = self.tray_pins.iter().filter(|k| of_program(k) == Some(program) && !icons.contains(&k.as_str())).count();
            let mut others = icons.iter().filter(|k| of_program(k) == Some(program) && !self.tray_pins.iter().any(|p| p == *k));
            if let (1, Some(new), None) = (missing, others.next(), others.next()) {
                let new = new.to_string();
                self.tray_order.iter_mut().filter(|k| **k == key).for_each(|k| *k = new.clone());
                self.tray_pins[n] = new;
                changed = true;
            }
        }
        changed
    }
    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    /// Is Start at the left end of the apps? It stays on the side of the pill, wherever that is put.
    pub fn start_left(&self) -> bool { self.pill_left() != self.start_far }
    fn pill_left(&self) -> bool {
        let line = self.in_line();
        let at = |i| line.iter().position(|o| *o == i);
        at(Island::Pill) < at(Island::Apps)
    }
    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
    pub const GAP_MAX: u8 = 32;
    pub const HEIGHT_MAX: u8 = 24;
    pub const WIDER_MAX: f32 = 320.0;
    /// How the bar of the screen at `place` hides.
    pub fn hide_on(&self, place: &str) -> Hide {
        self.hides.get(place).copied().filter(|_| self.hide_apart && self.all_screens).unwrap_or(self.hide)
    }
    /// Does the bar of any screen hide like that?
    pub fn hides_like(&self, how: Hide) -> bool {
        self.hide == how || self.hide_apart && self.all_screens && self.hides.values().any(|h| *h == how)
    }
    /// How much wider an island is than what is in it. An upright bar is as wide as it is.
    pub fn wider(&self, i: Island) -> f32 {
        if !self.widen || self.edge.upright() { 0.0 } else { self.widths.get(&i).map_or(0.0, |w| f32::from(*w).min(Self::WIDER_MAX)) }
    }
    pub fn set_wider(&mut self, i: Island, by: f32) {
        match by.clamp(0.0, Self::WIDER_MAX).round() as u16 {
            0 => self.widths.remove(&i),
            w => self.widths.insert(i, w),
        };
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub media: bool,
    pub media_pill: bool,
    /// The words of the song in the pill and in the home panel. They come from lrclib.net.
    pub lyrics: bool,
    /// The wheel over the pill goes from one player to the next, and one of them can be the first.
    pub players: bool,
    /// That one, by the name Windows has for its app.
    pub player: String,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub todo_sort: TodoSort,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    /// The address of a search engine of one's own.
    pub engine_url: String,
    pub files: bool,
    /// Ask Everything for them, where it runs.
    pub everything: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
    /// They stand under their first letter, and beside them are all letters to jump to.
    pub letters: bool,
    /// Where the quick search stands, how large and how wide it is, and how many results are seen at once.
    pub position: FindAt,
    pub size: FindSize,
    pub width: FindWidth,
    pub rows: u8,
    /// Folders beside the power button of Start. Off until they are wanted.
    pub explorer: bool,
    pub downloads: bool,
    pub documents: bool,
    pub pictures: bool,
    pub videos: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: crate::i18n::AUTO.into(),
            name: String::new(),
            account_picture: true,
            size: Size::Normal,
            replace_taskbar: true,
            win_key: true,
            alt_tab: true,
            alt_tab_screen: false,
            media_keys: true,
            brightness: true,
            clips_key: true,
            touchpad_gestures: None,
            own_files: true,
            typing_filters: false,
            desk_view_first: false,
            desk_graphics: false,
            preview_size: StartSize::Normal,
            smooth_snip: None,
            own_tasks: true,
            terminal: false,
            replace_terminal: None,
            notepad: false,
            replace_notepad: None,
            run_window: false,
            own_run: None,
            system_key: None,
            choose_files: None,
            same_share: false,
            tasks_exe: String::new(),
            own_desktop: true,
            find_key: true,
            settings_key: 0,
            find_chord: 0,
            settings_chord: 0,
            clips_chord: 0,
            snip_chord: 0,
            home_chord: 0,
            clock: Clock::Auto,
            show_seconds: false,
            uniform_clock_style: false,
            clock_calendar: false,
            clock_format: String::new(),
            week_starts_monday: true,
            updates: true,
            welcomed: false,
        }
    }
}
/// The least, the usual and the most of a setting.
pub type Span = (f32, f32, f32);
impl Look {
    /// How much colour lies on the glass of the islands and panels, and on that of the windows.
    pub const TINT: Span = (0.06, 0.62, 0.95);
    pub const WINDOW_TINT: Span = (0.0, 0.3, 0.95);
}
/// Where a slider stands for `value`, 0 to 1: what is usual is in the middle, so there is as much way to either side.
pub fn share_of(value: f32, (least, usual, most): Span) -> f32 {
    (if value <= usual { 0.5 * (value - least) / (usual - least) } else { 0.5 + 0.5 * (value - usual) / (most - usual) }).clamp(0.0, 1.0)
}
/// The other way round.
pub fn value_at(share: f32, (least, usual, most): Span) -> f32 {
    let s = share.clamp(0.0, 1.0) * 2.0;
    if s <= 1.0 { least + (usual - least) * s } else { usual + (most - usual) * (s - 1.0) }
}
#[cfg(test)]
#[test]
fn what_is_usual_is_in_the_middle_of_its_slider() {
    for span in [Look::TINT, Look::WINDOW_TINT] {
        assert_eq!((share_of(span.1, span), value_at(0.5, span)), (0.5, span.1));
        assert_eq!((value_at(0.0, span), value_at(1.0, span)), (span.0, span.2));
        for s in [0.1, 0.37, 0.8] { assert!((share_of(value_at(s, span), span) - s).abs() < 1e-5); }
    }
    let first = Look::default();
    assert_eq!((first.tint, first.window_tint), (Look::TINT.1, Look::WINDOW_TINT.1));
}

impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            corners: 100.0,
            blur: Blur::Smooth,
            blur_strength: 0.5,
            cover: 0.5,
            gloss: 0.5,
            tile_white: 0.5,
            frost: 0.0,
            tint: 0.62,
            window_tint: 0.3,
            island_blur: Blur::Frosted,
            island_gloss: 0.5,
            island_frost: 0.0,
            accent: String::new(),
            font: String::new(),
            style: MotionStyle::Springy,
            speed: MotionSpeed::Normal,
            genie: false,
            old_files: false,
            tiles: true,
            marquee: true,
            album_colour: true,
            steady_song: false,
            shadow: Shadow::default(),
        }
    }
}
impl Bar {
    /// Whether panels open beside the bar and leave the islands where they are. Next to an upright one they always do: it
    /// is too narrow to grow into one.
    pub fn floats(&self) -> bool {
        self.floating_panels || self.edge.upright()
    }
}
impl Bar {
    /// The button for the desktop goes from the end of the row to the corner, where Windows has its own, unless it was told
    /// where to stand.
    pub fn stand(&self, i: Island) -> Stand {
        let corner = i == Island::ShowDesktop && self.order.last() == Some(&i);
        self.stands.get(&i).copied().unwrap_or(if corner { Stand::End } else { Stand::Row })
    }
    pub fn set_stand(&mut self, i: Island, to: Stand) {
        if i == Island::Pill && self.stand(i) != to {
            // Where it was held is no place for it any more.
            self.locked_at.clear();
        }
        self.stands.insert(i, to);
    }
    /// The islands as they are seen, from the start of the bar to its end.
    pub fn in_line(&self) -> Vec<Island> {
        let mut v = self.order.clone();
        v.sort_by_key(|i| match self.stand(*i) {
            Stand::Start => 0,
            Stand::Row => 1,
            Stand::End => 2,
        });
        v
    }
    /// Show an island on a screen, or not. `screens`: the places of all there are. The pill, the apps and the clock have to be
    /// on one of them.
    pub fn show_on(&mut self, screen: &str, i: Island, on: bool, screens: &[String]) {
        if on {
            self.without.get_mut(screen).map(|w| w.remove(&i));
            return;
        }
        let elsewhere = screens.iter().any(|s| s != screen && self.without.get(s).is_none_or(|w| !w.contains(&i)));
        if elsewhere || !i.fixed() {
            self.without.entry(screen.into()).or_default().insert(i);
        }
    }
    /// One of them changes places with the next in its group.
    pub fn swap(&mut self, a: Island, b: Island) {
        // Said now, as the last place says something about the button for the desktop.
        for i in [a, b] {
            self.stands.insert(i, self.stand(i));
        }
        let mut v = self.in_line();
        if let (Some(x), Some(y)) = (v.iter().position(|i| *i == a), v.iter().position(|i| *i == b)) {
            v.swap(x, y);
            self.order = v;
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Disk, Memory, Cpu, Status, Pill, Apps],
            all_screens: true,
            per_screen: false,
            without: BTreeMap::new(),
            previews: true,
            peek: true,
            app_volume: true,
            wheel_reversed: false,
            apps_on: AppsOn::Everywhere,
            floating_panels: false,
            same_height: false,
            extra_height: 0,
            widen: false,
            widths: BTreeMap::new(),
            pill_only_playing: false,
            locked: false,
            locked_at: BTreeMap::new(),
            hide: Hide::Never,
            hide_apart: false,
            hides: BTreeMap::new(),
            backing: Backing::Off,
            comes_from: ComesFrom::Auto,
            edge_glow: true,
            reserve_space: true,
            work_area_gap: 8,
            gap_around: false,
            edge_gap: 8,
            icon_size: 26.0,
            magnify: true,
            app_glow: false,
            badges: false,
            middle_click_closes: false,
            labels: true,
            battery: BatteryLook::Classic,
            layout: false,
            in_use: true,
            microphone: false,
            stands: BTreeMap::new(),
            disk: DiskShows::Free,
            card: String::new(),
            card2: String::new(),
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_far: false,
            start_at_button: false,
            start_on_left: None,
            start_folders: BTreeMap::new(),
            start_pins: None,
            start_as_bar: false,
            start_view: StartView::Grid,
            start_size: StartSize::Normal,
            start_groups: vec![],
            start_hidden: vec![],
            tray_pins: vec![],
            tray_order: vec![],
            all_tray_icons: false,
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { media: true, media_pill: true, lyrics: false, players: false, player: String::new(), timer: true, stash: true, todo: true, todo_sort: TodoSort::Own, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, engine_url: String::new(), files: true, everything: false, recent: true, all_apps: true, letters: false, position: FindAt::Upper, size: FindSize::Normal, width: FindWidth::Normal, rows: 7, explorer: false, downloads: false, documents: false, pictures: false, videos: false }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self { do_not_disturb: false, in_pill: true, codes: true, seconds: 6, agents: Agents::Off, shots: true, muted: vec![] }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        let Ok(mut t) = text.parse::<toml::Table>() else { return Config::default() };
        // An island that is no more must not cost the order of the others.
        if let Some(order) = t.get_mut("bar").and_then(|b| b.get_mut("order")).and_then(|o| o.as_array_mut()) {
            order.retain(|i| i.as_str() != Some("ai"));
        }
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
        };
        c.repair();
        c
    }
    /// Does anything need the notifications of other programs? If not, nobody reads them.
    pub fn reads_notifications(&self) -> bool {
        self.home.notifications || self.alerts.in_pill || self.alerts.codes
    }
    pub fn repair(&mut self) {
        // A language this version does not have, from a newer one or a typo, follows the system.
        if crate::i18n::find(&self.general.language).is_none() {
            self.general.language = crate::i18n::AUTO.into();
        }
        let format = crate::bar_clock::pattern(&self.general.clock_format);
        if format != self.general.clock_format {
            self.general.clock_format = format.to_owned();
        }
        let mut seen = std::collections::HashSet::new();
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        // Only the left was a choice; the right was simply how it came.
        if self.bar.start_on_left.take() == Some(true) {
            self.bar.start_far = !self.bar.pill_left();
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(Look::TINT.0, Look::TINT.2) } else { Look::TINT.1 };
        if let Some(pins) = &mut self.bar.start_pins {
            pins.adopt(&std::mem::take(&mut self.bar.start_folders));
            pins.repair();
        }
        for v in [&mut self.look.cover, &mut self.look.tile_white, &mut self.look.blur_strength, &mut self.look.gloss, &mut self.look.island_gloss] {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.5 };
        }
        for v in [&mut self.look.frost, &mut self.look.island_frost] {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        }
        self.look.window_tint = if self.look.window_tint.is_finite() { self.look.window_tint.clamp(0.0, 0.95) } else { 0.3 };
        self.look.corners = if self.look.corners.is_finite() { self.look.corners.clamp(0.0, 100.0).round() } else { 100.0 };
        self.look.shadow.repair();
        self.bar.work_area_gap = self.bar.work_area_gap.min(Bar::GAP_MAX);
        self.bar.edge_gap = self.bar.edge_gap.min(Bar::GAP_MAX);
        self.bar.extra_height = self.bar.extra_height.min(Bar::HEIGHT_MAX);
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        self.search.rows = self.search.rows.clamp(3, 10);
        let mut names = std::collections::HashSet::new();
        self.bar.start_groups.retain(|g| !g.name.trim().is_empty() && names.insert(g.name.clone()));
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    /// All settings as they were at first. What somebody has put in stays: pins, folders, names, places and accounts.
    pub fn restore(&mut self) {
        let was = std::mem::take(self);
        let (g, b) = (&mut self.general, &mut self.bar);
        (g.language, g.name, g.welcomed) = (was.general.language, was.general.name, was.general.welcomed);
        (b.pins, b.hidden_apps, b.icons) = (was.bar.pins, was.bar.hidden_apps, was.bar.icons);
        (b.tray_pins, b.tray_order) = (was.bar.tray_pins, was.bar.tray_order);
        (b.start_pins, b.start_folders, b.start_groups) = (was.bar.start_pins, was.bar.start_folders, was.bar.start_groups);
        b.start_hidden = was.bar.start_hidden;
        self.weather = was.weather;
        self.alerts.muted = was.alerts.muted;
        self.games.exes = was.games.exes;
        (self.feeds.github, self.feeds.calendars) = (was.feeds.github, was.feeds.calendars);
        self.repair();
    }
    pub fn load(path: &Path) -> Config {
        let Some(t) = crate::store::read(path) else { return Config::default() };
        if t.parse::<toml::Table>().is_err() {
            // A slip made by hand would otherwise be lost for good with the next change.
            let _ = std::fs::copy(path, path.with_extension("broken.toml"));
        }
        Config::parse(&t)
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_search_engine_of_ones_own() {
        let mut s = SearchCfg { engine: Engine::Startpage, ..Default::default() };
        assert_eq!(s.web("a b"), "https://www.startpage.com/sp/search?query=a%20b");
        s.engine = Engine::Own;
        assert!(s.web("x").starts_with("https://www.google.com/") && s.engine_name() == "Google", "none was given yet");
        s.engine_url = SearchCfg::own_engine(" www.example.com/find?q=%s&safe=1 ");
        assert_eq!((s.web("a&b").as_str(), s.engine_name().as_str()), ("https://www.example.com/find?q=a%26b&safe=1", "example.com"));
        s.engine_url = "https://example.org/?q=".into();
        assert_eq!(s.web("x"), "https://example.org/?q=x");
        assert_eq!((SearchCfg::own_engine("file://c/x"), SearchCfg::own_engine("")), (String::new(), String::new()));
    }
    #[test]
    fn everything_as_at_first_but_what_is_ones_own() {
        let mut c = Config::default();
        c.general.name = "Ada".into();
        c.general.language = "pl".into();
        c.bar.pins = Some(vec!["a".into()]);
        c.feeds.github = "ada".into();
        let own = c.clone();
        c.look.shadow = Shadow { shown: Some(true), strength: 250.0, size: 40.0, drop: 350.0 };
        c.look.corners = 0.0;
        c.bar.edge = Edge::Left;
        c.general.alt_tab = false;
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.restore();
        assert_eq!(c, { let mut o = own; o.repair(); o });
        assert!(!c.look.shadow.on(false) && c.look.shadow.on(true), "as it was before there was a choice");
        assert_eq!(Config::parse("[look.shadow]\nstrength = 9999\nsize = nan").look.shadow, Shadow { strength: 300.0, ..Default::default() });
    }
    #[test]
    fn the_usual_shadow_is_in_the_middle_of_its_sliders() {
        for ends in [Shadow::STRENGTH, Shadow::SIZE, Shadow::DROP] {
            assert_eq!([0.0, 0.5, 0.52, 1.0].map(|s| Shadow::at(s, ends)), [ends.0, 100.0, 100.0, ends.1]);
            for n in (0..=100).filter(|n| !(48..=52).contains(n)) {
                let s = n as f32 / 100.0;
                assert!((Shadow::share(Shadow::at(s, ends).round(), ends) - s).abs() < 0.005, "it stays where it was put: {n}");
            }
        }
    }
    #[test]
    fn start_stays_on_the_side_of_the_pill() {
        let of = |t: &str| Config::parse(&format!("[bar]\n{t}")).bar;
        let (right, left) = ("order = ['apps', 'pill', 'status']", "order = ['pill', 'apps', 'status']");
        assert!(!of(right).start_left() && of(left).start_left());
        assert!(of(&format!("{right}\nstart_far = true")).start_left() && !of(&format!("{left}\nstart_far = true")).start_left());
        // from 1.0.5
        assert!(of(&format!("{right}\nstart_on_left = true")).start_left() && of(&format!("{left}\nstart_on_left = true")).start_left());
        assert!(!of(&format!("{right}\nstart_on_left = false")).start_left() && of(&format!("{left}\nstart_on_left = false")).start_left());
        let mut c = Config::parse(&format!("[bar]\n{right}\nstart_on_left = true"));
        c.bar.order.swap(0, 1);
        let again = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(again == c && !again.bar.start_left());
    }
    #[test]
    fn taskbar_clock_defaults_and_round_trip() {
        let mut c = Config::parse("[general]\nclock = 'h12'");
        assert!(!c.general.show_seconds && c.general.clock_format.is_empty());
        assert!(!c.general.uniform_clock_style);
        c.general.uniform_clock_style = true;
        c.general.show_seconds = true;
        c.general.clock_format = "d/m | dddd dd mmmm | HH:nn:ss".into();
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(saved.general, c.general);
    }
    #[test]
    fn pill_visibility_defaults_to_always_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nlocked = true");
        assert!(!c.bar.pill_only_playing);
        c.bar.pill_only_playing = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert_eq!(saved.bar, c.bar);
    }
    #[test]
    fn music_in_the_pill_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[home]\nmedia = true");
        assert!(c.home.media_pill);
        c.home.media_pill = false;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(!saved.home.media_pill);
        assert!(saved.home.media);
    }

    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(!Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        c.bar.locked_at.insert("-1920,0".into(), 156.5);
        assert!(!c.bar.order.contains(&Island::ShowDesktop));
        assert_eq!(c.bar.stand(Island::ShowDesktop), Stand::Row);
        c.bar.order.push(Island::ShowDesktop);
        assert_eq!(c.bar.stand(Island::ShowDesktop), Stand::End);
        c.bar.set_stand(Island::ShowDesktop, Stand::Start);
        c.bar.set_stand(Island::Cpu, Stand::End);
        assert_eq!((c.bar.in_line()[0], c.bar.in_line().last()), (Island::ShowDesktop, Some(&Island::Cpu)));
        assert_eq!(c.bar.stand(Island::ShowDesktop), Stand::Start);
        c.bar.set_wider(Island::Cpu, 40.4);
        c.bar.start_groups.push(StartGroup { name: "Gry".into(), apps: vec!["a".into()] });
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn islands_are_wider_only_while_that_is_wanted() {
        let mut b = Bar::default();
        b.set_wider(Island::Cpu, 40.4);
        assert_eq!(b.wider(Island::Cpu), 0.0);
        b.widen = true;
        assert_eq!((b.wider(Island::Cpu), b.wider(Island::Disk)), (40.0, 0.0));
        b.edge = Edge::Left;
        assert_eq!(b.wider(Island::Cpu), 0.0);
        b.edge = Edge::Top;
        b.set_wider(Island::Cpu, 9000.0);
        assert_eq!(b.wider(Island::Cpu), Bar::WIDER_MAX);
        b.set_wider(Island::Cpu, -3.0);
        assert!(b.widths.is_empty());
    }

    #[test]
    fn a_screen_can_hide_its_bar_alone() {
        let mut b = Bar { hide: Hide::Never, hide_apart: true, ..Bar::default() };
        b.hides.insert("0,0".into(), Hide::Always);
        assert_eq!((b.hide_on("0,0"), b.hide_on("-1920,0")), (Hide::Always, Hide::Never));
        assert!(b.hides_like(Hide::Always) && !b.hides_like(Hide::Covered));
        // With one bar there is only one way, and a choice that is switched off counts for nothing.
        b.all_screens = false;
        assert_eq!(b.hide_on("0,0"), Hide::Never);
        (b.all_screens, b.hide_apart) = (true, false);
        assert!(b.hide_on("0,0") == Hide::Never && !b.hides_like(Hide::Always));
    }

    #[test]
    fn groups_of_start_have_names_of_their_own() {
        let c = Config::parse("[search]\nrows = 90\n[[bar.start_groups]]\nname = \"Gry\"\napps = [\"a\"]\n[[bar.start_groups]]\nname = \"Gry\"\n[[bar.start_groups]]\nname = \" \"");
        assert_eq!((c.bar.start_groups.len(), c.bar.start_groups[0].apps.len(), c.search.rows), (1, 1, 10));
    }

    #[test]
    fn bar_gaps_are_independent_and_old_settings_keep_the_edge_default() {
        let old = Config::parse("[bar]\nwork_area_gap = 19");
        assert_eq!((old.bar.edge_gap, old.bar.work_area_gap), (8, 19));
        let changed = Config::parse("[bar]\nedge_gap = 24\nwork_area_gap = 0");
        assert_eq!((changed.bar.edge_gap, changed.bar.work_area_gap), (24, 0));
        assert_eq!(Config::parse("[bar]\nedge_gap = 240").bar.edge_gap, Bar::GAP_MAX);
    }

    #[test]
    fn a_pinned_icon_is_known_again_under_another_number() {
        let of = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let mut b = Bar { tray_pins: of("app:chat:7 app:disk:1 guid:12"), tray_order: of("app:disk:1 app:chat:7"), ..Bar::default() };
        assert!(!b.follow_tray(&["app:chat:7", "app:chat:9", "app:disk:1"]), "all are there, or not running");
        assert!(b.follow_tray(&["app:chat:9", "app:disk:1"]));
        assert_eq!((b.tray_pins.clone(), b.tray_order.clone()), (of("app:chat:9 app:disk:1 guid:12"), of("app:disk:1 app:chat:9")));
        // Nobody can tell which of the two it was.
        assert!(!b.follow_tray(&["app:chat:3", "app:chat:4", "app:disk:1"]));
        assert!(!b.follow_tray(&["app:other:9", "app:disk:1"]));
    }
    #[test]
    fn a_dragged_icon_takes_the_place_of_another() {
        let of = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        let mut o = of("a gone b c");
        move_key(&mut o, "a", "b");
        assert_eq!(o, of("gone b a c"));
        move_key(&mut o, "c", "b");
        assert_eq!(o, of("gone c b a"));
        move_key(&mut o, "c", "nobody");
        assert_eq!(o, of("gone c b a"));
        // It is one's own arrangement, so it stays when the settings are put back.
        let mut c = Config::default();
        (c.bar.tray_order, c.bar.app_glow) = (o.clone(), true);
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.restore();
        assert!(c.bar.tray_order == o && !c.bar.app_glow);
    }

    #[test]
    fn what_was_hidden_stays_hidden_with_the_default_settings() {
        assert!(Config::default().bar.start_hidden.is_empty());
        let mut c = Config::parse("[bar]\nstart_hidden = [\"b\", \"a\"]\nhidden_apps = [\"c\"]\nlabels = true");
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.restore();
        assert_eq!((c.bar.start_hidden, c.bar.hidden_apps), (vec!["b".into(), "a".into()], vec!["c".into()]));
    }

    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn languages_round_trip() {
        for lang in ["auto", "en", "pl", "ru"] {
            let c = Config::parse(&format!("[general]\nlanguage = \"{lang}\"\n"));
            assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
            assert_eq!(c.general.language, lang);
        }
        assert_eq!(Config::parse("[general]\nlanguage = \"unknown\"\n").general.language, "auto");
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
        assert_eq!(Config::parse("[bar]\norder = [\"apps\", \"ai\", \"cpu\", \"status\", \"pill\"]").bar.order, [Island::Apps, Island::Cpu, Island::Status, Island::Pill]);
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
