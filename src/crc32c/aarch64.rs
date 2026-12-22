//! CRC-32C with 64-bit ARM instructions.
//!
//! The same three steps as on x86-64: `crc32cx` on one stream for short data,
//! on three streams joined with `pmull` from 96 bytes, and folding with `pmull`
//! and `eor3` from [`WIDE_FROM`] bytes.

use super::poly::{JOIN, MAX_STEPS, fold_by};
use super::portable;
use core::arch::aarch64::*;
use std::arch::is_aarch64_feature_detected;

/// Where folding overtakes the three-stream path.
const WIDE_FROM: usize = 512;

/// How many 16-byte lanes are folded side by side. Enough of them keep every
/// vector unit busy while earlier folds finish.
const LANES: usize = 12;

/// Runs `data` through the register on the fastest path this processor has.
#[inline]
pub(super) fn update(state: u32, data: &[u8]) -> u32 {
    if !is_aarch64_feature_detected!("crc") {
        return portable::update(state, data);
    }
    // `aes` is Rust's name for the feature that includes 64-bit `pmull`.
    if data.len() < 96 || !is_aarch64_feature_detected!("aes") {
        // SAFETY: the processor has the CRC instructions.
        return unsafe { serial(state, data) };
    }
    if data.len() >= WIDE_FROM && has_wide() {
        // SAFETY: the processor has everything `wide` enables.
        return unsafe { wide(state, data) };
    }
    // SAFETY: the processor has the CRC and AES instructions.
    unsafe { three_streams(state, data) }
}

/// Folding pays only where several `pmull`s can start every cycle, as on Apple's
/// processors. An Arm Neoverse server ran it slower than three streams.
///
/// `sha3` is Rust's name for the feature that includes `eor3`.
fn has_wide() -> bool {
    cfg!(target_vendor = "apple") && is_aarch64_feature_detected!("sha3")
}

/// One stream, for short data and for what the other path leaves over.
#[target_feature(enable = "crc")]
fn serial(mut state: u32, data: &[u8]) -> u32 {
    let (words, tail) = data.as_chunks::<8>();
    for word in words {
        state = __crc32cd(state, u64::from_le_bytes(*word));
    }
    let (word, tail) = tail.as_chunks::<4>();
    for word in word {
        state = __crc32cw(state, u32::from_le_bytes(*word));
    }
    for &byte in tail {
        state = __crc32cb(state, byte);
    }
    state
}

/// Three equal streams at once, joined, until fewer than 96 bytes are left.
#[target_feature(enable = "crc,neon,aes")]
fn three_streams(mut state: u32, mut data: &[u8]) -> u32 {
    loop {
        let steps = (data.len() / 96).min(MAX_STEPS);
        let Some(&(over_two, over_one)) = JOIN.get(steps.wrapping_sub(1)) else {
            return serial(state, data);
        };
        let size = steps.wrapping_mul(32);
        let Some((a, rest)) = data.split_at_checked(size) else { return serial(state, data) };
        let Some((b, rest)) = rest.split_at_checked(size) else { return serial(state, data) };
        let Some((c, rest)) = rest.split_at_checked(size) else { return serial(state, data) };
        let (mut sa, mut sb, mut sc) = (state, 0, 0);
        let blocks = a.as_chunks::<32>().0.iter().zip(b.as_chunks::<32>().0).zip(c.as_chunks::<32>().0);
        for ((a, b), c) in blocks {
            let words = a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0).zip(c.as_chunks::<8>().0);
            for ((a, b), c) in words {
                sa = __crc32cd(sa, u64::from_le_bytes(*a));
                sb = __crc32cd(sb, u64::from_le_bytes(*b));
                sc = __crc32cd(sc, u64::from_le_bytes(*c));
            }
        }
        // Two 32-bit factors have a product of at most 63 bits.
        let joined =
            vmull_p64(u64::from(sa), u64::from(over_two)) ^ vmull_p64(u64::from(sb), u64::from(over_one));
        state = __crc32cd(0, joined as u64) ^ sc;
        data = rest;
    }
}

/// `ONTO_LAST[i]` moves lane i onto the last lane. Nothing moves the last one.
static ONTO_LAST: [(u64, u64); LANES - 1] = {
    let mut table = [(0, 0); LANES - 1];
    let mut rest = table.as_mut_slice();
    while let [first, tail @ ..] = rest {
        *first = fold_by(128 * (tail.len() as u32 + 1));
        rest = tail;
    }
    table
};

/// Folds `16 * LANES` bytes at a time. Shorter data goes to `three_streams`.
#[target_feature(enable = "crc,neon,aes,sha3")]
fn wide(state: u32, data: &[u8]) -> u32 {
    let (blocks, rest) = data.as_chunks::<{ 16 * LANES }>();
    let Some((first, blocks)) = blocks.split_first() else {
        return three_streams(state, data);
    };
    let mut lanes = [vdupq_n_u64(0); LANES];
    for (lane, bytes) in lanes.iter_mut().zip(first.as_chunks::<16>().0) {
        *lane = load(bytes);
    }
    // The register so far belongs on top of the first four bytes.
    let [top, ..] = &mut lanes;
    *top = veorq_u64(*top, vcombine_u64(vcreate_u64(u64::from(state)), vcreate_u64(0)));

    let by = constants(const { fold_by(128 * LANES as u32) });
    for block in blocks {
        for (lane, bytes) in lanes.iter_mut().zip(block.as_chunks::<16>().0) {
            *lane = fold(*lane, by, load(bytes));
        }
    }

    let [moving @ .., mut last] = lanes;
    for (lane, by) in moving.into_iter().zip(&ONTO_LAST) {
        last = fold(lane, constants(*by), last);
    }
    let state = __crc32cd(0, vgetq_lane_u64::<0>(last));
    let state = __crc32cd(state, vgetq_lane_u64::<1>(last));
    three_streams(state, rest)
}

#[inline]
#[target_feature(enable = "neon")]
fn constants((low, high): (u64, u64)) -> uint64x2_t {
    vcombine_u64(vcreate_u64(low), vcreate_u64(high))
}

/// Moves `x` by the constants in `by` and adds `next`.
#[inline]
#[target_feature(enable = "neon,aes,sha3")]
fn fold(x: uint64x2_t, by: uint64x2_t, next: uint64x2_t) -> uint64x2_t {
    let low = vmull_p64(vgetq_lane_u64::<0>(x), vgetq_lane_u64::<0>(by));
    let high = vmull_high_p64(vreinterpretq_p64_u64(x), vreinterpretq_p64_u64(by));
    veor3q_u64(vreinterpretq_u64_p128(low), vreinterpretq_u64_p128(high), next)
}

#[inline]
#[target_feature(enable = "neon")]
fn load(bytes: &[u8; 16]) -> uint64x2_t {
    // SAFETY: the array is 16 readable bytes, and the load accepts any address.
    vreinterpretq_u64_u8(unsafe { vld1q_u8(bytes.as_ptr()) })
}

#[cfg(test)]
mod tests {
    use super::super::testing;
    use super::*;

    #[test]
    fn serial_path_matches_the_definition() {
        if is_aarch64_feature_detected!("crc") {
            // SAFETY: the feature was just checked.
            testing::check(|state, data| unsafe { serial(state, data) });
        } else {
            std::eprintln!("SKIPPED: no CRC instructions");
        }
    }

    #[test]
    fn three_stream_path_matches_the_definition() {
        if is_aarch64_feature_detected!("crc") && is_aarch64_feature_detected!("aes") {
            // SAFETY: the features were just checked.
            testing::check(|state, data| unsafe { three_streams(state, data) });
        } else {
            std::eprintln!("SKIPPED: no PMULL");
        }
    }

    #[test]
    fn wide_path_matches_the_definition() {
        if is_aarch64_feature_detected!("crc")
            && is_aarch64_feature_detected!("aes")
            && is_aarch64_feature_detected!("sha3")
        {
            // SAFETY: the features were just checked.
            testing::check(|state, data| unsafe { wide(state, data) });
        } else {
            std::eprintln!("SKIPPED: no EOR3");
        }
    }
}
