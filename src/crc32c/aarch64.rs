//! CRC-32C with 64-bit ARM instructions.
//!
//! The same two steps as on x86-64: `crc32cx` on one stream for short data,
//! and on three streams joined with `pmull` from 96 bytes.

use super::poly::{JOIN, MAX_STEPS};
use super::portable;
use core::arch::aarch64::*;
use std::arch::is_aarch64_feature_detected;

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
    // SAFETY: the processor has the CRC and AES instructions.
    unsafe { three_streams(state, data) }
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
}
