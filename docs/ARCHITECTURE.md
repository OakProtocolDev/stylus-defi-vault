# Architecture

> Technical deep-dive into the Stylus DeFi Vault design — data flow,
> module boundaries, and the rationale behind every major decision.

---

## 1. Why Arbitrum Stylus / WASM?

Traditional EVM smart contracts pay gas for **every opcode** the
interpreter executes.  For DeFi vaults, the cost bottleneck is rarely
storage (which Stylus shares with the EVM) but the **compute overhead**
of the interpreter loop: ABI decoding, arithmetic, control flow, and
memory management.

Stylus compiles Rust to WASM and executes it **natively** on the
Arbitrum Nitro validator.  This gives us:

| Dimension | EVM (Solidity) | Stylus (Rust/WASM) |
|---|---|---|
| Arithmetic cost | ~5 gas per ADD, ~8 per MUL | Near zero (native CPU) |
| ABI decode | Paid per byte | Paid per byte (identical) |
| Storage (SLOAD/SSTORE) | Identical | Identical |
| Memory allocation | 3 gas per word + quadratic | Linear, `mini-alloc` |
| Net gas for a `harvest()` | ~80-120k | ~15-30k |

The vault retains **full Solidity ABI compatibility**: any DEX, wallet,
or frontend that speaks ERC-20/ERC-4626 can interact with it without
modification.

---

## 2. Module Map

```
src/
├── lib.rs          Entrypoint, storage layout, all #[public] methods
├── access.rs       AccessControl trait (Owner / Strategist / Paused guards)
├── constants.rs    Compile-time constants (ONE_ETHER, commit-reveal timings)
├── mev.rs          Pure functions for commit-reveal hashing
└── traits.rs       Strategy abstraction (IStrategy ABI + Rust trait)
```

### Dependency graph (compile-time)

```
lib.rs
 ├── access.rs      (AccessControl trait)
 ├── constants.rs   (REVEAL_DELAY_BLOCKS, ONE_ETHER, …)
 ├── mev.rs         (compute_commitment, b256↔u256 helpers)
 └── traits.rs      (IStrategy sol_interface, Strategy trait)
```

No circular dependencies.  Each module is a leaf; `lib.rs` is the sole
integration point.

---

## 3. Data Flow

### 3.1 Deposit

```
User ──[ETH]──► deposit()
                  │
                  ├─ require_not_paused()
                  ├─ compute shares (ERC-4626 ratio)
                  ├─ SSTORE: shares[user] += minted
                  ├─ SSTORE: cumulative_deposits[user] += assets
                  ├─ SSTORE: total_shares += minted
                  ├─ SSTORE: total_assets += assets
                  └─ LOG: Deposit(user, assets, minted, new_total_assets, new_total_shares)
```

### 3.2 Withdraw

```
User ──[shares]──► withdraw(share_amount)
                     │
                     ├─ require_not_paused()
                     ├─ check user balance ≥ share_amount
                     ├─ payout = (share_amount × total_assets) / total_shares
                     ├─ SSTORE: shares[user] -= share_amount
                     ├─ SSTORE: total_shares -= share_amount
                     ├─ SSTORE: total_assets -= payout
                     ├─ CALL: transfer_eth(user, payout)
                     └─ LOG: Withdraw(user, payout, share_amount, …)
```

### 3.3 Harvest (Commit-Reveal)

```
Strategist                          Contract
    │                                   │
    ├── off-chain: hash = keccak(yield ‖ salt)
    │                                   │
    ├── commit_harvest(hash) ──────────►│
    │                                   ├─ require_strategist
    │                                   ├─ SSTORE: commit_hashes[caller] = hash
    │                                   ├─ SSTORE: commit_blocks[caller] = block.number
    │                                   └─ LOG: HarvestCommitted(…)
    │                                   │
    │   ⏳ wait REVEAL_DELAY_BLOCKS      │
    │                                   │
    ├── reveal_harvest(yield, salt) ───►│
    │                                   ├─ require_strategist
    │                                   ├─ verify block window
    │                                   ├─ recompute = keccak(yield ‖ salt)
    │                                   ├─ assert recompute == stored hash
    │                                   ├─ SSTORE: total_assets += yield
    │                                   ├─ SSTORE: last_harvest = block.timestamp
    │                                   ├─ SSTORE: clear commitment slots
    │                                   └─ LOG: HarvestRevealed(…)
```

**Why this matters for MEV:**  During the commit phase, the yield
amount is hidden behind a keccak hash.  MEV searchers monitoring the
mempool see only 32 opaque bytes.  They cannot sandwich the harvest
because they don't know the direction or magnitude of the
`total_assets` change until the reveal, which happens in a later block.

### 3.4 Rebalance (Strategy Interaction)

```
Strategist ──► rebalance(amount)
                  │
                  ├─ require_strategist, require_not_paused
                  ├─ look up active_strategy address
                  ├─ assert registered
                  ├─ CALL: transfer_eth(strategy, amount)
                  └─ LOG: Rebalance(strategist, strategy, amount)
```

---

## 4. Strategy–Vault Separation

The vault owns **no yield logic itself**.  It is a pure accounting engine
(shares ↔ assets) with two extension points:

| Extension | Mechanism | When to use |
|---|---|---|
| `IStrategy` (sol_interface) | Cross-contract ABI call | External strategies deployed as separate contracts |
| `Strategy` (Rust trait) | Compiled into the same WASM | Embedded logic (idle yield, fixed APR simulation) |

This separation means:

- **Upgradeability:** Register a new strategy address without
  redeploying the vault.
- **Auditability:** The vault contract surface is small and self-contained;
  strategy risk is isolated.
- **Composability:** Any contract implementing `IStrategy` can plug in —
  lending pools, LP managers, staking wrappers, etc.

---

## 5. Access Control Model

```
         ┌───────────┐
         │   Owner   │ ── pause / unpause / emergency / add strategist
         └─────┬─────┘
               │ transfer_ownership + accept_ownership (2-step)
         ┌─────▼─────┐
         │  Pending   │
         │   Owner    │
         └───────────┘

         ┌───────────┐
         │Strategist │ ── commit_harvest / reveal_harvest / rebalance
         └───────────┘
           (N addresses, granted by Owner)
```

Guards are implemented as a **trait** (`AccessControl`) with default
methods, not hard-coded `if` checks.  This keeps the guard logic
unit-testable in isolation and allows future composition via Stylus
`#[inherit]`.

---

## 6. Storage Layout

All storage types are Solidity ABI-compatible (`StorageU256`, `StorageMap`,
etc.), laid out identically to how Solidity would pack them.  This means:

1. A Solidity proxy could upgrade to this Rust implementation (or vice
   versa) without storage slot conflicts.
2. Off-chain indexers (The Graph, Dune) can decode storage proofs using
   standard Solidity layout rules.

```
Slot 0   initialized     (bool)
Slot 1   total_assets     (uint256)
Slot 2   total_shares     (uint256)
Slot 3   shares           (mapping)
Slot 4   cumulative_deposits (mapping)
Slot 5   commit_hashes    (mapping)
Slot 6   commit_blocks    (mapping)
Slot 7   registered_strategies (mapping)
Slot 8   active_strategy  (address)
Slot 9   paused           (bool)
Slot 10  last_harvest     (uint256)
Slot 11  owner            (address)
Slot 12  pending_owner    (address)
Slot 13  strategists      (mapping)
```

---

## 7. Gas Optimisation Strategy

| Technique | Where | Impact |
|---|---|---|
| Global `total_assets` update | `reveal_harvest` | O(1) instead of O(N) per-user writes |
| Stylus storage caching | SDK-level | Eliminates redundant SLOAD within a single call |
| `opt-level = "s"` + LTO | `Cargo.toml` | Smallest WASM binary → less activation gas |
| `panic = "abort"` | `Cargo.toml` | No unwinding tables → smaller binary |
| `#[no_std]` | `lib.rs` | No stdlib bloat in the WASM |
| `mini-alloc` | Default SDK feature | Minimal heap allocator |
| Commitment as `U256` | `mev.rs` | Avoids `FixedBytes<32>` storage overhead; same slot size |

---

## 8. Security Model

| Threat | Mitigation |
|---|---|
| Reentrancy | Stylus reverts on reentrant calls by default (`reentrant` feature NOT enabled) |
| MEV / sandwich attacks | Commit-reveal harvest with block-based timing window |
| Owner key compromise | Two-step ownership transfer; emergency drain as last resort |
| Strategy rug | Strategies are registered explicitly; vault owner can remove at any time |
| Integer overflow | `U256` arithmetic; Rust panics on overflow in debug, wraps in release — but Stylus `panic = "abort"` reverts the tx |
| Stale commitments | Commitments expire after `COMMIT_EXPIRY_BLOCKS`; expired slots are auto-cleared on next reveal attempt |

---

## 9. Future Work

- **Multi-strategy allocation:** Weighted deployment across N strategies
  with a `rebalance_all()` batch function.
- **ERC-4626 full compliance:** Implement the complete `IERC4626`
  interface for maximum composability.
- **Time-weighted average price (TWAP):** On-chain oracle for
  `price_per_share` history.
- **Formal verification:** Expand the stubs in `formal/` into full
  Certora or Halmos specs.
