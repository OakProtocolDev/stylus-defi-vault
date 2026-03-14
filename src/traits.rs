//! Strategy abstraction layer.
//!
//! Two complementary interfaces live here:
//!
//! 1. **`IStrategy`** — a `sol_interface!` that the vault uses to call
//!    *external* strategy contracts deployed on-chain (lending pools,
//!    LP managers, etc.) through the standard Solidity ABI.
//!
//! 2. **`Strategy`** — a Rust trait for *internal* strategy logic that can
//!    be compiled directly into the vault binary.  It uses associated
//!    constants (zero-cost at runtime) so the compiler can inline and
//!    optimise strategy metadata without any storage reads.
//!
//! The vault owns a registry of external strategies (`IStrategy` addresses)
//! and delegates capital to them via `rebalance()`.  The `Strategy` trait
//! is useful when you want to embed a strategy module inside the same WASM
//! binary, e.g. for a "default" idle-yield strategy that does not require
//! cross-contract calls.

use stylus_sdk::alloy_primitives::U256;
use stylus_sdk::prelude::*;

// ────────────────────────────────────────────────────────────────────────────
// External strategy interface (cross-contract, Solidity ABI)
// ────────────────────────────────────────────────────────────────────────────

sol_interface! {
    /// On-chain strategy contract that the vault can call.
    interface IStrategy {
        /// Trigger a harvest on the strategy side; returns realised yield.
        function harvest() external returns (uint256);

        /// Current estimate of total assets managed by this strategy.
        function estimatedTotalAssets() external view returns (uint256);

        /// The underlying asset the strategy operates on.
        function want() external view returns (address);

        /// Rebalance capital: move `amount` of the underlying asset
        /// in or out of the strategy.  Returns the actual amount moved.
        function rebalance(uint256 amount) external returns (uint256);

        /// Human-readable strategy identifier.
        function name() external view returns (string);
    }
}

// ────────────────────────────────────────────────────────────────────────────
// Internal (in-binary) strategy trait
// ────────────────────────────────────────────────────────────────────────────

/// Zero-cost strategy abstraction for logic compiled into the same WASM.
///
/// Associated constants are resolved at compile time, so there is no
/// storage overhead for metadata.  Implement this when you want a built-in
/// fallback strategy (e.g. holding idle ETH and accruing staking yield
/// through a Lido wstETH wrapper).
///
/// # Example
///
/// ```ignore
/// pub struct IdleStrategy;
///
/// impl Strategy for IdleStrategy {
///     const NAME: &'static str = "IdleETH";
///     const VERSION: &'static str = "1.0.0";
///
///     fn estimate_yield(total_assets: U256, elapsed: U256) -> U256 {
///         // ~3.5% APR, pro-rated
///         (total_assets * U256::from(35) * elapsed)
///             / (U256::from(1000) * U256::from(365 * 86_400))
///     }
///
///     fn optimal_allocation(total_assets: U256) -> U256 {
///         total_assets // deploy everything
///     }
/// }
/// ```
pub trait Strategy {
    /// Human-readable name (compile-time constant).
    const NAME: &'static str;

    /// Semantic version string (compile-time constant).
    const VERSION: &'static str;

    /// Given the vault's current `total_assets` and `elapsed` seconds since
    /// the last harvest, return the estimated yield that would be realised.
    fn estimate_yield(total_assets: U256, elapsed_seconds: U256) -> U256;

    /// Given the vault's current `total_assets`, return the amount that
    /// should be deployed into this strategy for optimal capital efficiency.
    fn optimal_allocation(total_assets: U256) -> U256;
}
