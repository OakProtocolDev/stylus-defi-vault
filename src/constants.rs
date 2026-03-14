use stylus_sdk::alloy_primitives::U256;

/// 1 ETH in wei — precision base for `price_per_share`.
pub const ONE_ETHER: U256 = U256::from_limbs([1_000_000_000_000_000_000, 0, 0, 0]);

// ── Commit-reveal timing (block-based) ──────────────────────────────────────

/// Minimum blocks between commit and reveal.
/// On Arbitrum (~250ms/block), 10 blocks ≈ 2.5 seconds — enough to prevent
/// same-block sandwich attacks while keeping UX responsive.
pub const REVEAL_DELAY_BLOCKS: U256 = U256::from_limbs([10, 0, 0, 0]);

/// Maximum blocks after commit before the commitment expires.
/// 200 blocks ≈ 50 seconds on Arbitrum.  Keeps the commitment slot from
/// being locked indefinitely if the strategist never reveals.
pub const COMMIT_EXPIRY_BLOCKS: U256 = U256::from_limbs([200, 0, 0, 0]);
