//! What is open on the glass, or pointed at, is a tile of ice: clear inside, and with a smooth white gloss along its edge. Light comes
//! from above on the left: what looks that way shines, and the other sides only glimmer. Without glass everything stays flat.
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;

/// Is there ice at all? It belongs to the glass.
pub fn on() -> bool {
    crate::home::look().is_some_and(|l| l.clear && l.tiles) && !crate::style::style().square()
}

/// The colour of a tab or a place that is open, on `ground`: clear, and with no colour of its own. Without ice it is the one of the
/// style.
pub fn open(ground: u32) -> u32 {
    let p = crate::style::pal();
    if on() { crate::style::mix(ground, p.text, white(0.085)) } else { p.active }
}
/// So much of the colour of the text lies on a tile, as the settings want it: none of it, or up to three times as much.
pub fn white(much: f32) -> f32 {
    white_by(crate::home::look().map_or(0.5, |l| l.white), much)
}
pub fn white_by(chosen: f32, much: f32) -> f32 {
    (much * strength(chosen, 3.0)).min(0.6)
}
/// What is only pointed at has this much of the light: a tile, but hardly a frame.
pub const FAINT: f32 = 0.55;
/// The same of the small cross on a tile.
pub const CROSS: f32 = 0.7;
/// How much brighter a tile is while it is pressed.
pub const PRESSED: f32 = 0.24;

/// How strong the gloss of the settings (0 to 1) is: in the middle it is as it was meant, and at the end `most` times that. Twice as much would
/// hardly be seen.
pub fn strength(gloss: f32, most: f32) -> f32 {
    let g = gloss.clamp(0.0, 1.0) * 2.0;
    if g <= 1.0 { g } else { 1.0 + (g - 1.0) * (most - 1.0) }
}
/// How much white lies on an edge that looks into the direction `x`, `y` (of length 1).
fn gloss(x: f32, y: f32) -> f32 {
    let to = (-x - y) * std::f32::consts::FRAC_1_SQRT_2;
    0.12 + 0.5 * to.max(0.0).powf(2.24) + 0.07 * (-to).max(0.0).powi(3)
}
/// How much of that is left so far inside, in units of the interface.
fn within(deep: f32) -> f32 {
    let t = ((1.75 - deep) / 1.0).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// White and black on the middle of a pixel, each 0 to 1. `r`: how round the corners are. All in pixels but `scale`.
fn light_at(x: f32, y: f32, (w, h): (f32, f32), r: f32, scale: f32, light: bool) -> (f32, f32) {
    // From the middle of the nearest corner, or straight to the nearest side.
    let (ax, ay) = (x - w / 2.0, y - h / 2.0);
    let (qx, qy) = (ax.abs() - (w / 2.0 - r), ay.abs() - (h / 2.0 - r));
    let out = if qx > 0.0 && qy > 0.0 { qx.hypot(qy) - r } else { qx.max(qy) - r };
    let covered = (0.5 - out).clamp(0.0, 1.0);
    if covered <= 0.0 {
        return (0.0, 0.0);
    }
    let (nx, ny) = if qx > 0.0 && qy > 0.0 {
        let l = qx.hypot(qy).max(0.001);
        (qx / l * ax.signum(), qy / l * ay.signum())
    } else if qx > qy { (ax.signum(), 0.0) } else { (0.0, ay.signum()) };
    let deep = (-out).max(0.0) / scale;
    let edge = gloss(nx, ny) * within(deep);
    // All of it is a little lighter above, and right inside of the lower edge there is a little shade.
    let soft = 0.03 * (1.0 - y / h);
// Not on a light ground: there it is stronger than the light, and the tile would seem to hang to one side.
    let shade = if light { 0.0 } else { 0.07 * (nx + ny).clamp(0.0, 1.0) * ((6.0 - deep) / 4.0).clamp(0.0, 1.0) };
    // White on white needs a line to be seen at all, the same on every side.
    let line = if light { 0.16 * (1.5 - deep).clamp(0.0, 1.0) } else { 0.0 };
    let edge = if light { edge * 0.5 } else { edge };
    ((edge + soft).min(1.0) * covered, (shade + line) * covered)
}

/// White and black on the pixel `x`, `y` of such a tile, for what is put together pixel by pixel.
pub fn at(x: i32, y: i32, (w, h): (i32, i32), r: f32, scale: f32, much: f32) -> (f32, f32) {
    if !on() { return (0.0, 0.0); }
    let strong = strength(crate::home::look().map_or(0.5, |l| l.gloss), 3.5);
    let (white, black) = light_at(x as f32 + 0.5, y as f32 + 0.5, (w as f32, h as f32), r, scale, crate::style::style().light());
    ((white * strong).min(1.0) * much, (black * strong).min(1.0) * much)
}
/// The light on a tile that is filled already. `across`: how wide the circle of its corners is. `much`: 1 for what is open, less for
/// what is only pointed at.
///
/// # Safety
/// `dc` is a valid DC.
pub unsafe fn shine(dc: HDC, r: RECT, across: i32, much: f32, scale: f32) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if !on() || much < 0.02 || w < 6 || h < 6 || w > 8000 || h > 2000 {
        return;
    }
    let strong = strength(crate::home::look().map_or(0.5, |l| l.gloss), 3.5);
    let light = crate::style::style().light();
    let (size, round) = ((w as f32, h as f32), (across as f32 / 2.0).min(w.min(h) as f32 / 2.0).max(0.0));
    PICTURES.with_borrow_mut(|all| unsafe {
        // The same tiles are painted in every frame of whatever moves, and to work out their light takes far longer than to lay it on.
        let key = (w, h, across, scale.to_bits(), strong.to_bits(), light);
        if !all.kept.iter().any(|p| p.0 == key) {
            if all.dc.is_null() {
                all.dc = CreateCompatibleDC(dc);
                all.own = GetCurrentObject(all.dc, OBJ_BITMAP as _);
            }
            if all.kept.len() >= 48 || all.points + w * h > 400_000 {
                all.forget();
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut bits = null_mut();
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bmp.is_null() || bits.is_null() { return; }
            let px = std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize);
            let pixel = |x: i32, y: i32| {
                let (white, black) = light_at(x as f32 + 0.5, y as f32 + 0.5, size, round, scale, light);
                let (white, black) = ((white * strong).min(1.0), (black * strong).min(1.0));
                let (a, c) = (1.0 - (1.0 - white) * (1.0 - black), white);
                let (a, c) = ((a * 255.0).round() as u32, (c * 255.0).round() as u32);
                a << 24 | c.min(a) * 0x0001_0101
            };
            // Between its round ends every column is the same.
            let end = (round + 7.0 * scale).ceil() as i32;
            let same = (end, w - end);
            for (y, line) in px.chunks_exact_mut(w as usize).enumerate() {
                let middle = pixel(w / 2, y as i32);
                for (x, p) in line.iter_mut().enumerate() {
                    *p = if (same.0..same.1).contains(&(x as i32)) { middle } else { pixel(x as i32, y as i32) };
                }
            }
            all.points += w * h;
            all.kept.push((key, bmp as HGDIOBJ));
        }
        let Some(p) = all.kept.iter().find(|p| p.0 == key) else { return };
        SelectObject(all.dc, p.1);
        let much = (much.min(1.0) * 255.0).round() as u8;
        GdiAlphaBlend(dc, r.left, r.top, w, h, all.dc, 0, 0, w, h, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: much, AlphaFormat: AC_SRC_ALPHA as u8 });
    });
}

/// Width, height, corners, scale, strength, and whether it is for a light ground.
type Kind = (i32, i32, i32, u32, u32, bool);
struct Pictures {
    dc: HDC,
    own: HGDIOBJ,
    kept: Vec<(Kind, HGDIOBJ)>,
    points: i32,
}
thread_local!(static PICTURES: std::cell::RefCell<Pictures> = const { std::cell::RefCell::new(Pictures { dc: null_mut(), own: null_mut(), kept: vec![], points: 0 }) });
impl Pictures {
    fn forget(&mut self) {
        unsafe { SelectObject(self.dc, self.own) }; // one that is selected is not deleted
        for (_, p) in self.kept.drain(..) {
            unsafe { DeleteObject(p) };
        }
        self.points = 0;
    }
}
impl Drop for Pictures {
    fn drop(&mut self) {
        if !self.dc.is_null() {
            self.forget();
            unsafe { DeleteDC(self.dc) };
        }
    }
}

/// Each pixel becomes the middle of those around it, along rows and then along columns.
pub fn soften(px: &mut [u32], w: usize, h: usize, by: usize) {
    let mut line = vec![];
    for (count, long, step, next) in [(h, w, 1, w), (w, h, w, 1)] {
        for n in 0..count {
            line.clear();
            line.extend((0..long).map(|i| px[n * next + i * step]));
            let (mut sum, mut many) = ([0u32; 3], 0);
            let add = |sum: &mut [u32; 3], c: u32, plus: bool| for (k, v) in sum.iter_mut().enumerate() {
                let part = c >> (8 * k) & 255;
                *v = if plus { *v + part } else { *v - part };
            };
            for c in line.iter().take(by.min(long)) {
                add(&mut sum, *c, true);
                many += 1;
            }
            for i in 0..long {
                if i + by < long {
                    add(&mut sum, line[i + by], true);
                    many += 1;
                }
                if i > by {
                    add(&mut sum, line[i - by - 1], false);
                    many -= 1;
                }
                px[n * next + i * step] = (sum[0] / many) | (sum[1] / many) << 8 | (sum[2] / many) << 16;
            }
        }
    }
}

/// A small piece of glass over what is on the screen already, such as a tip: that, made soft, under as much of `ground` as the tint of
/// the settings wants. `under` is what was there, `w` * `h` pixels.
pub fn pane(under: &mut [u32], w: usize, h: usize, by: usize, ground: u32) {
    let look = crate::home::look();
    if look.is_some_and(|l| l.blur > 0) {
        for _ in 0..3 {
            soften(under, w, h, by.max(1));
        }
    }
    let kept = u32::from(crate::frost::tinted(150));
    let own = (ground & 0xFF) << 16 | (ground & 0xFF00) | (ground >> 16 & 0xFF);
    let veil = crate::frost::veil();
    for p in under {
        let mix = |s: u32| ((((*p >> s & 255) * (255 - veil) / 255 + veil) * (255 - kept) + (own >> s & 255) * kept) / 255) << s;
        *p = mix(0) | mix(8) | mix(16);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tiles_are_as_white_as_it_was_chosen() {
        assert_eq!([0.0, 0.5, 1.0].map(|c| white_by(c, 0.1)), [0.0, 0.1, 0.3]);
        assert!(white_by(1.0, 0.5) <= 0.6, "a word on it can still be read");
    }
    #[test]
    fn the_usual_gloss_is_in_the_middle() {
        assert_eq!([0.0, 0.25, 0.5, 1.0].map(|g| strength(g, 5.0)), [0.0, 0.5, 1.0, 5.0]);
    }
    #[test]
    fn the_light_comes_from_above_on_the_left() {
        let d = std::f32::consts::FRAC_1_SQRT_2;
        let (top, left, corner, bottom, right) = (gloss(0.0, -1.0), gloss(-1.0, 0.0), gloss(-d, -d), gloss(0.0, 1.0), gloss(1.0, 0.0));
        assert!((top - left).abs() < 0.001 && (bottom - right).abs() < 0.001);
        assert!((0.33..0.37).contains(&top) && (0.6..0.64).contains(&corner) && (0.1..0.16).contains(&bottom), "{top} {corner} {bottom}");
    }
    /// By hand: what one tile costs.
    #[test]
    #[ignore]
    fn what_it_costs() {
        let t = std::time::Instant::now();
        let mut sum = 0.0;
        for _ in 0..200 {
            for y in 0..30 {
                for x in 0..44 { sum += light_at(x as f32 + 0.5, y as f32 + 0.5, (220.0, 30.0), 15.0, 1.0, false).0; }
            }
        }
        println!("{:?} for a tile ({sum})", t.elapsed() / 200);
    }
    #[test]
    fn a_pane_shows_a_little_of_what_is_behind_it() {
        let (mut light, mut dark) = (vec![0x00FF_FFFF; 300], vec![0; 300]);
        pane(&mut light, 30, 10, 2, 0x0020_2020);
        pane(&mut dark, 30, 10, 2, 0x0020_2020);
        assert!(light[155] & 255 > dark[155] & 255 && light[155] & 255 < 200 && dark[155] & 255 <= 0x20);
    }
    #[test]
    fn the_gloss_is_as_strong_along_the_whole_of_an_edge_and_gone_inside() {
        let at = |x: f32, y: f32| light_at(x, y, (200.0, 30.0), 12.0, 1.0, false).0;
        assert_eq!(at(40.5, 0.5), at(160.5, 0.5));
        assert!(at(100.5, 0.5) > 0.35 && at(100.5, 1.5) < 0.15 && at(100.5, 4.5) < 0.05, "it fades softly");
        assert_eq!(at(0.5, 0.5), 0.0, "nothing outside of a round corner");
        let dark = |x: f32, y: f32| light_at(x, y, (200.0, 30.0), 12.0, 1.0, true).1;
        assert!([(100.5, 29.5), (0.5, 15.5), (199.5, 15.5)].iter().all(|p| (dark(p.0, p.1) - dark(100.5, 0.5)).abs() < 0.001), "on a light ground the line is even");
        assert!((0..200).all(|x| (0..30).all(|y| { let (w, b) = light_at(x as f32 + 0.5, y as f32 + 0.5, (200.0, 30.0), 12.0, 1.0, true); (0.0..=1.0).contains(&w) && (0.0..=1.0).contains(&b) })));
    }
}
