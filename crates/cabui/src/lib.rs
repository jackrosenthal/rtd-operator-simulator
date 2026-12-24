//! Cab displays drawn to RGBA images: the INIT operator terminal, Justride
//! validator, farebox, LED signs, dashboard displays, and train cab screens.
//!
//! Every display implements [`Device`].  Each frame, the game fills one
//! [`DeviceInput`], updates the devices, forwards touches in image pixels,
//! drains [`Event`]s, and uploads the images which `draw` reports as changed.
//! `luminance` is separate from the image, so that dimming a screen needs no
//! upload.

mod dash;
mod dots;
mod event;
mod farebox;
mod gfx;
mod input;
pub mod light_rail;
pub mod rail;
pub mod signs;
mod terminal;
mod ticket;
mod validator;

pub use dash::{Cluster, ClusterInput, ShiftSelector, Telltale};
pub use dots::Dots;
pub use event::{Event, FareClass, Request, Sound};
pub use farebox::{Farebox, FareboxKey};
pub use gfx::Image;
pub use input::{
    Block, DeviceInput, FareLevel, FareResult, Maneuver, Occurrence, Operator, PrinterState,
    Progress, Radio, Ribbon, SignInput, StopPlan, TicketFace, TicketKind, TripPlan, Turn,
    fare_messages, radio_route,
};
pub use terminal::{Canned, LogOn, Terminal};
pub use ticket::PaperTicket;
pub use validator::{Validator, ValidatorLights};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Digit(u8),
    /// One character left on the terminal, and `*` on the farebox.
    Star,
    Hash,
    Enter,
    Up,
    Down,
    Back,
}

pub trait Device {
    /// Pixels of the image which `draw` fills.
    fn size(&self) -> (u32, u32);

    /// `dt` is in seconds.
    fn update(&mut self, input: &DeviceInput, dt: f32);

    /// A finger lands on the screen, in image pixels.
    fn touch(&mut self, _x: f32, _y: f32) {}

    /// The finger lifts.
    fn release(&mut self) {}

    fn key(&mut self, _key: Key) {}

    /// Redraws when the content changed since the previous call, and reports
    /// whether the image changed.  `image` must have the device's `size`.
    fn draw(&mut self, image: &mut Image) -> bool;

    /// Brightness of white, in candelas per square meter.
    fn luminance(&self) -> f32;

    /// Takes the events since the previous call.
    fn events(&mut self) -> Vec<Event> {
        Vec::new()
    }

    /// A blank image of the right size.
    fn image(&self) -> Image {
        let (w, h) = self.size();
        Image::new(w, h).expect("device sizes are nonzero")
    }
}
