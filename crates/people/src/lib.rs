//! People: bodies, clothing, belongings, and motion for riders, operators,
//! and pedestrians.
//!
//! ```no_run
//! use std::sync::Arc;
//! use rtd_people::*;
//! # fn f(up: &rtd_render::Uploader, scene: &mut rtd_render::Scene,
//! #      rider: &rtd_passengers::Rider, stop: rtd_render::Transform,
//! #      eye: glam::DVec3, dt: f32) -> anyhow::Result<()> {
//! let tailor = Tailor::new(up, &rtd_core::pack::data_dir())?;
//! let mut crowd = Crowd::new();
//!
//! // Once per person, on a worker thread.
//! let character = Arc::new(tailor.make(&Appearance::of(&rider.person)));
//! crowd.add(scene, rider.id.0, character);
//! // A passerby, one of 40 who share meshes.
//! let passerby = tailor.pick(Kind::Pedestrian, 1234, 40, 0.3);
//!
//! // Every frame.
//! let stage = Stage::of(rider, stop);
//! let cast = [Cast { id: rider.id.0, stage, floor: &|_| 0.0 }];
//! crowd.update(scene, &cast, eye, dt);
//! # Ok(())
//! # }
//! ```

mod actor;
mod acts;
mod age;
mod appearance;
mod avatar;
mod bones;
mod cage;
mod carry;
mod character;
mod chores;
mod clips;
mod cloth;
mod coat;
mod crowd;
mod data;
mod extras;
mod face;
mod fit;
mod gait;
mod hair;
mod head;
mod ik;
mod kit;
mod library;
mod luggage;
mod materials;
mod mesh;
mod noise;
mod outfit;
mod plan;
mod props;
mod shape;
mod shoes;
mod stage;
mod toddler;
mod trim;
mod wear;

pub use actor::Actor;
pub use appearance::*;
pub use bones::{BONES, Bone, Side, Skeleton, Solved};
pub use character::{Character, Tailor};
pub use crowd::{Cast, Crowd, in_bay, on_ground};
pub use props::{Joint, Model, Piece, Prop};
pub use stage::{ABOARD, Grip, SeatShape, Stage, Task, Wheel, sky_aboard};
pub use toddler::Child;

#[cfg(test)]
mod tests;
