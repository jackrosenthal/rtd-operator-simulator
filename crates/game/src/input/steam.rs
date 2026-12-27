//! Valve's controllers, as Linux's `hid-steam` driver reports them.
//!
//! `gilrs` has no mapping for the controller from 2026, and guesses wrong: X
//! and Y trade places, and the right trackpad presses the bumpers.  Its
//! mappings for the others leave out the paddles.  So we go by the driver's
//! codes instead.

use super::binding::{Button, Paddle, Source};

const VALVE: u16 = 0x28de;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    /// From 2015, with one stick.  The right trackpad counts as a stick.
    First,
    /// The Steam Deck, and the Steam Controller from 2026.
    Later,
}

/// What a part of the controller does.  Trackpads do nothing until pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Button(Button),
    /// A trigger is a button too.
    Trigger(gilrs::Button),
    Stick(Source),
}

impl Model {
    pub fn of(pad: &gilrs::Gamepad<'_>) -> Option<Self> {
        if !cfg!(target_os = "linux") || pad.vendor_id() != Some(VALVE) {
            return None;
        }
        Self::by_product(pad.product_id()?)
    }

    /// Steam's own virtual gamepad, 11ff, passes for an Xbox controller.
    fn by_product(product: u16) -> Option<Self> {
        match product {
            0x1102 | 0x1142 => Some(Self::First),
            0x1205 | 0x1302..=0x1305 => Some(Self::Later),
            _ => None,
        }
    }

    /// The part with a code of Linux's input events: the kind of event in the
    /// upper half, and the number in the lower half.
    pub fn part(self, code: u32) -> Option<Part> {
        use gilrs::{Axis as A, Button as B};
        let pad = |b| Some(Part::Button(Button::Pad(b)));
        let paddle = |p| Some(Part::Button(Button::Paddle(p)));
        let stick = |a| Some(Part::Stick(Source::Pad(a)));
        match (code >> 16, code & 0xffff) {
            (1, 0x130) => pad(B::South),
            (1, 0x131) => pad(B::East),
            (1, 0x133) => pad(B::West),
            (1, 0x134) => pad(B::North),
            (1, 0x136) => pad(B::LeftTrigger),
            (1, 0x137) => pad(B::RightTrigger),
            (1, 0x13a) => pad(B::Select),
            (1, 0x13b) => pad(B::Start),
            (1, 0x13c) => pad(B::Mode),
            (1, 0x13d) => pad(B::LeftThumb),
            (1, 0x13e) => pad(B::RightThumb),
            (1, 0x220) => pad(B::DPadUp),
            (1, 0x221) => pad(B::DPadDown),
            (1, 0x222) => pad(B::DPadLeft),
            (1, 0x223) => pad(B::DPadRight),
            (1, 0x224) => paddle(Paddle::L4),
            (1, 0x225) => paddle(Paddle::R4),
            (1, 0x226) => paddle(Paddle::L5),
            (1, 0x227) => paddle(Paddle::R5),
            // On the first model, a mere touch gives the codes of the presses.
            (1, 0x121) if self == Self::Later => paddle(Paddle::LeftPad),
            (1, 0x122) if self == Self::Later => paddle(Paddle::RightPad),
            (1, 0x126) => paddle(Paddle::Quick),
            (3, 0x00) => stick(A::LeftStickX),
            (3, 0x01) => stick(A::LeftStickY),
            (3, 0x03) => stick(A::RightStickX),
            (3, 0x04) => stick(A::RightStickY),
            (3, 0x14) => Some(Part::Trigger(B::RightTrigger2)),
            (3, 0x15) => Some(Part::Trigger(B::LeftTrigger2)),
            // Among the rest are the switches at the end of the triggers'
            // travel, which would drop a pedal to zero on their way up.
            _ => None,
        }
    }

    /// Whether the driver keeps the controller to itself, as a mouse and a
    /// keyboard, until the player holds the Menu button.
    pub fn may_sleep(self) -> bool {
        self == Self::Later
            && std::fs::read_to_string("/sys/module/hid_steam/parameters/lizard_mode")
                .is_ok_and(|s| s.trim() == "Y")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: u32 = 1 << 16;
    const ABS: u32 = 3 << 16;

    #[test]
    fn letters_match_the_print_on_the_buttons() {
        let label = |code| match Model::Later.part(KEY | code) {
            Some(Part::Button(b)) => b.label(),
            p => panic!("{code:x} gives {p:?}"),
        };
        let all = [0x130, 0x131, 0x133, 0x134].map(label);
        assert_eq!(all, ["A", "B", "X", "Y"]);
    }

    #[test]
    fn touching_a_trackpad_does_nothing() {
        for axis in 0x10..=0x13 {
            assert_eq!(Model::Later.part(ABS | axis), None);
        }
        for touch in [0x121, 0x122] {
            assert_eq!(Model::First.part(KEY | touch), None);
        }
    }

    #[test]
    fn only_the_analog_half_of_a_trigger_counts() {
        for end in [0x138, 0x139] {
            assert_eq!(Model::Later.part(KEY | end), None);
        }
        let left = Part::Trigger(gilrs::Button::LeftTrigger2);
        assert_eq!(Model::Later.part(ABS | 0x15), Some(left));
    }

    #[test]
    fn steams_virtual_gamepad_keeps_its_own_mapping() {
        assert_eq!(Model::by_product(0x1304), Some(Model::Later));
        assert_eq!(Model::by_product(0x11ff), None);
    }
}
