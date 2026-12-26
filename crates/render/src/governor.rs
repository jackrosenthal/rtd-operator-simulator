//! Internal resolution that keeps the GPU time of a frame within a budget.

use crate::settings::Settings;

/// Each step holds nine tenths of the pixels of the one before.
const STEP: f32 = 0.95;
/// Frames to wait after a change, since timings arrive late, and since each
/// change shows.
const FALL: u32 = 45;
/// Times the budget which a rise may reach.
const ROOM: f32 = 0.8;
/// Frames in a row with room for a rise before the size rises.
const RISE: u32 = 900;
/// Times the budget below which there is much room, and the frames in a row
/// for that.
const MUCH: f32 = 0.65;
const SOON: u32 = 240;
/// Times the budget which counts as far over, and the frames to bear that
/// before one larger change.
const FAR: f32 = 1.25;
const BEAR: u32 = 15;
/// Share of the time which does not depend on the resolution, at most.
const FIXED: f32 = 0.4;
/// Most times that the waits for a rise double.
const PATIENCE: u32 = 4;

#[derive(Default)]
pub(crate) struct Governor {
    step: i32,
    /// Average milliseconds since the last change.
    average: f32,
    frames: u32,
    /// Frames in a row for which the average was far over the budget.
    far: u32,
    /// Frames in a row with room for a rise, and with much room.
    room: u32,
    much: u32,
    /// Whether the last change was a rise.
    rose: bool,
    /// Times that the waits for a rise double, since a rise did not last.
    patience: u32,
}

impl Governor {
    /// Largest scale that [`Self::scale`] returns.
    pub fn top(s: &Settings) -> f32 {
        s.render_scale.clamp(0.25, 1.0)
    }

    /// `spent` is the milliseconds of a recent frame, or 0 when unknown.
    pub fn scale(&mut self, s: &Settings, spent: f32) -> f32 {
        let top = Self::top(s);
        let low = s.min_scale.clamp(0.25, top);
        if s.frame_budget <= 0.0 || spent <= 0.0 {
            return top;
        }
        // One long frame, e.g., while a file loads, says little about the next.
        let spent = spent.min(3.0 * s.frame_budget);
        self.frames += 1;
        // The first timings still belong to frames before the change.
        if self.frames <= 6 {
            self.average = spent;
        }
        self.average += (spent - self.average) * 0.08;
        let last = ((low / top).ln() / STEP.ln()).ceil() as i32;
        self.step = self.step.clamp(0, last);
        let over = self.average / s.frame_budget;
        // Time as a share of the budget after `by` steps up, at most.
        let risen = |by: i32| over / STEP.powi(2 * by);
        let count = |frames: u32, on: bool| if on { frames + 1 } else { 0 };
        let settled = self.frames > 6;
        self.far = count(self.far, settled && over > FAR);
        self.room = count(self.room, settled && risen(1) < ROOM);
        self.much = count(self.much, settled && over < MUCH);
        let far = self.far >= BEAR;
        let much = self.much > SOON << self.patience;
        if over > 1.0 && (far || self.frames > FALL) && self.step < last {
            if self.rose {
                self.patience = (self.patience + 2).min(PATIENCE);
            }
            let by = if far {
                let share = |by: i32| FIXED + (1.0 - FIXED) * STEP.powi(2 * by);
                let most = last - self.step;
                (1..most).find(|&n| share(n) * over <= 0.92).unwrap_or(most)
            } else if over > 1.02 {
                2
            } else {
                1
            };
            self.change((self.step + by).min(last));
        } else if self.step > 0 && (much || self.room > RISE << self.patience) {
            if self.rose {
                self.patience = self.patience.saturating_sub(1);
            }
            let by = if much && risen(2) < ROOM { 2 } else { 1 };
            self.change((self.step - by).max(0));
        }
        (top * STEP.powi(self.step)).max(low)
    }

    fn change(&mut self, step: i32) {
        self.rose = step < self.step;
        self.step = step;
        self.frames = 0;
        self.far = 0;
        self.room = 0;
        self.much = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Quality;

    /// Share of the output's size after `frames` on a card which needs `full`
    /// milliseconds at the full size in a frame, and how often the size
    /// changed.
    fn run(full: impl Fn(u32) -> f32, frames: u32) -> (f32, u32) {
        let s = Settings {
            render_scale: 1.0,
            min_scale: 0.5,
            frame_budget: 15.0,
            ..Settings::new(Quality::Low)
        };
        let mut g = Governor::default();
        let (mut scale, mut changes) = (1.0, 0);
        for i in 0..frames {
            // Some work does not depend on the size.
            let spent = full(i) * (0.3 + 0.7 * scale * scale);
            let new = g.scale(&s, spent);
            changes += u32::from(new != scale);
            scale = new;
        }
        (scale, changes)
    }

    #[test]
    fn settles_within_the_budget() {
        for full in [10.0, 16.0, 20.0, 25.0] {
            let (scale, changes) = run(|_| full, 3000);
            let spent = full * (0.3 + 0.7 * scale * scale);
            assert!(spent <= 15.0, "{full}: {spent} at {scale}");
            assert!(changes <= 6, "{full}: {changes} changes");
        }
        assert_eq!(run(|_| 100.0, 3000).0, 0.5);
    }

    #[test]
    fn swings_seldom_change_the_size() {
        // Busier and quieter streets in turns, for ten minutes.
        let full = |i: u32| {
            if (i / 1200).is_multiple_of(2) {
                16.0
            } else {
                12.0
            }
        };
        let (_, changes) = run(full, 36_000);
        assert!(changes <= 6, "{changes} changes");
    }

    #[test]
    fn a_sudden_load_falls_within_a_second() {
        let load = |i: u32| if i < 600 { 12.0 } else { 25.0 };
        let (scale, changes) = run(load, 635);
        assert!(25.0 * (0.3 + 0.7 * scale * scale) <= 15.0, "{scale}");
        assert!(changes <= 2, "{changes} changes");
    }

    #[test]
    fn full_size_returns_within_a_minute_at_30_fps() {
        let load = |i: u32| if i < 1200 { 25.0 } else { 10.0 };
        assert!(run(load, 1200).0 < 0.7);
        assert_eq!(run(load, 3000).0, 1.0);
    }

    #[test]
    fn single_long_frames_keep_the_size() {
        let (_, changes) = run(|i| if i % 200 == 100 { 1000.0 } else { 12.0 }, 6000);
        assert_eq!(changes, 0);
    }
}
