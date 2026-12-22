//! CRC-32C (Castagnoli), as used by iSCSI, ext4 and S3's `x-amz-checksum-crc32c`.
//!
//! Every path below works on the raw register, called `state`: the CRC with
//! its bits inverted. Only the public functions convert between the two.

#[cfg(target_arch = "aarch64")]
mod aarch64;
mod poly;
mod portable;
#[cfg(test)]
mod testing;
#[cfg(target_arch = "x86_64")]
mod x86_64;

/// The CRC-32C of `data`.
#[inline]
#[must_use]
pub fn crc32c(data: &[u8]) -> u32 {
    crc32c_append(0, data)
}

/// The CRC-32C of some earlier bytes followed by `data`, where `crc` is the
/// CRC-32C of the earlier bytes (0 if there are none).
#[inline]
#[must_use]
pub fn crc32c_append(crc: u32, data: &[u8]) -> u32 {
    #[cfg(target_arch = "x86_64")]
    let state = x86_64::update(!crc, data);
    #[cfg(target_arch = "aarch64")]
    let state = aarch64::update(!crc, data);
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let state = portable::update(!crc, data);
    !state
}

/// The CRC-32C of A followed by B, from the CRC-32C of A, the CRC-32C of B
/// and the length of B in bytes. The bytes themselves are not needed, so parts
/// can be checksummed in parallel and joined.
#[must_use]
pub fn crc32c_combine(crc_a: u32, crc_b: u32, len_b: u64) -> u32 {
    poly::shift(crc_a, len_b) ^ crc_b
}
