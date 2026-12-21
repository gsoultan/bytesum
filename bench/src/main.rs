//! Compares this crate with the third-party `crc32c` crate, for speed and for
//! equal answers. Run with `cargo run --release` in this directory.

use std::hint::black_box;
use std::time::{Duration, Instant};

/// Nanoseconds per call in the best of several rounds, taken in turn so that
/// other load on the machine hits both sides alike.
fn time(data: &[u8], rounds: usize, functions: [fn(u32, &[u8]) -> u32; 2]) -> [f64; 2] {
    let calls = (2_000_000_000 / (data.len() as u64 + 40) / 100).clamp(1, 200_000);
    let mut best = [Duration::MAX; 2];
    for _ in 0..rounds {
        for (f, best) in functions.iter().zip(&mut best) {
            let start = Instant::now();
            // Each call waits for the one before, so this is the time a caller
            // waits, not how many calls the processor can overlap.
            let mut crc = 0;
            for _ in 0..calls {
                crc = f(crc, black_box(data));
            }
            black_box(crc);
            *best = start.elapsed().min(*best);
        }
    }
    best.map(|b| b.as_nanos() as f64 / calls as f64)
}

fn main() {
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let data: Vec<u8> = (0..32 << 20)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 32) as u8
        })
        .collect();

    // Same answers, over many lengths, alignments and starting values.
    for i in 0..200_000usize {
        let start = i * 97 % 70_000;
        let part = &data[start..start + i * 31 % 20_000];
        let crc = (i as u32).wrapping_mul(0x9E37_79B9);
        assert_eq!(bytesum::crc32c_append(crc, part), crc32c::crc32c_append(crc, part));
        let (b, len) = (crc.rotate_left(7), i * 7919);
        assert_eq!(bytesum::crc32c_combine(crc, b, len as u64), crc32c::crc32c_combine(crc, b, len));
    }
    println!("200,000 random inputs: same answers from both crates\n");

    println!("|      bytes |  bytesum ns | crc32c 0.6 ns |  bytesum GB/s | crc32c 0.6 GB/s | faster by |");
    println!("|-----------:|------------:|--------------:|--------------:|----------------:|----------:|");
    for len in [4, 8, 20, 64, 95, 128, 256, 512, 1024, 4096, 16 << 10, 64 << 10, 1 << 20, 4 << 20, 32 << 20] {
        let [new, old] = time(&data[..len], 60, [bytesum::crc32c_append, crc32c::crc32c_append]);
        let rate = |ns: f64| len as f64 / ns;
        println!(
            "| {len:>10} | {new:>11.1} | {old:>13.1} | {:>13.1} | {:>15.1} | {:>8.2}x |",
            rate(new),
            rate(old),
            old / new
        );
    }
}
