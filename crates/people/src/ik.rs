//! Limbs that reach for a point.

use glam::{Mat3, Quat, Vec3};

/// Joints of a two-bone limb, in any one space.
#[derive(Clone, Copy, Debug)]
pub struct Reach {
    /// Middle joint: the knee or the elbow.
    pub middle: Vec3,
    /// End joint, which falls short of a target out of reach.
    pub end: Vec3,
    /// Rotations of both bones from the neutral stance, where the limb hangs
    /// along -z and bends about y.
    pub upper: Quat,
    pub lower: Quat,
}

/// Bends a limb of lengths `a` and `b` from `root` toward `target`.  `bend`
/// points to where the middle joint goes, and `sign` is +1 when bending the
/// joint rotates the lower bone by a positive angle about y (knees), and -1
/// otherwise (elbows).
pub fn reach(root: Vec3, target: Vec3, a: f32, b: f32, bend: Vec3, sign: f32) -> Reach {
    let to = target - root;
    let far = (a + b) * 0.999;
    let near = (a - b).abs() + 0.02;
    let d = to.length().clamp(near, far);
    let dir = to.normalize_or(Vec3::NEG_Z);
    let out = (bend - dir * bend.dot(dir)).normalize_or(dir.any_orthonormal_vector());
    let along = (a * a + d * d - b * b) / (2.0 * d);
    let up = (a * a - along * along).max(0.0).sqrt();
    let middle = root + dir * along + out * up;
    let end = root + dir * d;
    // The hinge: a knee bends forward, with y to the left.
    let hinge = out.cross(dir).normalize() * sign;
    let turn = |bone: Vec3| {
        let z = -bone.normalize();
        let y = (hinge - z * hinge.dot(z)).normalize();
        Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z))
    };
    Reach {
        middle,
        end,
        upper: turn(middle - root),
        lower: turn(end - middle),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_the_target_with_the_joint_toward_the_bend() {
        let root = Vec3::new(0.0, 0.1, 0.9);
        for target in [
            Vec3::new(0.3, 0.1, 0.15),
            Vec3::new(-0.2, 0.25, 0.3),
            Vec3::new(0.35, -0.2, 0.75),
        ] {
            let r = reach(root, target, 0.42, 0.41, Vec3::X, 1.0);
            assert!(r.end.distance(target) < 1e-4);
            assert!((r.middle.distance(root) - 0.42).abs() < 1e-4);
            assert!((r.middle.distance(r.end) - 0.41).abs() < 1e-4);
            // The rotations carry the hanging limb to the same joints.
            let knee = root + r.upper * Vec3::new(0.0, 0.0, -0.42);
            let foot = knee + r.lower * Vec3::new(0.0, 0.0, -0.41);
            assert!(knee.distance(r.middle) < 1e-4);
            assert!(foot.distance(target) < 1e-4);
            // The knee bends the way knees do.
            let bend = r.upper.inverse() * r.lower;
            assert!(bend.y * bend.w > 0.0, "{bend}");
        }
    }

    #[test]
    fn falls_short_of_a_target_out_of_reach() {
        let r = reach(Vec3::ZERO, Vec3::X * 5.0, 0.3, 0.25, Vec3::NEG_Z, -1.0);
        assert!((r.end.length() - 0.55).abs() < 0.01);
    }
}
