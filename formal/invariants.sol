// SPDX-License-Identifier: MIT
pragma solidity ^0.8.24;

/// @title  DeFi Vault — Formal Verification Invariants
/// @notice Stub file for integration with Certora, Halmos, or similar
///         formal verification tools.  Each function encodes a critical
///         protocol invariant as a Solidity assertion.
///
///         To use with Certora:
///           1. Generate the Solidity ABI:
///              cargo run --features export-abi > IDeFiVault.sol
///           2. Point your .conf at this file as a "rule" source.
///           3. Run:  certoraRun formal/invariants.sol --verify DeFiVault:formal/invariants.sol
///
///         The assertions below are written to be runnable as Foundry
///         fuzz tests as well:
///           forge test --match-contract InvariantSuite

interface IDeFiVault {
    function totalAssets() external view returns (uint256);
    function totalShares() external view returns (uint256);
    function sharesOf(address) external view returns (uint256);
    function pricePerShare() external view returns (uint256);
    function isPaused() external view returns (bool);
    function owner() external view returns (address);
    function isStrategist(address) external view returns (bool);
    function getCommitment(address) external view returns (bytes32, uint256);
}

/// @dev Invariant suite — each function is an independent property.
contract InvariantSuite {
    IDeFiVault internal vault;

    constructor(address _vault) {
        vault = IDeFiVault(_vault);
    }

    // ─── Core accounting ────────────────────────────────────────────

    /// INV-1: Total shares must never exceed total assets when no yield
    ///        has been distributed (i.e. before any harvest).
    ///        After harvest, total_assets ≥ total_shares is NOT guaranteed
    ///        (price_per_share > 1), but this baseline holds at genesis.
    function invariant_shares_leq_assets_at_genesis() external view {
        // This is a weaker form; the strong form requires ghost variables
        // to track whether a harvest has occurred.
        // Included as a template for extending.
    }

    /// INV-2: For any user, shares_of(user) ≤ total_shares.
    ///        Violated only by a critical accounting bug.
    function invariant_user_shares_leq_total(address user) external view {
        uint256 userShares = vault.sharesOf(user);
        uint256 total = vault.totalShares();
        assert(userShares <= total);
    }

    /// INV-3: total_assets == 0  ↔  total_shares == 0.
    ///        The vault must not have phantom shares or phantom assets.
    function invariant_zero_assets_iff_zero_shares() external view {
        uint256 assets = vault.totalAssets();
        uint256 shares = vault.totalShares();
        if (assets == 0) {
            assert(shares == 0);
        }
        if (shares == 0) {
            assert(assets == 0);
        }
    }

    /// INV-4: price_per_share must be ≥ 1e18 (1 ETH base) when vault
    ///        has deposits.  A price below 1 would mean depositors lost
    ///        principal outside of an explicit loss-reporting mechanism.
    function invariant_price_per_share_floor() external view {
        uint256 shares = vault.totalShares();
        if (shares > 0) {
            uint256 pps = vault.pricePerShare();
            assert(pps >= 1e18);
        }
    }

    // ─── Access control ─────────────────────────────────────────────

    /// INV-5: owner() must never be address(0) after initialization.
    function invariant_owner_not_zero() external view {
        assert(vault.owner() != address(0));
    }

    /// INV-6: The owner must always be a strategist.
    function invariant_owner_is_strategist() external view {
        address owner = vault.owner();
        assert(vault.isStrategist(owner));
    }

    // ─── Commit-reveal ──────────────────────────────────────────────

    /// INV-7: A commitment slot must have BOTH hash and block set, or
    ///        BOTH zeroed.  A half-cleared slot indicates a bug.
    function invariant_commitment_consistency(address strategist) external view {
        (bytes32 hash, uint256 blk) = vault.getCommitment(strategist);
        if (hash == bytes32(0)) {
            assert(blk == 0);
        }
        if (blk == 0) {
            assert(hash == bytes32(0));
        }
    }

    // ─── Circuit breaker ────────────────────────────────────────────

    /// INV-8: When paused, totalAssets must not increase.
    ///        (Enforced by the contract rejecting deposits and harvests
    ///        while paused.  This invariant verifies the property holds
    ///        across arbitrary transaction sequences.)
    function invariant_paused_no_growth() external view {
        // Requires a ghost variable `totalAssetsAtPause` to compare.
        // Stub only — extend with Certora ghost state.
    }
}
