//! Repeatable choices.

use std::hash::{Hash, Hasher};

pub fn hash(value: impl Hash) -> u64 {
    let mut h = rustc_hash::FxHasher::default();
    value.hash(&mut h);
    // FxHasher leaves the low bits weak.
    let x = h.finish();
    (x ^ (x >> 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 16
}

pub fn weighted<T: Copy>(hash: u64, options: &[(T, u64)]) -> Option<T> {
    let total: u64 = options.iter().map(|o| o.1).sum();
    let mut left = hash.checked_rem(total)?;
    for &(value, weight) in options {
        if left < weight {
            return Some(value);
        }
        left -= weight;
    }
    None
}
