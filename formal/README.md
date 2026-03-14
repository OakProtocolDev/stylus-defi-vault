# Formal Verification

This directory contains **invariant stubs** for the Stylus DeFi Vault.
They are written in Solidity so they can be consumed by industry-standard
formal verification tools.

---

## Invariant Catalogue

| ID | Property | Status |
|----|----------|--------|
| INV-1 | `total_shares ≤ total_assets` at genesis (before any harvest) | Stub |
| INV-2 | `shares_of(user) ≤ total_shares` for all users | Stub |
| INV-3 | `total_assets == 0 ↔ total_shares == 0` | Stub |
| INV-4 | `price_per_share ≥ 1e18` when vault has deposits | Stub |
| INV-5 | `owner() != address(0)` after initialization | Stub |
| INV-6 | Owner is always a strategist | Stub |
| INV-7 | Commitment hash and block are both set or both zero | Stub |
| INV-8 | `total_assets` does not increase while paused | Stub (needs ghost state) |

---

## Tooling

### Certora

```bash
# 1. Export the Solidity ABI from the Stylus contract
cargo run --features export-abi > IDeFiVault.sol

# 2. Run the prover
certoraRun formal/invariants.sol \
    --verify InvariantSuite:formal/invariants.sol \
    --solc solc-0.8.24
```

### Foundry (fuzz testing)

The `InvariantSuite` contract is compatible with `forge test`:

```bash
forge test --match-contract InvariantSuite --fuzz-runs 10000
```

### Halmos (symbolic execution)

```bash
halmos --contract InvariantSuite --solver-timeout 600
```

---

## Extending

1. Add new invariant functions to `invariants.sol`.
2. For properties that require tracking state across transactions
   (e.g. INV-8), add **Certora ghost variables** or **Foundry handler
   contracts** that record intermediate state.
3. For Stylus-specific properties (e.g. WASM gas metering), use the
   `cargo stylus check` gas estimator and encode bounds as CI assertions
   in `tests/gas_report.rs`.
