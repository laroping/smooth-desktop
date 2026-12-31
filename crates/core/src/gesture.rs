//! Multi-finger Precision Touchpad gesture recognition (3-finger and 4-finger swipes and taps).

/// Direction of a multi-finger swipe.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// Recognized multi-finger touchpad gesture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// 3- or 4-finger swipe in a cardinal direction.
    Swipe(u8, Dir),
    /// Quick 3- or 4-finger tap.
    Tap(u8),
}

const SWIPE_THRESHOLD: f32 = 0.11;
const TAP_MAX_TRAVEL: f32 = 0.045;
const TAP_MAX_MS: u64 = 300;
const COOLDOWN_MS: u64 = 250;

/// Stateful recognizer that turns normalized touchpad contact frames into discrete gestures.
#[derive(Debug, Default)]
pub struct Recognizer {
    active: bool,
    max_fingers: u8,
    start_ms: u64,
    anchor: Option<(f32, f32)>,
    max_travel: f32,
    fired_swipe: bool,
    cooldown_until: u64,
}

impl Recognizer {
    /// Feed one contact frame with `fingers` active touches and their normalized centroid (`0.0..=1.0`).
    pub fn feed(&mut self, fingers: u8, avg_x: f32, avg_y: f32, now_ms: u64) -> Option<Gesture> {
        if fingers == 0 {
            let tap = if self.active
                && !self.fired_swipe
                && matches!(self.max_fingers, 3 | 4)
                && now_ms >= self.cooldown_until
                && now_ms.saturating_sub(self.start_ms) <= TAP_MAX_MS
                && self.max_travel <= TAP_MAX_TRAVEL
            {
                self.cooldown_until = now_ms + COOLDOWN_MS;
                Some(Gesture::Tap(self.max_fingers))
            } else {
                None
            };
            self.active = false;
            self.max_fingers = 0;
            self.anchor = None;
            self.max_travel = 0.0;
            self.fired_swipe = false;
            return tap;
        }

        if !self.active {
            self.active = true;
            self.start_ms = now_ms;
            self.max_fingers = fingers;
            self.max_travel = 0.0;
            self.fired_swipe = false;
            self.anchor = matches!(fingers, 3 | 4).then_some((avg_x, avg_y));
            return None;
        }

        if fingers > self.max_fingers {
            // Finger count is still ramping up (e.g. 1 -> 2 -> 3 while landing); re-anchor.
            self.max_fingers = fingers;
            self.max_travel = 0.0;
            self.anchor = matches!(fingers, 3 | 4).then_some((avg_x, avg_y));
            return None;
        }

        if fingers == self.max_fingers && matches!(fingers, 3 | 4) {
            let (ax, ay) = *self.anchor.get_or_insert((avg_x, avg_y));
            let dx = avg_x - ax;
            let dy = avg_y - ay;
            let dist = dx.hypot(dy);
            if dist > self.max_travel {
                self.max_travel = dist;
            }
            if !self.fired_swipe && now_ms >= self.cooldown_until && (dx.abs() >= SWIPE_THRESHOLD || dy.abs() >= SWIPE_THRESHOLD) {
                let dir = if dx.abs() >= dy.abs() {
                    if dx > 0.0 { Dir::Right } else { Dir::Left }
                } else if dy > 0.0 {
                    Dir::Down
                } else {
                    Dir::Up
                };
                self.fired_swipe = true;
                self.cooldown_until = now_ms + COOLDOWN_MS;
                return Some(Gesture::Swipe(fingers, dir));
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_finger_swipes_with_landing_ramp_fire_once() {
        let mut r = Recognizer::default();
        assert_eq!(r.feed(1, 0.50, 0.50, 10), None);
        assert_eq!(r.feed(2, 0.50, 0.50, 20), None);
        assert_eq!(r.feed(3, 0.50, 0.50, 30), None);
        assert_eq!(r.feed(3, 0.50, 0.44, 50), None);
        assert_eq!(r.feed(3, 0.50, 0.37, 70), Some(Gesture::Swipe(3, Dir::Up)));
        // Continued motion and lifting fingers do not re-fire or emit a tap.
        assert_eq!(r.feed(3, 0.50, 0.25, 90), None);
        assert_eq!(r.feed(2, 0.50, 0.25, 100), None);
        assert_eq!(r.feed(0, 0.0, 0.0, 120), None);
    }

    #[test]
    fn four_finger_horizontal_swipes() {
        let mut r = Recognizer::default();
        assert_eq!(r.feed(4, 0.50, 0.50, 1000), None);
        assert_eq!(r.feed(4, 0.65, 0.51, 1040), Some(Gesture::Swipe(4, Dir::Right)));
        assert_eq!(r.feed(0, 0.0, 0.0, 1080), None);

        assert_eq!(r.feed(4, 0.50, 0.50, 1500), None);
        assert_eq!(r.feed(4, 0.35, 0.49, 1540), Some(Gesture::Swipe(4, Dir::Left)));
        assert_eq!(r.feed(0, 0.0, 0.0, 1580), None);
    }

    #[test]
    fn three_and_four_finger_taps() {
        let mut r = Recognizer::default();
        assert_eq!(r.feed(3, 0.50, 0.50, 100), None);
        assert_eq!(r.feed(3, 0.51, 0.51, 150), None);
        assert_eq!(r.feed(0, 0.0, 0.0, 200), Some(Gesture::Tap(3)));

        // Slow hold (> 300 ms) is not a tap.
        assert_eq!(r.feed(4, 0.50, 0.50, 1000), None);
        assert_eq!(r.feed(0, 0.0, 0.0, 1400), None);

        // Quick 4-finger tap fires.
        assert_eq!(r.feed(4, 0.50, 0.50, 2000), None);
        assert_eq!(r.feed(0, 0.0, 0.0, 2120), Some(Gesture::Tap(4)));
    }

    #[test]
    fn one_and_two_finger_touches_never_fire() {
        let mut r = Recognizer::default();
        for fingers in [1, 2] {
            assert_eq!(r.feed(fingers, 0.2, 0.2, 100), None);
            assert_eq!(r.feed(fingers, 0.8, 0.8, 150), None);
            assert_eq!(r.feed(0, 0.0, 0.0, 180), None);
        }
    }
}
