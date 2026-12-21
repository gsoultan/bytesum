//! Tests of the public CRC-32C functions, on whichever path this machine picks.

use bytesum::{crc32c, crc32c_append, crc32c_combine};

/// The definition of CRC-32C, one bit at a time. Slow and obviously right.
fn reference(crc: u32, data: &[u8]) -> u32 {
    !data.iter().fold(!crc, |mut s, &b| {
        s ^= u32::from(b);
        for _ in 0..8 {
            s = (s >> 1) ^ if s & 1 == 1 { 0x82F6_3B78 } else { 0 };
        }
        s
    })
}

fn random_bytes(len: usize, mut seed: u64) -> Vec<u8> {
    (0..len)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as u8
        })
        .collect()
}

/// The catalogue check value and the test vectors of RFC 3720, appendix B.4.
#[test]
fn published_vectors() {
    assert_eq!(crc32c(b""), 0);
    assert_eq!(crc32c(b"123456789"), 0xE306_9283);
    assert_eq!(crc32c(&[0; 32]), 0x8A91_36AA);
    assert_eq!(crc32c(&[0xFF; 32]), 0x62A8_AB43);
    let up: Vec<u8> = (0..32).collect();
    assert_eq!(crc32c(&up), 0x46DD_794E);
    let down: Vec<u8> = (0..32).rev().collect();
    assert_eq!(crc32c(&down), 0x113F_DB5C);
    let mut iscsi_read = [0u8; 48];
    for (i, b) in
        [(0, 0x01), (1, 0xC0), (16, 0x14), (22, 0x04), (27, 0x14), (31, 0x18), (32, 0x28), (40, 0x02)]
    {
        iscsi_read[i] = b;
    }
    assert_eq!(crc32c(&iscsi_read), 0xD996_3A56);
}

#[test]
fn matches_the_definition_at_every_length_and_alignment() {
    let max = if cfg!(miri) { 40 } else { 1200 };
    let data = random_bytes(max + 64, 1);
    for len in 0..=max {
        let start = len % 64;
        let part = &data[start..start + len];
        assert_eq!(crc32c_append(0x1234_5678, part), reference(0x1234_5678, part), "len {len}");
    }
}

#[test]
fn appending_pieces_equals_one_call() {
    let len = if cfg!(miri) { 700 } else { 9000 };
    let data = random_bytes(len, 2);
    let whole = crc32c(&data);
    for cut in (0..=len).step_by(if cfg!(miri) { 97 } else { 7 }) {
        let (a, b) = data.split_at(cut);
        assert_eq!(crc32c_append(crc32c(a), b), whole, "cut {cut}");
    }
}

#[test]
fn combine_joins_two_known_crcs() {
    assert_eq!(crc32c_combine(crc32c(b"1234"), crc32c(b"56789"), 5), 0xE306_9283);
}

#[test]
fn combine_equals_one_call() {
    let len = if cfg!(miri) { 700 } else { 9000 };
    let data = random_bytes(len, 3);
    let whole = crc32c(&data);
    for cut in (0..=len).step_by(if cfg!(miri) { 97 } else { 13 }) {
        let (a, b) = data.split_at(cut);
        assert_eq!(crc32c_combine(crc32c(a), crc32c(b), b.len() as u64), whole, "cut {cut}");
    }
}

/// Lengths no buffer can reach: joining in two steps must equal joining once.
#[test]
fn combine_is_associative_at_huge_lengths() {
    let (a, b, c) = (0xDEAD_BEEF, 0x0BAD_F00D, 0x1357_9BDF);
    for (lb, lc) in [(5 << 40, 1), (u64::MAX - 9, 9), (u64::MAX / 2, u64::MAX / 2), (1 << 63, 0)] {
        let left = crc32c_combine(crc32c_combine(a, b, lb), c, lc);
        let right = crc32c_combine(a, crc32c_combine(b, c, lc), lb + lc);
        assert_eq!(left, right, "{lb} {lc}");
    }
}
