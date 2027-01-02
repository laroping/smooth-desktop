//! The glass under a window that flies. The blur of Windows is not in the live picture of a window, which is only as see-through as
//! it was painted. So a window of its own goes along below the picture, always of the shape that this has, and blurs what is there.
use crate::win::region_of;
use smooth_compose::genie::Shape;
use smooth_platform::util::{hwnd, id, thread};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, HRGN, RGN_OR};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How strong the blur of the windows is, in per cent.
static SHARE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(50);
pub fn share(strength: f32) {
    SHARE.store((strength.clamp(0.0, 1.0) * 100.0).round() as u32, std::sync::atomic::Ordering::Relaxed);
}
/// How much of each of its windows is seen, from the top: less of one for a weaker blur, and more of them for a stronger one, as `depth` has
/// them below a window that stands.
fn layers() -> Vec<u8> {
    layers_of(SHARE.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.0)
}
fn layers_of(strength: f32) -> Vec<u8> {
    let more = winrust_common::depth::panes(strength);
    if strength < 0.49 { if more.is_empty() { vec![0] } else { more } } else { std::iter::once(255).chain(more).collect() }
}

#[derive(Clone, Copy)]
struct Way {
    from: f32,
    to: f32,
    time: Duration,
    since: Option<Instant>,
    over: bool,
}
pub struct Glaze {
    way: Arc<Mutex<Way>>,
    wins: Vec<(isize, u8)>,
}
impl Glaze {
    /// Right below `under`, a window at `at` (left, top, width, height), in which `shape` is counted. Nothing is seen until it goes.
    pub fn new(under: isize, at: [i32; 4], shape: Shape) -> Option<Glaze> {
        let way = Arc::new(Mutex::new(Way { from: 0.0, to: 0.0, time: Duration::ZERO, since: None, over: false }));
        let (tell, told) = mpsc::channel();
        let mine = way.clone();
        thread("glaze", move || unsafe {
            let [x, y, w, h] = at;
            let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST;
            let (mut wins, mut above) = (vec![], hwnd(under));
            for whole in layers() {
                let Ok(win) = CreateWindowExW(style, crate::win::FROST, w!(""), WS_POPUP, x, y, w, h, None, None, None, None) else { break };
                let (plain, none) = (DWMNCRP_DISABLED, 0xFFFF_FFFEu32);
                let _ = DwmSetWindowAttribute(win, DWMWA_NCRENDERING_POLICY, &plain as *const _ as _, 4);
                let _ = DwmSetWindowAttribute(win, DWMWA_BORDER_COLOR, &none as *const _ as _, 4);
                let _ = SetLayeredWindowAttributes(win, COLORREF(0), 0, LWA_ALPHA);
                SetWindowRgn(win, Some(region(&shape, 0.0)), false);
                winrust_common::frost::blur(win.0, 3);
                let _ = SetWindowPos(win, Some(above), x, y, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE);
                above = win;
                wins.push((id(win), whole));
            }
            if wins.is_empty() { return };
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            let _ = tell.send(wins.clone());
            let (mut last, mut seen) = (-1.0f32, -1.0f32);
            loop {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                let now = *mine.lock().unwrap_or_else(|e| e.into_inner());
                if now.over {
                    break;
                }
                if let Some(since) = now.since {
                    // What is set now is seen with the next image of the screen, as is the picture of then.
                    let (drawn, image) = screen();
                    let t = ((drawn + image).saturating_duration_since(since).as_secs_f32() / now.time.as_secs_f32().max(0.001)).min(1.0);
                    let k = now.from + (now.to - now.from) * t;
                    if k != last {
                        last = k;
                        let part = ((1.0 - k) / 0.25).clamp(0.0, 1.0);
                        for (win, whole) in &wins {
                            SetWindowRgn(hwnd(*win), Some(region(&shape, k)), true);
                            if part != seen {
                                let _ = SetLayeredWindowAttributes(hwnd(*win), COLORREF(0), (part * f32::from(*whole)).round() as u8, LWA_ALPHA);
                            }
                        }
                        seen = part;
                    }
                }
                if DwmFlush().is_err() {
                    std::thread::sleep(Duration::from_millis(8));
                }
            }
            for (win, _) in wins {
                let _ = DestroyWindow(hwnd(win));
            }
        });
        let wins = told.recv_timeout(Duration::from_millis(100)).ok();
        if wins.is_none() {
            // Nobody will ever tell it that it is over.
            way.lock().unwrap_or_else(|e| e.into_inner()).over = true;
        }
        wins.map(|wins| Glaze { way, wins })
    }
    fn seen(&self, part: u8) {
        for (win, whole) in &self.wins {
            let _ = unsafe { SetLayeredWindowAttributes(hwnd(*win), COLORREF(0), whole * part, LWA_ALPHA) };
        }
    }
    /// As `Genie::go`, which has just been called. If that did not `wait`, the time of its curves began with the image before.
    pub fn go(&self, from: f32, to: f32, time: Duration, waited: bool) {
        let (drawn, image) = screen();
        // Measured: so far its curves are ahead of the image that was drawn last.
        let since = drawn.checked_sub(image.mul_f32(if waited { 0.5 } else { 0.7 })).unwrap_or(drawn);
        let mut w = self.way.lock().unwrap_or_else(|e| e.into_inner());
        // From its place it is to be there with the very next image: it has the shape of the window already.
        if from == 0.0 && w.since.is_none() {
            self.seen(1);
        }
        (w.from, w.to, w.time, w.since) = (from, to, time, Some(since));
    }
}
impl Drop for Glaze {
    fn drop(&mut self) {
        // At once; its thread does the rest.
        self.seen(0);
        self.way.lock().unwrap_or_else(|e| e.into_inner()).over = true;
    }
}
/// When the last image of the screen was drawn, and how long one is there. The curves of a flight are counted by the same clock: by the
/// time at which a thread wakes up the blur would be an image too early now and then, or too late.
fn screen() -> (Instant, Duration) {
    let mut t = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let (now, mut count, mut second) = (Instant::now(), 0i64, 0i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut count);
        let _ = QueryPerformanceFrequency(&mut second);
        if DwmGetCompositionTimingInfo(Default::default(), &mut t).is_err() || second <= 0 || t.qpcRefreshPeriod == 0 {
            return (now, Duration::from_micros(16_667));
        }
    }
    let of = |n: i64| Duration::from_secs_f64(n.max(0) as f64 / second as f64);
    let image = of(t.qpcRefreshPeriod as i64).clamp(Duration::from_millis(2), Duration::from_millis(50));
    // That one may be said to be still to come.
    let ago = count - t.qpcVBlank as i64;
    let drawn = if ago >= 0 { now.checked_sub(of(ago).min(image * 4)).unwrap_or(now) } else { now + of(-ago).min(image) };
    (drawn, image)
}
const INSIDE: f32 = 7.0;
fn region(shape: &Shape, k: f32) -> HRGN {
    let mut parts: Vec<RECT> = shape.parts(k).into_iter().map(|[l, t, r, b]| RECT { left: l, top: t, right: r, bottom: b }).collect();
    // In full flight it ends a little inside of the picture: a few pixels without the blur are not seen there, but beside it they are.
    let less = (INSIDE * 4.0 * k * (1.0 - k)).round() as i32;
    if let (true, Some(a), Some(b)) = (less > 0, parts.first().copied(), parts.last().copied()) {
        let all = if shape.upright() { RECT { left: a.left + less, top: i32::MIN, right: b.right - less, bottom: i32::MAX } } else { RECT { left: i32::MIN, top: a.top + less, right: i32::MAX, bottom: b.bottom - less } };
        for p in &mut parts {
            if shape.upright() { (p.top, p.bottom) = (p.top + less, p.bottom - less) } else { (p.left, p.right) = (p.left + less, p.right - less) }
            *p = RECT { left: p.left.max(all.left), top: p.top.max(all.top), right: p.right.min(all.right), bottom: p.bottom.min(all.bottom) };
        }
        parts.retain(|p| p.right > p.left && p.bottom > p.top);
    }
    unsafe {
        if !shape.upright() {
            return region_of(&parts);
        }
        let all = CreateRectRgn(0, 0, 0, 0);
        for p in parts {
            let one = CreateRectRgn(p.left, p.top, p.right, p.bottom);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        all
    }
}
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
