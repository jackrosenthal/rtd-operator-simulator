//! Island Kingdom, the water park along Speer Boulevard.

use glam::{Vec2, Vec3};

use super::{Park, strut};
use crate::landmarks::Stage;

/// Trough or tube through places in the world, falling from the first height
/// to the second.
struct Slide {
    color: u32,
    /// Radius, and whether the slide is an open trough.
    size: (f32, bool),
    z: [f32; 2],
    line: &'static [(f32, f32)],
}

const SLIDES: &[Slide] = &[
    // Splashdown.
    Slide {
        color: 0xc4686a,
        size: (1.75, true),
        z: [23.5, 2.0],
        line: &[
            (-882.0, -155.0),
            (-889.0, -158.0),
            (-897.0, -162.0),
            (-901.0, -169.0),
            (-898.0, -175.0),
            (-890.0, -176.0),
            (-882.0, -176.0),
            (-876.0, -181.0),
            (-876.0, -189.0),
            (-884.0, -194.0),
            (-892.0, -199.0),
            (-902.0, -203.0),
            (-911.0, -205.0),
            (-914.0, -211.0),
            (-910.0, -218.0),
            (-905.0, -226.0),
            (-902.0, -234.0),
            (-893.0, -236.0),
            (-885.0, -233.0),
            (-883.0, -226.0),
            (-886.0, -218.0),
            (-884.0, -212.0),
            (-872.0, -205.0),
        ],
    },
    // Slidezilla.
    Slide {
        color: 0x3c62a8,
        size: (2.2, false),
        z: [18.0, 2.0],
        line: &[
            (-1046.0, -232.0),
            (-1052.0, -220.0),
            (-1060.0, -216.0),
            (-1069.0, -219.0),
            (-1071.0, -228.0),
            (-1064.0, -234.0),
            (-1056.0, -231.0),
            (-1057.0, -223.0),
            (-1067.0, -213.0),
            (-1078.0, -210.0),
        ],
    },
    // Cannonball Falls.
    Slide {
        color: 0x4a9a50,
        size: (0.85, false),
        z: [10.5, 1.2],
        line: &[
            (-1024.0, -218.0),
            (-1026.0, -208.0),
            (-1022.0, -199.0),
            (-1015.0, -197.0),
            (-1012.0, -203.0),
            (-1018.0, -207.0),
            (-1016.0, -214.0),
            (-1008.0, -216.0),
            (-1003.0, -209.0),
            (-1009.0, -205.0),
            (-1012.0, -212.0),
            (-1006.0, -220.0),
            (-999.0, -217.0),
        ],
    },
    Slide {
        color: 0x6b4a98,
        size: (0.85, false),
        z: [10.5, 1.2],
        line: &[
            (-1027.0, -224.0),
            (-1030.0, -234.0),
            (-1025.0, -240.0),
            (-1021.0, -233.0),
            (-1014.0, -227.0),
            (-1008.0, -232.0),
            (-1002.0, -238.0),
            (-1000.0, -230.0),
            (-1006.0, -224.0),
            (-998.0, -221.0),
        ],
    },
    Slide {
        color: 0xd88c48,
        size: (0.85, false),
        z: [10.0, 1.2],
        line: &[
            (-1024.0, -225.0),
            (-1022.0, -233.0),
            (-1016.0, -233.0),
            (-1012.0, -229.0),
            (-1006.0, -233.0),
            (-1001.0, -240.0),
            (-994.0, -238.0),
            (-993.0, -231.0),
            (-990.0, -226.0),
        ],
    },
    // Tube Top.
    Slide {
        color: 0xd9789a,
        size: (1.2, false),
        z: [9.5, 1.2],
        line: &[
            (-1034.0, -187.0),
            (-1045.0, -189.0),
            (-1046.0, -192.0),
            (-1043.0, -195.0),
            (-1040.0, -192.0),
            (-1043.0, -188.0),
            (-1051.0, -196.0),
            (-1049.0, -200.0),
            (-1045.0, -197.0),
            (-1050.0, -195.0),
            (-1056.0, -201.0),
            (-1051.0, -204.0),
            (-1037.0, -198.0),
        ],
    },
];

/// Points on a smooth curve through `line`, `n` in each part.
fn smooth(line: &[Vec3], n: u32) -> Vec<Vec3> {
    let at = |i: isize| line[i.clamp(0, line.len() as isize - 1) as usize];
    let mut out = Vec::new();
    for i in 0..line.len() as isize - 1 {
        let [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
        for k in 0..n {
            let t = k as f32 / n as f32;
            let p = b * 2.0
                + (c - a) * t
                + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t * t
                + (b * 3.0 - a - c * 3.0 + d) * t * t * t;
            out.push(p * 0.5);
        }
    }
    out.push(at(line.len() as isize - 1));
    out
}

pub fn island_kingdom(park: &mut Park) {
    for slide in SLIDES {
        let ground = park.on(slide.line[0].0, slide.line[0].1).z;
        let n = slide.line.len() as f32 - 1.0;
        let line: Vec<Vec3> = slide
            .line
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                let z = slide.z[0] + (slide.z[1] - slide.z[0]) * i as f32 / n;
                park.at(x, y).extend(ground + z)
            })
            .collect();
        let (r, open) = slide.size;
        park.piece([130.0, 500.0], |s| {
            let paint = s.paint(slide.color);
            let (parts, sides) = if s.near() {
                (6, 10)
            } else if s.far() {
                (2, 4)
            } else {
                (3, 6)
            };
            let path = smooth(&line, parts);
            if open {
                trough(s, slide.color, &path, r);
            } else {
                s.b.pipe(paint, &path, r, sides);
            }
            let steel = s.paint(0xb9bec0);
            for p in path.iter().step_by(parts as usize) {
                let g = s.ground(p.truncate());
                if p.z - g > 2.5 {
                    let k = if s.far() { 0.32 } else { 0.22 };
                    strut(s, steel, p.with_z(g), *p - Vec3::Z * r * 0.6, k);
                }
            }
        });
    }
    // Stair towers.
    let towers = [
        (-879.0, -153.0, 24.5, 5.0),
        (-1026.0, -221.0, 11.0, 7.0),
        (-1036.0, -184.0, 10.5, 6.0),
        (-1046.0, -234.0, 18.5, 6.0),
        (-919.0, -99.0, 19.0, 6.0),
    ];
    for (x, y, h, w) in towers {
        let c = park.on(x, y);
        park.piece([130.0, 500.0], |s| {
            let steel = s.paint(0x8d9498);
            let deck = s.matte(0x9a8a74);
            let r = if s.far() { 0.3 } else { 0.14 };
            let corner = |i: usize, z: f32| {
                let [x, y] = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]][i % 4];
                c + Vec3::new(x * w, y * w, z)
            };
            let floors = if s.far() { 2 } else { (h / 3.2) as u32 };
            for i in 0..4 {
                strut(s, steel, corner(i, 0.0), corner(i, h + 2.4), r);
                for j in 0..floors {
                    let z = |j: u32| h * j as f32 / floors as f32;
                    strut(s, steel, corner(i, z(j)), corner(i + 1, z(j + 1)), r * 0.7);
                }
            }
            for j in 1..=floors {
                if s.far() && j < floors {
                    continue;
                }
                let z = h * j as f32 / floors as f32;
                s.b.cuboid(deck, corner(0, z - 0.2), corner(2, z));
            }
            let roof = s.paint(0x5f7f8a);
            s.b.cuboid(roof, corner(0, h + 2.4), corner(2, h + 2.6));
        });
    }
    // Racing slides, one color for each lane.
    let (from, to) = (park.on(-920.0, -101.0), park.on(-989.0, -142.0));
    park.piece([130.0, 500.0], |s| {
        let across = (to - from).cross(Vec3::Z).normalize_or(Vec3::X);
        let lanes = [0xd8443c, 0xe8a53a, 0xe8d23c, 0x4fae4a, 0x3a76c4, 0x7a4aa8];
        for (i, color) in lanes.into_iter().enumerate() {
            let skin = s.paint(color);
            let d = across * (i as f32 - 2.5) * 1.3;
            let h = [17.0, 12.5, 8.0, 7.0, 3.0, 0.8, 0.6];
            let point = |j: usize| from.lerp(to, j as f32 / 6.0) + d + Vec3::Z * h[j];
            for j in 0..6 {
                let (a, b) = (point(j), point(j + 1));
                let w = across * 0.6;
                s.b.quad(skin, [a + w, a - w, b - w, b + w]);
                s.b.quad(skin, [b + w, b - w, a - w, a + w]);
            }
        }
        let steel = s.paint(0x8d9498);
        for j in 1..5 {
            for k in [-3.5, 3.5] {
                let foot = from.lerp(to, j as f32 / 6.0) + across * k;
                let h = [17.0, 12.5, 8.0, 7.0, 3.0][j];
                strut(s, steel, foot, foot + Vec3::Z * h, 0.16);
            }
        }
    });
}

/// Open half pipe.
fn trough(s: &mut Stage, color: u32, path: &[Vec3], r: f32) {
    let skin = s.paint(color);
    let sides = if s.near() { 8 } else { 4 };
    let ring = |i: usize| {
        let a = path[i.saturating_sub(1)];
        let b = path[(i + 1).min(path.len() - 1)];
        let across = (b - a).cross(Vec3::Z).normalize_or(Vec3::X);
        move |k: u32, w: f32| {
            let v = Vec2::from_angle(-std::f32::consts::PI * k as f32 / sides as f32);
            path[i] + across * v.x * w + Vec3::Z * v.y * w * 0.75
        }
    };
    for i in 0..path.len() - 1 {
        let (a, b) = (ring(i), ring(i + 1));
        for k in 0..sides {
            s.b.quad(skin, [a(k, r), a(k + 1, r), b(k + 1, r), b(k, r)]);
            let w = r - 0.08;
            s.b.quad(skin, [b(k, w), b(k + 1, w), a(k + 1, w), a(k, w)]);
        }
    }
}
