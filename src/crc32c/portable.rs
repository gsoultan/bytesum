//! CRC-32C in plain safe Rust, for processors without a CRC instruction.
//!
//! "Slicing by 8": eight tables turn eight bytes at a time into eight lookups
//! that do not wait for each other.

use super::poly::times_x;

/// `TABLES[n][b]` is the register after byte `b` and then `n` zero bytes.
static TABLES: [[u32; 256]; 8] = tables();

#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // Runs only at compile time.
const fn tables() -> [[u32; 256]; 8] {
    let mut t = [[0; 256]; 8];
    let mut b = 0;
    while b < 256 {
        let mut state = b as u32;
        let mut bit = 0;
        while bit < 8 {
            state = times_x(state);
            bit += 1;
        }
        t[0][b] = state;
        b += 1;
    }
    let mut n = 1;
    while n < 8 {
        b = 0;
        while b < 256 {
            let before = t[n - 1][b];
            t[n][b] = (before >> 8) ^ t[0][(before & 0xFF) as usize];
            b += 1;
        }
        n += 1;
    }
    t
}

#[inline(always)]
fn look_up(table: &[u32; 256], byte: u8) -> u32 {
    // A u8 cannot be out of range, so this never panics or checks.
    #[allow(clippy::indexing_slicing)]
    table[usize::from(byte)]
}

/// Runs `data` through the register.
pub(super) fn update(mut state: u32, data: &[u8]) -> u32 {
    let [t0, t1, t2, t3, t4, t5, t6, t7] = &TABLES;
    let (words, tail) = data.as_chunks::<8>();
    for word in words {
        let [a, b, c, d, e, f, g, h] = (u64::from_le_bytes(*word) ^ u64::from(state)).to_le_bytes();
        state = look_up(t7, a)
            ^ look_up(t6, b)
            ^ look_up(t5, c)
            ^ look_up(t4, d)
            ^ look_up(t3, e)
            ^ look_up(t2, f)
            ^ look_up(t1, g)
            ^ look_up(t0, h);
    }
    for &byte in tail {
        state = (state >> 8) ^ look_up(t0, state as u8 ^ byte);
    }
    state
}

#[cfg(test)]
mod tests {
    use super::super::testing;

    #[test]
    fn portable_path_matches_the_definition() {
        testing::check(super::update);
    }
}
