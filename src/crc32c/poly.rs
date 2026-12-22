//! Arithmetic on polynomials modulo the CRC-32C polynomial P.
//!
//! A CRC treats data as one long polynomial with a coefficient per bit, and is
//! its remainder modulo P. Bits are reflected: in a `u32`, the highest bit is
//! the coefficient of x^0 and the lowest is that of x^31.
//!
//! Appending n zero bytes to the data multiplies its CRC by x^(8n). That one
//! fact is behind [`shift`] and behind every fast path.

/// P without its x^32 term.
const P: u32 = 0x82F6_3B78;
const ONE: u32 = 1 << 31;

/// a * x mod P.
pub(super) const fn times_x(a: u32) -> u32 {
    (a >> 1) ^ if a & 1 == 1 { P } else { 0 }
}

/// a * b mod P.
const fn multiply(mut a: u32, mut b: u32) -> u32 {
    let mut product = 0;
    while b != 0 {
        if b & ONE != 0 {
            product ^= a;
        }
        a = times_x(a);
        b <<= 1;
    }
    product
}

/// `SQUARES[k]` is x^(8 * 2^k) mod P, which appends 2^k zero bytes.
static SQUARES: [u32; 64] = {
    let mut table = [x_to_the(8); 64];
    let mut rest = table.as_mut_slice();
    let mut power = x_to_the(8);
    while let [first, tail @ ..] = rest {
        *first = power;
        power = multiply(power, power);
        rest = tail;
    }
    table
};

/// x^n mod P.
const fn x_to_the(mut n: u32) -> u32 {
    let (mut result, mut square) = (ONE, ONE >> 1);
    while n != 0 {
        if n & 1 == 1 {
            result = multiply(result, square);
        }
        square = multiply(square, square);
        n >>= 1;
    }
    result
}

/// The register after `len` more zero bytes.
pub(super) fn shift(state: u32, mut len: u64) -> u32 {
    let mut result = state;
    for &square in &SQUARES {
        if len == 0 {
            break;
        }
        if len & 1 == 1 {
            result = multiply(square, result);
        }
        len >>= 1;
    }
    result
}

/// The most 32-byte steps a stream takes in one round of the three-stream loop.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
pub(super) const MAX_STEPS: usize = 42;

/// Constants that join three streams of `32 * steps` bytes, for `steps` from 1
/// to [`MAX_STEPS`]: the first moves a register over two streams, the second
/// over one.
///
/// Carry-less multiplication of two reflected `u32`s gives a 64-bit value that
/// stands for their product times x, and running that through the CRC-32C
/// instruction multiplies by x^32. So a move over n bytes uses x^(8n - 33).
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
pub(super) static JOIN: [(u32, u32); MAX_STEPS] = {
    let mut table = [(0, 0); MAX_STEPS];
    let mut rest = table.as_mut_slice();
    let mut bits = 32 * 8;
    while let [first, tail @ ..] = rest {
        *first = (x_to_the(2 * bits - 33), x_to_the(bits - 33));
        bits += 32 * 8;
        rest = tail;
    }
    table
};

/// The constants that move 128 bits of data over the next `bits` bits, as
/// (low, high) halves, for folding with 64-bit carry-less multiplications.
///
/// The low half of the data holds the earlier bytes, whose powers are 64 above
/// the high half's. One is taken off because the product of two reflected
/// polynomials comes out times x.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
#[allow(clippy::arithmetic_side_effects)] // Runs only at compile time.
pub(super) const fn fold_by(bits: u32) -> (u64, u64) {
    ((x_to_the(bits + 63) as u64) << 32, (x_to_the(bits - 1) as u64) << 32)
}
