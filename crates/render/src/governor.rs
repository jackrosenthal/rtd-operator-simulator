//! Internal resolution that keeps the GPU time of a frame within a budget.

use crate::settings::Settings;

/// Each step holds four fifths of the pixels of the one before.
const STEP: f32 = 0.894;
/// Frames to wait after a change, since timings arrive late.
const FALL: u32 = 20;
const RISE: u32 = 180;

#[derive(Default)]
pub(crate) struct Governor {
    step: i32,
    /// Average milliseconds since the last change.
    average: f32,
    frames: u32,
}

impl Governor {
    /// `spent` is the milliseconds of a recent frame, or 0 when unknown.
    pub fn scale(&mut self, s: &Settings, spent: f32) -> f32 {
        let top = s.render_scale.clamp(0.25, 1.0);
        let low = s.min_scale.clamp(0.25, top);
        if s.frame_budget <= 0.0 || spent <= 0.0 {
            return top;
        }
        self.frames += 1;
        // The first timings still belong to frames before the change.
        if self.frames <= 6 {
            self.average = spent;
        }
        self.average += (spent - self.average) * 0.08;
        let last = ((low / top).ln() / STEP.ln()).ceil() as i32;
        let (over, under) = (s.frame_budget, s.frame_budget * 0.72);
        if self.average > over && self.frames > FALL && self.step < last {
            self.step += 1;
            self.frames = 0;
        } else if self.average < under && self.frames > RISE && self.step > 0 {
            self.step -= 1;
            self.frames = 0;
        }
        self.step = self.step.clamp(0, last);
        (top * STEP.powi(self.step)).max(low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Quality;

    /// Share of the output's size after `frames` on a card which needs `full`
    /// milliseconds at the full size, and how often the size changed.
    fn run(full: f32, frames: u32) -> (f32, u32) {
        let s = Settings {
            render_scale: 1.0,
            min_scale: 0.5,
            frame_budget: 15.0,
            ..Settings::new(Quality::Low)
        };
        let mut g = Governor::default();
        let (mut scale, mut changes) = (1.0, 0);
        for _ in 0..frames {
            // Some work does not depend on the size.
            let spent = full * (0.3 + 0.7 * scale * scale);
            let new = g.scale(&s, spent);
            changes += u32::from(new != scale);
            scale = new;
        }
        (scale, changes)
    }

    #[test]
    fn settles_within_the_budget() {
        for full in [10.0, 16.0, 20.0, 25.0] {
            let (scale, changes) = run(full, 3000);
            let spent = full * (0.3 + 0.7 * scale * scale);
            assert!(spent <= 15.0, "{full}: {spent} at {scale}");
            assert!(changes <= 5, "{full}: {changes} changes");
        }
        assert_eq!(run(100.0, 3000).0, 0.5);
    }
}
