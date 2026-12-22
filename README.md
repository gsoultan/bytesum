# bytesum

Fast checksums for Rust with no dependencies. It is shared by gio, pact and
TalusDB, and holds CRC-32C today. CRC-32 and CRC-64/NVME are planned.

```toml
[dependencies]
bytesum = "0.1"
```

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
| Apple silicon | `crc32cx` | three `crc32cx` streams | 256-byte folding |
| other 64-bit ARM with CRC and PMULL | `crc32cx` | three `crc32cx` streams | same |
| anything else | tables, in safe Rust | same | same |

## Speed

GB/s on one core, with version 0.6.9 of the `crc32c` crate in brackets. Each call
waits for the previous one.

| Bytes | Apple M5 Pro | Intel Xeon, AVX-512 | ARM server |
|---:|---:|---:|---:|
| 8 | 7.4 (2.5) | 2.6 (1.2) | 4.5 (0.8) |
| 64 | 12.3 (11.3) | 10.2 (8.9) | 16.4 (4.6) |
| 256 | 22.2 (12.0) | 21.6 (8.4) | 18.2 (7.4) |
| 1 KiB | 67.7 (22.0) | 62.5 (15.2) | 24.4 (11.2) |
| 16 KiB | 91.0 (29.4) | 93.2 (20.3) | 26.7 (13.6) |
| 1 MiB | 97.0 (36.4) | 60.3 (23.6) | 25.6 (15.3) |
| 32 MiB | 92.6 (33.7) | 22.3 (20.7) | 25.6 (15.4) |

The ARM server is the shared machine CI runs on. x86-64 processors without
AVX-512 have not been measured on their own hardware. To measure your own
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
- **Memory safety**: Miri runs the tests on every path except Apple's folding,
  which uses an instruction Miri does not know yet. `unsafe` is used only to
  load 16-byte or 64-byte blocks from fixed-size arrays and
  to call code for a feature after checking for it.
- **No dependencies**: the build fails if one is added.

## Releasing

Set the version in `Cargo.toml` and in `Cargo.lock`, merge to `main`, then push
a matching tag:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

GitHub Actions checks the tag, runs every check above and publishes to crates.io.

## License

MIT or Apache-2.0, at your choice.
