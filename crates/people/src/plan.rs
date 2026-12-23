//! What the body means to do, as numbers that ease from one act to the next.

use bytemuck::{Pod, Zeroable};

/// Angles in radians, and lengths in shares of the arm unless noted.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Arm {
    /// 1 leaves the arm to recorded motion, and 0 follows the angles below.
    pub free: f32,
    /// Forward, sideways, and inward turns at the shoulder.
    pub raise: f32,
    pub out: f32,
    pub spin: f32,
    pub elbow: f32,
    /// Palm turned down, from thumb forward.
    pub pronate: f32,
    pub wrist: f32,
    /// 0 follows the angles above, and 1 puts the fist at `reach`: from the
    /// shoulder, in the chest's axes.
    pub hold: f32,
    pub reach: [f32; 3],
    /// Directions of the fingers and the thumb, in the chest's axes.
    pub fingers: [f32; 3],
    pub thumb: [f32; 3],
    /// Rests the hand on the thigh, from 0 on top to 1 between the thighs.
    pub rest: f32,
    pub lap: f32,
    /// Closes the hand around a bar through `at`, in the frame's axes.
    pub grip: f32,
    pub at: [f32; 3],
    pub bar: [f32; 3],
    /// Elbow away from the body: 0 hangs, 1 points out.
    pub flare: f32,
    /// Thumb to little finger: 0 straight, 1 a fist.
    pub curl: [f32; 5],
    pub spread: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub(crate) struct Plan {
    /// 0 stands, 1 sits.
    pub sit: f32,
    /// Feet ahead of the person's position, in meters.
    pub ahead: f32,
    /// Bend of the knees while standing, in meters.
    pub crouch: f32,
    /// Hips: lean forward, left, and turn left.
    pub lean: f32,
    pub side: f32,
    pub twist: f32,
    /// Upper back: slump, bend left, and turn left.
    pub hunch: f32,
    pub bend: f32,
    pub turn: f32,
    /// Down, left, and tilted left.
    pub nod: f32,
    pub look: f32,
    pub tilt: f32,
    /// Shoulders toward the ears, in radians.
    pub shrug: f32,
    /// Weight toward the front and the left foot, in meters.
    pub shift: [f32; 2],
    /// Feet apart, and left foot ahead, in meters.
    pub stance: f32,
    pub stagger: f32,
    /// Knees apart when seated.
    pub splay: f32,
    /// Lifts in meters.
    pub heels: [f32; 2],
    /// 1 sends the foot out ahead, off the floor.
    pub kick: [f32; 2],
    /// 0 upright, 1 lying on the floor.
    pub lie: f32,
    pub arms: [Arm; 2],
}

pub(crate) const FLOATS: usize = size_of::<Plan>() / 4;

impl Plan {
    fn floats(&self) -> &[f32; FLOATS] {
        bytemuck::cast_ref(self)
    }
}

/// A plan that chases another with critical damping.
#[derive(Clone, Debug)]
pub(crate) struct Eased {
    pub now: Plan,
    speed: [f32; FLOATS],
}

impl Eased {
    pub fn new(plan: Plan) -> Self {
        Self {
            now: plan,
            speed: [0.0; FLOATS],
        }
    }

    /// `rate` is the stiffness in 1/s: 6 drifts, and 16 snaps.
    pub fn chase(&mut self, goal: &Plan, rate: f32, dt: f32) {
        // A hand which starts to reach starts from where the hand is.
        for (a, g) in self.now.arms.iter_mut().zip(&goal.arms) {
            if a.hold < 0.02 && g.hold > 0.0 {
                a.reach = g.reach;
                a.fingers = g.fingers;
                a.thumb = g.thumb;
            }
            if a.grip < 0.02 && g.grip > 0.0 {
                a.at = g.at;
                a.bar = g.bar;
            }
        }
        let decay = (-rate * dt).exp();
        let now: &mut [f32; FLOATS] = bytemuck::cast_mut(&mut self.now);
        for ((x, v), g) in now.iter_mut().zip(&mut self.speed).zip(goal.floats()) {
            let j0 = *x - g;
            let j1 = *v + j0 * rate;
            *x = g + (j0 + j1 * dt) * decay;
            *v = (*v - j1 * rate * dt) * decay;
        }
    }
}
