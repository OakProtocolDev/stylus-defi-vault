//! Commit-reveal helpers for MEV-protected harvests.
//!
//! The scheme works in two phases:
//!
//! 1. **Commit** — the strategist publishes `keccak256(yield_amount ‖ salt)`
//!    on-chain without revealing the yield amount.  MEV searchers see an
//!    opaque 32-byte hash and cannot front-run.
//!
//! 2. **Reveal** — after `REVEAL_DELAY_BLOCKS` and before
//!    `COMMIT_EXPIRY_BLOCKS`, the strategist reveals `(yield_amount, salt)`.
//!    The contract recomputes the hash, verifies it matches the commitment,
//!    and then applies the harvest.
//!
//! All hashing uses the EVM-native `KECCAK256` opcode exposed through
//! `stylus_sdk::crypto::keccak`, which is significantly cheaper in WASM
//! than an equivalent Solidity implementation because Stylus avoids the
//! EVM interpreter overhead for the surrounding logic.

use stylus_sdk::{
    alloy_primitives::{FixedBytes, U256},
    crypto,
};

/// Compute the commitment hash: `keccak256(yield_amount ‖ salt)`.
///
/// Both values are ABI-packed (big-endian, no padding) into a 64-byte
/// buffer before hashing.  This matches the off-chain computation a
/// strategist performs before calling `commit_harvest`.
///
/// ```text
/// commitment = keccak256(
///     bytes32(yield_amount) || bytes32(salt)
/// )
/// ```
pub fn compute_commitment(yield_amount: U256, salt: FixedBytes<32>) -> FixedBytes<32> {
    let mut buf = [0u8; 64];
    buf[..32].copy_from_slice(&yield_amount.to_be_bytes::<32>());
    buf[32..].copy_from_slice(salt.as_slice());
    crypto::keccak(buf)
}

/// Convert `FixedBytes<32>` to `U256` for storage in a `StorageU256` slot.
///
/// Lossless — both are 256-bit / 32-byte values.
#[inline]
pub fn b256_to_u256(b: FixedBytes<32>) -> U256 {
    U256::from_be_bytes(b.0)
}

/// Convert `U256` back to `FixedBytes<32>`.
#[inline]
pub fn u256_to_b256(u: U256) -> FixedBytes<32> {
    FixedBytes(u.to_be_bytes::<32>())
}
