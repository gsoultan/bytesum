//! Checks one path directly, whatever the machine would pick by itself.

use super::poly::times_x;

fn reference(state: u32, data: &[u8]) -> u32 {
    data.iter().fold(state, |s, &b| (0..8).fold(s ^ u32::from(b), |s, _| times_x(s)))
}

pub(super) fn check(update: impl Fn(u32, &[u8]) -> u32) {
    let mut data = [0u8; 9000];
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    for b in &mut data {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        *b = (seed >> 32) as u8;
    }
    // Miri is thousands of times slower, so there it gets only the lengths
    // around which the code changes what it does.
    let every = |len: &usize| {
        !cfg!(miri) || *len < 18 || [95, 96, 97, 191, 192, 255, 256, 257, 319, 320, 575, 4033].contains(len)
    };
    for len in (0..2100).chain(4000..8200).filter(every) {
        let part = &data[len % 65..][..len];
        for state in [!0, seed as u32].into_iter().take(if cfg!(miri) { 1 } else { 2 }) {
            assert_eq!(update(state, part), reference(state, part), "length {len}, state {state:#x}");
        }
    }
}
