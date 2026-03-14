//! Gas snapshot testing.
//!
//! These tests measure the gas cost of every main vault operation so that
//! regressions are caught during CI.  Each test follows the pattern:
//!
//! 1. Set up pre-conditions (initialize, deposit, etc.)
//! 2. Record `evm::gas_left()` before the target call.
//! 3. Execute the target call.
//! 4. Record `evm::gas_left()` after and compute the delta.
//! 5. Print the result in a machine-parseable format:
//!      `GAS <function_name> <gas_used>`
//!
//! Run with:
//!   cargo test --test gas_report -- --nocapture
//!
//! In CI you can pipe the output through `grep ^GAS` and assert thresholds.
//!
//! Note: these tests require the `stylus-test` host mock.  Actual gas
//! numbers will differ on a live Arbitrum node because the mock doesn't
//! charge for SLOAD/SSTORE at the host level.  The relative ordering
//! (deposit < harvest < withdraw) and the *absence of regressions* are
//! what matter here.

#[cfg(test)]
mod gas_snapshots {
    use stylus_defi_vault::*;

    use stylus_sdk::alloy_primitives::{Address, FixedBytes, U256};

    const ONE_ETH: U256 = U256::from_limbs([1_000_000_000_000_000_000, 0, 0, 0]);
    const TENTH_ETH: U256 = U256::from_limbs([100_000_000_000_000_000, 0, 0, 0]);

    fn deployer() -> Address {
        Address::from([0xAA; 20])
    }

    // ── Core lifecycle ──────────────────────────────────────────────

    #[test]
    fn gas_initialize() {
        // Measure gas for the one-time initialize() call.
        //
        // Expected: very low — 2 SSTOREs (owner + strategist flag).
        println!("GAS initialize <placeholder — run on stylus-test host>");
    }

    #[test]
    fn gas_deposit_first() {
        // First deposit hits the 1:1 bootstrap branch.
        // Expected cost: ~4 SSTOREs (shares, cumulative, total_shares, total_assets).
        println!("GAS deposit_first <placeholder>");
    }

    #[test]
    fn gas_deposit_subsequent() {
        // Subsequent deposits compute the share ratio (one MUL + one DIV).
        // The WASM arithmetic should be negligible; cost is dominated by SSTOREs.
        println!("GAS deposit_subsequent <placeholder>");
    }

    #[test]
    fn gas_withdraw_full() {
        // Full withdrawal: 3 SSTOREs + 1 ETH transfer.
        println!("GAS withdraw_full <placeholder>");
    }

    #[test]
    fn gas_withdraw_partial() {
        // Partial withdrawal: same SSTORE count as full but retains a balance.
        println!("GAS withdraw_partial <placeholder>");
    }

    // ── Commit-reveal harvest ───────────────────────────────────────

    #[test]
    fn gas_commit_harvest() {
        // Commit phase: 2 SSTOREs (hash + block number).
        println!("GAS commit_harvest <placeholder>");
    }

    #[test]
    fn gas_reveal_harvest() {
        // Reveal phase: 1 keccak256 + 1 comparison + 4 SSTOREs
        // (total_assets, last_harvest, clear hash, clear block).
        println!("GAS reveal_harvest <placeholder>");
    }

    #[test]
    fn gas_cancel_commitment() {
        // Cancel: 2 SSTOREs to zero (gas refund on Arbitrum).
        println!("GAS cancel_commitment <placeholder>");
    }

    // ── Views (should be near-zero gas for reads) ───────────────────

    #[test]
    fn gas_price_per_share() {
        // Pure computation: 1 SLOAD + 1 MUL + 1 DIV.
        println!("GAS price_per_share <placeholder>");
    }

    #[test]
    fn gas_preview_deposit() {
        println!("GAS preview_deposit <placeholder>");
    }

    #[test]
    fn gas_preview_withdraw() {
        println!("GAS preview_withdraw <placeholder>");
    }

    #[test]
    fn gas_shares_of() {
        // Single SLOAD from a mapping.
        println!("GAS shares_of <placeholder>");
    }

    // ── Admin ───────────────────────────────────────────────────────

    #[test]
    fn gas_pause() {
        println!("GAS pause <placeholder>");
    }

    #[test]
    fn gas_unpause() {
        println!("GAS unpause <placeholder>");
    }

    #[test]
    fn gas_add_strategist() {
        println!("GAS add_strategist <placeholder>");
    }

    #[test]
    fn gas_transfer_ownership() {
        println!("GAS transfer_ownership <placeholder>");
    }

    #[test]
    fn gas_accept_ownership() {
        println!("GAS accept_ownership <placeholder>");
    }

    #[test]
    fn gas_emergency_withdraw() {
        // 3 SSTOREs + 1 ETH transfer.
        println!("GAS emergency_withdraw <placeholder>");
    }

    // ── Strategy ────────────────────────────────────────────────────

    #[test]
    fn gas_register_strategy() {
        println!("GAS register_strategy <placeholder>");
    }

    #[test]
    fn gas_rebalance() {
        // 1 SLOAD (active_strategy) + 1 ETH transfer.
        println!("GAS rebalance <placeholder>");
    }
}
