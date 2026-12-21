# bytesum

Fast checksums for Rust with no dependencies. It is shared by gio, pact and
TalusDB, and holds CRC-32C today. CRC-32 and CRC-64/NVME are planned.

```rust
let crc = bytesum::crc32c(b"123456789");

// Data that arrives in pieces
let crc = bytesum::crc32c_append(0, b"1234");
let crc = bytesum::crc32c_append(crc, b"56789");

// Two parts checksummed separately, joined without reading them again
let crc = bytesum::crc32c_combine(crc_a, crc_b, len_b);
```

The first two functions have the same names, arguments and results as in the
`crc32c` crate, so switching is a change of crate name. `crc32c_combine` takes
the length as a `u64` instead of a `usize`.

It needs Rust 1.89 or later, the first release with stable AVX-512 support.

## How it works

The processor's features are looked up at run time, so one build is right for
every machine.

| Processor | Under 96 bytes | From 96 bytes | From 256 bytes |
|---|---|---|---|
| x86-64 with AVX-512 and VPCLMULQDQ | `crc32` | three `crc32` streams | 256-byte folding |
| x86-64 with SSE4.2 and PCLMULQDQ | `crc32` | three `crc32` streams | same |
| 64-bit ARM with CRC and PMULL | `crc32cx` | three `crc32cx` streams | same |
| anything else | tables, in safe Rust | same | same |

## Speed

Nanoseconds per call on one core of an Intel Xeon at 2.1 GHz with AVX-512,
against version 0.6.9 of the `crc32c` crate. Each call waits for the previous one.

| Bytes | bytesum | `crc32c` 0.6 | Faster by | bytesum rate |
|---:|---:|---:|---:|---:|
| 8 | 3.0 | 6.5 | 2.1x | 2.6 GB/s |
| 64 | 6.3 | 7.2 | 1.2x | 10 GB/s |
| 256 | 11.9 | 30.4 | 2.6x | 22 GB/s |
| 1 KiB | 16.4 | 67.5 | 4.1x | 62 GB/s |
| 16 KiB | 176 | 809 | 4.6x | 93 GB/s |
| 1 MiB | 17,377 | 44,498 | 2.6x | 60 GB/s |
| 32 MiB | 1,501,800 | 1,623,826 | 1.1x | 22 GB/s |

Past the size of the processor's cache, both wait for memory. Processors
without AVX-512, and ARM, have not been measured; there the method is close to
the old crate's, so expect similar speed on large data. To measure your own
machine, run `cargo run --release` in `bench/`.

## What is checked

CI runs these on every change:

- **Right answers**: published vectors, and every path against a bit-by-bit
  reference at every length up to 2,100 bytes and at several alignments, on
  Intel or AMD and on ARM. The benchmark also compares 200,000 random inputs
  with the `crc32c` crate.
- **No panics and no allocation**: `scripts/check-no-panic.sh` fails if the
  optimized library calls anything outside itself except the processor feature
  lookup. A test with a counting allocator checks allocation again at run time.
- **Memory safety**: Miri runs the tests on the portable, SSE4.2 and AVX-512
  paths. `unsafe` is used only to load 64-byte blocks from fixed-size arrays and
  to call code for a feature after checking for it.
- **No dependencies**: the build fails if one is added.

## License

MIT or Apache-2.0, at your choice.
