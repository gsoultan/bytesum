//! CRC-32C with x86-64 instructions.
//!
//! - Under 96 bytes: the SSE4.2 `crc32` instruction, eight bytes at a time.
//! - From 96 bytes: `crc32` on three parts of the data at once. It takes three
//!   cycles but a new one can start every cycle, so one stream alone would use
//!   a third of the unit. `pclmulqdq` joins the three registers.
//! - From [`WIDE_FROM`] bytes, with AVX-512 and `vpclmulqdq`: 256 bytes are
//!   folded onto the next 256 with carry-less multiplications.

use super::poly::{JOIN, MAX_STEPS, x_to_the};
use super::portable;
use core::arch::x86_64::*;
use std::is_x86_feature_detected;

/// Where the AVX-512 path overtakes the three-stream path.
const WIDE_FROM: usize = 256;

/// Runs `data` through the register on the fastest path this processor has.
#[inline]
pub(super) fn update(state: u32, data: &[u8]) -> u32 {
    if !is_x86_feature_detected!("sse4.2") {
        return portable::update(state, data);
    }
    if data.len() < 96 || !is_x86_feature_detected!("pclmulqdq") {
        // SAFETY: the processor has SSE4.2.
        return unsafe { serial(state, data) };
    }
    if data.len() >= WIDE_FROM && has_wide() {
        // SAFETY: the processor has everything `wide` enables.
        return unsafe { wide(state, data) };
    }
    // SAFETY: the processor has SSE4.2 and PCLMULQDQ.
    unsafe { three_streams(state, data) }
}

fn has_wide() -> bool {
    is_x86_feature_detected!("avx512f") && is_x86_feature_detected!("vpclmulqdq")
}

/// One stream, for short data and for what the other paths leave over.
#[target_feature(enable = "sse4.2")]
fn serial(state: u32, data: &[u8]) -> u32 {
    let (words, tail) = data.as_chunks::<8>();
    let mut wide_state = u64::from(state);
    for word in words {
        wide_state = _mm_crc32_u64(wide_state, u64::from_le_bytes(*word));
    }
    let mut state = wide_state as u32;
    let (word, tail) = tail.as_chunks::<4>();
    for word in word {
        state = _mm_crc32_u32(state, u32::from_le_bytes(*word));
    }
    for &byte in tail {
        state = _mm_crc32_u8(state, byte);
    }
    state
}

/// Three equal streams at once, joined, until fewer than 96 bytes are left.
#[target_feature(enable = "sse4.2,pclmulqdq")]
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
        let (mut sa, mut sb, mut sc) = (u64::from(state), 0, 0);
        let blocks = a.as_chunks::<32>().0.iter().zip(b.as_chunks::<32>().0).zip(c.as_chunks::<32>().0);
        for ((a, b), c) in blocks {
            let words = a.as_chunks::<8>().0.iter().zip(b.as_chunks::<8>().0).zip(c.as_chunks::<8>().0);
            for ((a, b), c) in words {
                sa = _mm_crc32_u64(sa, u64::from_le_bytes(*a));
                sb = _mm_crc32_u64(sb, u64::from_le_bytes(*b));
                sc = _mm_crc32_u64(sc, u64::from_le_bytes(*c));
            }
        }
        let joined = _mm_xor_si128(multiply(sa, over_two), multiply(sb, over_one));
        state = (_mm_crc32_u64(0, _mm_cvtsi128_si64(joined) as u64) ^ sc) as u32;
        data = rest;
    }
}

/// Carry-less product of two reflected 32-bit polynomials.
#[inline]
#[target_feature(enable = "pclmulqdq")]
fn multiply(state: u64, by: u32) -> __m128i {
    _mm_clmulepi64_si128::<0>(_mm_cvtsi64_si128(state as i64), _mm_cvtsi64_si128(i64::from(by)))
}

/// The constants that move a 128-bit lane over `bits` bits, as (low, high)
/// halves. The low half holds the higher powers, 64 above the high half's.
/// One is taken off because the reflected product comes out times x.
#[allow(clippy::arithmetic_side_effects)] // Runs only at compile time.
const fn fold_by(bits: u32) -> (i64, i64) {
    (((x_to_the(bits + 63) as u64) << 32) as i64, ((x_to_the(bits - 1) as u64) << 32) as i64)
}

const OVER_256_BYTES: (i64, i64) = fold_by(2048);
const OVER_64_BYTES: (i64, i64) = fold_by(512);
const OVER_48_BYTES: (i64, i64) = fold_by(384);
const OVER_32_BYTES: (i64, i64) = fold_by(256);
const OVER_16_BYTES: (i64, i64) = fold_by(128);

/// Folds 256 bytes at a time. Data under 256 bytes goes to `three_streams`.
#[target_feature(enable = "sse4.2,pclmulqdq,avx512f,vpclmulqdq")]
fn wide(state: u32, data: &[u8]) -> u32 {
    let (blocks, rest) = data.as_chunks::<256>();
    let Some((first, blocks)) = blocks.split_first() else {
        return three_streams(state, data);
    };
    let [mut x0, mut x1, mut x2, mut x3] = load(first);
    // The register so far belongs on top of the first four bytes.
    x0 = _mm512_xor_si512(x0, _mm512_zextsi128_si512(_mm_cvtsi32_si128(state as i32)));

    let by = _mm512_set4_epi64(OVER_256_BYTES.1, OVER_256_BYTES.0, OVER_256_BYTES.1, OVER_256_BYTES.0);
    for block in blocks {
        let [y0, y1, y2, y3] = load(block);
        x0 = fold(x0, by, y0);
        x1 = fold(x1, by, y1);
        x2 = fold(x2, by, y2);
        x3 = fold(x3, by, y3);
    }

    let by = _mm512_set4_epi64(OVER_64_BYTES.1, OVER_64_BYTES.0, OVER_64_BYTES.1, OVER_64_BYTES.0);
    let mut x = fold(fold(fold(x0, by, x1), by, x2), by, x3);
    let (blocks, rest) = rest.as_chunks::<64>();
    for block in blocks {
        x = fold(x, by, load_one(block));
    }

    // Move the first three lanes onto the last one. A constant of zero drops
    // the last lane from the products, so it is added back by itself.
    let by = _mm512_set_epi64(
        0,
        0,
        OVER_16_BYTES.1,
        OVER_16_BYTES.0,
        OVER_32_BYTES.1,
        OVER_32_BYTES.0,
        OVER_48_BYTES.1,
        OVER_48_BYTES.0,
    );
    let moved = fold(x, by, _mm512_maskz_mov_epi64(0b1100_0000, x));
    let half = _mm256_xor_si256(_mm512_castsi512_si256(moved), _mm512_extracti64x4_epi64::<1>(moved));
    let lane = _mm_xor_si128(_mm256_castsi256_si128(half), _mm256_extracti128_si256::<1>(half));

    let state = _mm_crc32_u64(0, _mm_cvtsi128_si64(lane) as u64);
    let state = _mm_crc32_u64(state, _mm_extract_epi64::<1>(lane) as u64);
    serial(state as u32, rest)
}

/// Moves each lane of `x` by the constants in `by` and adds `next`.
#[inline]
#[target_feature(enable = "avx512f,vpclmulqdq")]
fn fold(x: __m512i, by: __m512i, next: __m512i) -> __m512i {
    let low = _mm512_clmulepi64_epi128::<0x00>(x, by);
    let high = _mm512_clmulepi64_epi128::<0x11>(x, by);
    _mm512_ternarylogic_epi64::<0x96>(low, high, next) // a ^ b ^ c
}

#[inline]
#[target_feature(enable = "avx512f")]
fn load(block: &[u8; 256]) -> [__m512i; 4] {
    // SAFETY: the array is 256 readable bytes, four times 64, and an
    // unaligned load accepts any address.
    unsafe {
        let p = block.as_ptr();
        [
            _mm512_loadu_si512(p.cast()),
            _mm512_loadu_si512(p.add(64).cast()),
            _mm512_loadu_si512(p.add(128).cast()),
            _mm512_loadu_si512(p.add(192).cast()),
        ]
    }
}

#[inline]
#[target_feature(enable = "avx512f")]
fn load_one(block: &[u8; 64]) -> __m512i {
    // SAFETY: the array is 64 readable bytes, and an unaligned load accepts
    // any address.
    unsafe { _mm512_loadu_si512(block.as_ptr().cast()) }
}

#[cfg(test)]
mod tests {
    use super::super::testing;
    use super::*;

    #[test]
    fn serial_path_matches_the_definition() {
        if is_x86_feature_detected!("sse4.2") {
            // SAFETY: the feature was just checked.
            testing::check(|state, data| unsafe { serial(state, data) });
        } else {
            std::eprintln!("SKIPPED: no SSE4.2");
        }
    }

    #[test]
    fn three_stream_path_matches_the_definition() {
        if is_x86_feature_detected!("sse4.2") && is_x86_feature_detected!("pclmulqdq") {
            // SAFETY: the features were just checked.
            testing::check(|state, data| unsafe { three_streams(state, data) });
        } else {
            std::eprintln!("SKIPPED: no PCLMULQDQ");
        }
    }

    #[test]
    fn wide_path_matches_the_definition() {
        if is_x86_feature_detected!("sse4.2") && is_x86_feature_detected!("pclmulqdq") && has_wide() {
            // SAFETY: the features were just checked.
            testing::check(|state, data| unsafe { wide(state, data) });
        } else {
            std::eprintln!("SKIPPED: no AVX-512 with VPCLMULQDQ");
        }
    }
}
