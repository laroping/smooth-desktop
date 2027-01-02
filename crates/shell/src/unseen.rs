//! A window of another program that nobody sees for a moment, while its live picture flies. It is made wholly transparent: what
//! is behind it goes on as it is, and nothing has to be photographed. Windows lets a program be hidden in no other way from outside.
//!
//! To make a window one that can be transparent, its program has to answer, and one that is busy does so when it has the time.
//! Thus a thread of its own asks. To show it again nobody is waited for.
use smooth_platform::util::{hwnd, id, thread};
use winrust_common::veil;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Marks a window of which we changed something, with what that was. If we end meanwhile, it is found by that.
const MARK: PCWSTR = PCWSTR(veil::MARK);
/// Whatever happens to us meanwhile, a window that should be there is not hidden for longer than this.
const LONGEST: Duration = Duration::from_secs(2);
/// As good as nothing. At nothing at all Windows leaves the window out, and one that was never seen has no glass in its picture.
const HID: u8 = 1;
const LAYER: u32 = 0x100;
const MARKED: u32 = 0x200;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Now {
    Asked,
    Hidden,
    /// It cannot be hidden, or is not to be any more.
    Over,
}
struct Inner {
    window: isize,
    now: Mutex<Now>,
    told: Condvar,
}
impl Inner {
    fn now(&self) -> std::sync::MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(|e| e.into_inner())
    }
}
/// It is seen again when this goes.
pub struct Unseen(Arc<Inner>);

/// What to put back: how much of the window is seen, and if it had been one that can be transparent before.
fn mark(alpha: u8, layered: bool) -> u32 {
    MARKED | u32::from(alpha) | if layered { LAYER } else { 0 }
}
fn marked(h: HWND) -> Option<(u8, bool)> {
    let v = unsafe { GetPropW(h, MARK) }.0 as usize as u32;
    (v & MARKED != 0).then_some((v as u8, v & LAYER != 0))
}
fn alpha(h: HWND, v: u8) -> bool {
    unsafe {
        SetLayeredWindowAttributes(h, COLORREF(0), v, LWA_ALPHA).is_ok()
            // One of ours that runs as administrator: it does that itself.
            || does(h) && tell(h, veil::HIDE | usize::from(v), 60)
    }
}
/// A window of ours, which hides itself when it is told to.
fn does(h: HWND) -> bool {
    !unsafe { GetPropW(h, PCWSTR(veil::DOES)) }.is_invalid()
}
/// Tells it, and waits until it is done.
fn tell(h: HWND, what: usize, within: u32) -> bool {
    let mut done = 0;
    unsafe { SendMessageTimeoutW(h, veil::message(), WPARAM(what), LPARAM(0), SMTO_ABORTIFHUNG, within, Some(&mut done)) }.0 != 0 && done != 0
}
fn layer(h: HWND, on: bool) -> bool {
    unsafe {
        let old = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let new = if on { old | WS_EX_LAYERED.0 } else { old & !WS_EX_LAYERED.0 };
        if new != old {
            SetWindowLongW(h, GWL_EXSTYLE, new as i32);
        }
        (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0) == on
    }
}
/// What this window is like now. `None`: better left alone. One without any frame may be a game that fills the screen, and one that
/// paints its transparency itself would lose its picture.
fn old(h: HWND) -> Option<(u8, bool)> {
    unsafe {
        let (style, more) = (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if style & (WS_CAPTION.0 | WS_THICKFRAME.0) == 0 || style & WS_CHILD.0 != 0 {
            return None;
        }
        if more & WS_EX_LAYERED.0 == 0 {
            return Some((255, false));
        }
        let (mut a, mut how) = (255u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
        GetLayeredWindowAttributes(h, None, Some(&mut a), Some(&mut how)).ok()?;
        (how == LWA_ALPHA).then_some((a, true))
    }
}
/// Everything as it was. It waits for the program, so not on a thread that has something else to do.
fn put_back(h: HWND) {
    if let Some((a, layered)) = marked(h) {
        alpha(h, a);
        if does(h) && tell(h, 0, 1000) {
            return;
        }
        if !layered {
            layer(h, false);
        }
        let _ = unsafe { RemovePropW(h, MARK) };
    }
}

impl Unseen {
    /// Ask for it. It is hidden as soon as its program answers.
    pub fn ask(window: isize) -> Option<Unseen> {
        let h = hwnd(window);
        // Still on its way back from the last time.
        let was = marked(h).or_else(|| if does(h) { Some((255, false)) } else { old(h) })?;
        let me = Arc::new(Inner { window, now: Mutex::new(Now::Asked), told: Condvar::new() });
        let mine = me.clone();
        thread("unseen", move || {
            let h = hwnd(mine.window);
            let ok = if does(h) {
                tell(h, veil::HIDE | usize::from(HID), 1000)
            } else {
                unsafe { SetPropW(h, MARK, Some(HANDLE(mark(was.0, was.1) as usize as _))) }.is_ok() && layer(h, true)
            };
            let mut now = mine.now();
            *now = if ok && *now == Now::Asked && alpha(h, HID) { Now::Hidden } else { Now::Over };
            mine.told.notify_all();
            // This thread has nothing else to do, so it is the one that sees to the end of it.
            let mut since = None;
            while *now == Now::Hidden {
                now = mine.told.wait_timeout(now, LONGEST / 8).unwrap_or_else(|e| e.into_inner()).0;
                let there = unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() };
                since = since.filter(|_| there).or_else(|| there.then(Instant::now));
                if since.is_some_and(|t| t.elapsed() > LONGEST) || !unsafe { IsWindow(Some(h)) }.as_bool() {
                    *now = Now::Over;
                }
            }
            drop(now);
            put_back(h);
        });
        Some(Unseen(me))
    }
    /// The same, when it has to be hidden within this time.
    pub fn now(window: isize, within: Duration) -> Option<Unseen> {
        Self::ask(window).filter(|u| u.hidden(within))
    }
    pub fn hidden(&self, within: Duration) -> bool {
        let now = self.0.now();
        let (now, _) = self.0.told.wait_timeout_while(now, within, |n| *n == Now::Asked).unwrap_or_else(|e| e.into_inner());
        *now == Now::Hidden
    }
    pub fn window(&self) -> isize {
        self.0.window
    }
    /// How much of it is seen, 0–1.
    pub fn show(&self, part: f32) {
        if *self.0.now() == Now::Hidden {
            let h = hwnd(self.0.window);
            alpha(h, ((part.clamp(0.0, 1.0) * f32::from(marked(h).map_or(255, |m| m.0))).round() as u8).max(HID));
        }
    }
}
impl Drop for Unseen {
    fn drop(&mut self) {
        let was = std::mem::replace(&mut *self.0.now(), Now::Over);
        if was == Now::Hidden {
            let h = hwnd(self.0.window);
            // One of ours gets its glass back in the same moment.
            if !does(h) || !tell(h, 0, 80) {
                alpha(h, marked(h).map_or(255, |m| m.0));
            }
            self.0.told.notify_all();
        }
    }
}

/// A window of ours that is about to be minimised is gone now, and comes back by itself when it is.
pub fn gone(window: isize) {
    let h = hwnd(window);
    if does(h) {
        // From here it is hidden sooner; only one that runs as administrator has to do it itself.
        let _ = unsafe { SetLayeredWindowAttributes(h, COLORREF(0), HID, LWA_ALPHA) };
        tell(h, veil::LEAVE, 60);
    }
}

/// Show whatever is still hidden after we ended in the middle of it. `quick`: we are about to end, and wait for nobody.
pub fn mend(quick: bool) {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        if let Some((a, _)) = marked(h) {
            alpha(h, a);
            if l.0 == 0 {
                let h = id(h);
                thread("seen", move || put_back(hwnd(h)));
            }
        }
        BOOL(1)
    }
    let _ = unsafe { EnumWindows(Some(each), LPARAM(isize::from(quick))) };
}

#[cfg(test)]
mod tests {
    use super::*;
    /// One after another: `mend` finds the windows of all of them.
    static ONE: Mutex<()> = Mutex::new(());
    fn window(style: WINDOW_STYLE, more: WINDOW_EX_STYLE) -> HWND {
        unsafe { CreateWindowExW(more, w!("STATIC"), w!(""), style, 0, 0, 300, 200, None, None, None, None).unwrap() }
    }
    fn pump(until: impl Fn() -> bool) {
        for _ in 0..800 {
            unsafe {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
            }
            if until() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("too long");
    }
    fn seen(h: HWND) -> Option<u8> {
        let (mut a, mut how) = (0u8, LAYERED_WINDOW_ATTRIBUTES_FLAGS::default());
        unsafe { GetLayeredWindowAttributes(h, None, Some(&mut a), Some(&mut how)) }.ok().map(|_| a)
    }
    fn layered(h: HWND) -> bool {
        unsafe { GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0 }
    }
    #[test]
    fn it_is_hidden_and_then_as_it_was() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let h = window(WS_OVERLAPPEDWINDOW, Default::default());
        let u = Unseen::ask(id(h)).unwrap();
        // Its thread, this one, is busy: nobody waits for it longer than that.
        assert!(!u.hidden(Duration::from_millis(30)));
        pump(|| u.hidden(Duration::ZERO));
        assert_eq!(seen(h), Some(HID));
        u.show(0.5);
        assert_eq!(seen(h), Some(128));
        drop(u);
        assert_eq!(seen(h), Some(255), "at once");
        pump(|| !layered(h) && marked(h).is_none());
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn given_up_before_the_program_answered_it_stays_to_be_seen() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let h = window(WS_OVERLAPPEDWINDOW, Default::default());
        drop(Unseen::ask(id(h)).unwrap());
        pump(|| !layered(h) && marked(h).is_none());
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn one_that_was_half_transparent_is_so_again() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let h = window(WS_OVERLAPPEDWINDOW, WS_EX_LAYERED);
        assert!(Unseen::ask(id(h)).is_none(), "nobody knows how it paints");
        alpha(h, 200);
        let u = Unseen::ask(id(h)).unwrap();
        pump(|| u.hidden(Duration::ZERO));
        drop(u);
        pump(|| marked(h).is_none());
        assert_eq!((seen(h), layered(h)), (Some(200), true));
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn a_game_without_a_frame_is_left_alone() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let h = window(WS_POPUP, Default::default());
        assert!(Unseen::ask(id(h)).is_none());
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn forgotten_it_comes_back_by_itself() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let h = window(WS_OVERLAPPEDWINDOW | WS_VISIBLE, Default::default());
        let _ = unsafe { SetWindowPos(h, None, -30000, -30000, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE) };
        let u = Unseen::ask(id(h)).unwrap();
        pump(|| u.hidden(Duration::ZERO));
        // As if the bar stood still.
        pump(|| !layered(h) && marked(h).is_none());
        drop(u);
        let _ = unsafe { DestroyWindow(h) };
    }
    #[test]
    fn what_was_left_hidden_is_found_again() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let h = window(WS_OVERLAPPEDWINDOW, Default::default());
        let u = Unseen::ask(id(h)).unwrap();
        pump(|| u.hidden(Duration::ZERO));
        // As if we had ended here.
        std::mem::forget(u);
        mend(true);
        assert_eq!(seen(h), Some(255));
        mend(false);
        pump(|| !layered(h) && marked(h).is_none());
        let _ = unsafe { DestroyWindow(h) };
    }
}
