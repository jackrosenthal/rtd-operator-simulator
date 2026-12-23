mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use common::*;
use glam::DVec3;
use rtd_core::vehicle::{Controls, Gear};
use rtd_physics::{Bus, ConstantTrack, Plane, Train};

thread_local! {
    static ALLOCATIONS: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.set(ALLOCATIONS.get() + 1);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

#[test]
fn steps_do_not_allocate() {
    let ground = Plane::default();
    let track = ConstantTrack::default();
    let mut bus = Bus::new(&spec("newflyer-xd60-9300"));
    bus.place(DVec3::ZERO, 0.0, 5.0, Gear::Drive, &ground);
    let mut train = Train::new(&spec("siemens-sd160"), 4, 0.0);
    let controls = Controls {
        throttle: 0.5,
        master: 0.5,
        doors_open: vec![true; 8],
        ..drive_controls()
    };
    let before = ALLOCATIONS.get();
    for _ in 0..240 {
        bus.step(&controls, &ground);
        train.step(&controls, &track);
    }
    assert_eq!(ALLOCATIONS.get(), before);
}
