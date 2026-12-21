//! Fast checksums with no dependencies.
//!
//! ```
//! let crc = bytesum::crc32c(b"123456789");
//! assert_eq!(crc, 0xE306_9283);
//!
//! // Data that arrives in pieces: start from 0 and feed each piece in.
//! let crc = bytesum::crc32c_append(0, b"1234");
//! let crc = bytesum::crc32c_append(crc, b"56789");
//! assert_eq!(crc, 0xE306_9283);
//! ```
//!
//! The processor's features are looked up at run time, so one build runs the
//! fastest path each machine has. Nothing here allocates or panics, and every
//! path gives the same answer for the same bytes.
//!
//! CRC-32 and CRC-64/NVME can be added as modules beside `crc32c`.

// Without `std` or `alloc` in scope, library code has no way to allocate.
#![no_std]
#![cfg_attr(not(any(target_arch = "x86_64", target_arch = "aarch64")), forbid(unsafe_code))]

// Only for the feature detection macros.
#[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
extern crate std;

mod crc32c;

pub use crc32c::{crc32c, crc32c_append, crc32c_combine};
