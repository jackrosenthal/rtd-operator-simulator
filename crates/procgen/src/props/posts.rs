//! Sign posts and signals for people, from `assets/scenery/sign-posts.toml`.

use std::sync::LazyLock;

use glam::{Vec2, Vec3};
use rtd_core::assets;
use rtd_core::geo::{TileId, project};
use rtd_core::world::RoadClass;
use serde::Deserialize;

use super::Site;
use super::items::galvanized;
use super::regulatory::{self, Regulatory};
use super::signals::{compass, walk};
use crate::kit::Frame;

/// The file explains the fields.
#[derive(Deserialize)]
struct Post {
    at: [f64; 2],
    #[serde(default)]
    facing: f32,
    #[serde(default)]
    signs: Vec<Regulatory>,
    #[serde(default)]
    back: Vec<Regulatory>,
    #[serde(default)]
    walk: Vec<f32>,
    /// Hangs on something else.
    #[serde(default)]
    hung: bool,
}

fn posts() -> &'static [Post] {
    #[derive(Deserialize)]
    struct File {
        post: Vec<Post>,
    }
    static POSTS: LazyLock<Vec<Post>> = LazyLock::new(|| {
        let file: File = assets::load("scenery/sign-posts.toml").expect("shipped posts are valid");
        file.post
    });
    &POSTS
}

pub(super) fn build(s: &mut Site) {
    /// Meters from the ground to the lowest sign.
    const CLEAR: f32 = 2.1;
    for post in posts() {
        let p = project(post.at[0], post.at[1]);
        if TileId::containing(p) != s.input.tile.id {
            continue;
        }
        let q = p.as_vec2();
        let Some(street) = s.streets.nearest(q, 60.0, |c| c <= RoadClass::Busway) else {
            continue;
        };
        let at = q.extend(s.ground(q, street.z));
        let o = s.local(at);
        let tall = |signs: &[Regulatory]| signs.iter().map(|s| s.height() + 0.04).sum::<f32>();
        let stack = tall(&post.signs).max(tall(&post.back));
        let steel = galvanized();
        if !post.walk.is_empty() {
            for (b, sides) in [(&mut s.near, 10), (&mut s.far, 4)] {
                b.tube(steel, o, o + Vec3::Z * 0.25, 0.2, 0.16, 4, true);
                b.tube(steel, o, o + Vec3::Z * 3.2, 0.055, 0.055, sides, true);
            }
        } else if !post.hung {
            let f = Frame::facing(o, compass(post.facing).to_angle());
            for b in [&mut s.near, &mut s.far] {
                let top = CLEAR + stack;
                b.bar(steel, &f, -0.03, 0.03, 0.0, top, -0.03, 0.03, 0);
            }
        }
        for (signs, way) in [(&post.signs, 1.0), (&post.back, -1.0)] {
            let out: Vec2 = compass(post.facing) * way;
            let gap = if post.hung { 0.3 } else { 0.045 };
            let mut z = CLEAR + stack;
            for &sign in signs {
                let c = o + out.extend(0.0) * gap + Vec3::Z * (z - sign.height() / 2.0);
                let f = Frame::facing(c, out.to_angle());
                for b in [&mut s.near, &mut s.far] {
                    regulatory::draw(b, &s.lib.palette, &f, sign);
                }
                z -= sign.height() + 0.04;
            }
        }
        for &way in &post.walk {
            walk(s, at - Vec3::Z * 0.1, compass(way), street.edge);
        }
    }
}
