# Stylus DeFi Vault

> Production-grade Automated DeFi Vault on **Arbitrum Stylus** (Rust/WASM) with MEV-protected harvests, pluggable strategy architecture, and formal verification stubs.

---

## Architecture

```
stylus-defi-vault/
├── src/
│   ├── lib.rs          # Entrypoint, storage layout, all public methods
│   ├── access.rs       # AccessControl trait (Owner / Strategist / Pause guards)
│   ├── constants.rs    # Compile-time constants (timing windows, precision base)
│   ├── mev.rs          # Commit-reveal hashing (keccak256 helpers)
│   ├── traits.rs       # Strategy abstraction (IStrategy ABI + Rust trait)
│   └── main.rs         # ABI export entrypoint
├── scripts/
│   └── deploy.sh       # Build → check → deploy → verify pipeline
├── tests/
│   ├── integration.rs  # Lifecycle, access control, commit-reveal, strategy tests
│   └── gas_report.rs   # Gas snapshot benchmarks for every public function
├── docs/
│   └── ARCHITECTURE.md # Data flow diagrams, module map, security model
├── formal/
│   ├── invariants.sol  # 8 protocol invariants (Certora / Foundry / Halmos ready)
│   └── README.md       # How to run the prover
├── Cargo.toml
├── rust-toolchain.toml
└── .env.example
```

For a deep-dive into data flow, storage layout, and design rationale see [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

---

## Tech Stack

| Layer | Technology | Why |
|---|---|---|
| **Smart Contract** | Rust + Stylus SDK 0.10 | WASM execution on Arbitrum — ~10x gas savings vs Solidity EVM bytecode |
| **Primitives** | Alloy (alloy-primitives, alloy-sol-types) | Production-grade, Solidity ABI-compatible Rust types |
| **MEV Protection** | Commit-reveal (keccak256) | Block-based timing window prevents sandwich attacks on harvest |
| **Strategy Layer** | `IStrategy` sol_interface + Rust `Strategy` trait | Cross-contract calls to external strategies + zero-cost in-binary composition |
| **Formal Verification** | Certora / Halmos / Foundry stubs | 8 protocol invariants covering accounting, access, and commitment consistency |
| **Deployment** | cargo-stylus CLI | Reproducible Docker-based deploy + on-chain verification |
| **Chain** | Arbitrum Sepolia / Arbitrum One | L2 with native WASM support via Stylus |
| **Toolchain** | Rust 1.83, wasm32-unknown-unknown | Pinned for reproducible builds |

---

## Why This Project?

### The Problem

Existing DeFi vaults (Yearn V2, ERC-4626 vaults) are written in Solidity and pay full EVM gas prices for state-heavy operations like yield accounting, batch harvests, and share-price recomputation. On L1, a single harvest can cost $50-200+. Worse, public harvest calls are routinely sandwiched by MEV bots, extracting value from depositors.

### The Solution

Arbitrum Stylus lets contracts run as **WASM** alongside the EVM, sharing the same state trie and ABI format. Rust code compiled to WASM executes compute-heavy logic at a fraction of the gas cost while remaining **fully interoperable** with Solidity contracts.

This vault pairs Stylus gas savings with a **commit-reveal harvest** to eliminate MEV extraction — the strategist commits an opaque hash, waits a block window, then reveals the yield amount. Searchers see only 32 opaque bytes during the commit phase.

### What This Vault Demonstrates

| Capability | Implementation |
|---|---|
| **ERC-4626-style share accounting** | Proportional mint/burn with `price_per_share` that rises as yield accrues |
| **MEV-protected harvest** | Two-phase commit-reveal with `REVEAL_DELAY_BLOCKS` / `COMMIT_EXPIRY_BLOCKS` timing |
| **Gas-optimized batch accounting** | Single `total_assets` update instead of N per-user writes — the ERC-4626 trick, but ~10x cheaper in WASM |
| **Pluggable strategy architecture** | `IStrategy` sol_interface for external contracts + `Strategy` Rust trait for in-binary logic |
| **Two-step ownership transfer** | Prevents accidental lockout (mirrors OpenZeppelin Ownable2Step) |
| **Role-based access control** | Decoupled `AccessControl` trait with Owner + Strategist roles |
| **Emergency circuit-breaker** | Pause + emergency drain with a single tx |
| **Formal verification stubs** | 8 invariants ready for Certora, Halmos, or Foundry fuzz testing |
| **Gas snapshot testing** | `tests/gas_report.rs` tracks gas cost of every function to catch regressions |
| **Complete event coverage** | Every state change emits an indexed event for off-chain traceability |

---

## How to Run

### Prerequisites

| Tool | Version | Install |
|---|---|---|
| Rust | 1.83+ | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` |
| WASM target | — | `rustup target add wasm32-unknown-unknown` |
| cargo-stylus | 0.5.6+ | `cargo install cargo-stylus` |
| Docker | 20+ | [docs.docker.com/get-docker](https://docs.docker.com/get-docker/) |

### 1. Clone and configure

```bash
git clone https://github.com/yehor-s/stylus-defi-vault.git
cd stylus-defi-vault
cp .env.example .env
# Edit .env → set PRIVATE_KEY (funded on Arbitrum Sepolia)
```

### 2. Build

```bash
cargo build --release --target wasm32-unknown-unknown
```

### 3. Run tests

```bash
# Unit + integration tests
cargo test

# Gas snapshots (print to stdout)
cargo test --test gas_report -- --nocapture
```

### 4. Export Solidity ABI

```bash
cargo run --features export-abi
```

### 5. Deploy to Arbitrum Sepolia

```bash
./scripts/deploy.sh              # full pipeline
./scripts/deploy.sh --check-only # validate without deploying
```

### 6. Interact

```bash
# Initialize the vault
cast send $VAULT "initialize()" --private-key $PK --rpc-url $RPC

# Deposit 0.1 ETH
cast send $VAULT "deposit()" --value 0.1ether --private-key $PK --rpc-url $RPC

# Check price per share
cast call $VAULT "pricePerShare()(uint256)" --rpc-url $RPC

# Commit a harvest (strategist)
COMMITMENT=$(cast keccak $(cast abi-encode "f(uint256,bytes32)" 1000000 0xdeadbeef...))
cast send $VAULT "commitHarvest(bytes32)" $COMMITMENT --private-key $PK --rpc-url $RPC

# Reveal after delay
cast send $VAULT "revealHarvest(uint256,bytes32)" 1000000 0xdeadbeef... --private-key $PK --rpc-url $RPC
```

---

## Contract API Reference

### Write Functions

| Function | Access | Description |
|---|---|---|
| `initialize()` | Anyone (once) | Sets caller as owner + strategist |
| `deposit()` | Anyone | Deposit ETH, receive proportional shares |
| `withdraw(uint256)` | Anyone | Burn shares, receive ETH |
| `commitHarvest(bytes32)` | Strategist | Phase 1: publish opaque commitment hash |
| `revealHarvest(uint256,bytes32)` | Strategist | Phase 2: reveal yield + salt, execute harvest |
| `cancelCommitment()` | Strategist | Cancel a pending commitment |
| `rebalance(uint256)` | Strategist | Deploy ETH to the active strategy |
| `registerStrategy(address)` | Owner | Register an external strategy contract |
| `removeStrategy(address)` | Owner | Unregister a strategy |
| `setActiveStrategy(address)` | Owner | Set the target for `rebalance` |
| `pause()` / `unpause()` | Owner | Circuit-breaker |
| `emergencyWithdraw()` | Owner | Drain all ETH to owner, auto-pause |
| `addStrategist(address)` | Owner | Grant strategist role |
| `removeStrategist(address)` | Owner | Revoke strategist role |
| `transferOwnership(address)` | Owner | Begin two-step transfer |
| `acceptOwnership()` | Pending owner | Complete ownership transfer |

### View Functions

| Function | Returns | Description |
|---|---|---|
| `totalAssets()` | `uint256` | Total ETH in the vault |
| `totalShares()` | `uint256` | Outstanding shares |
| `sharesOf(address)` | `uint256` | User's share balance |
| `pricePerShare()` | `uint256` | Current ETH per share (18 dec) |
| `previewDeposit(uint256)` | `uint256` | Shares that would be minted |
| `previewWithdraw(uint256)` | `uint256` | ETH that would be returned |
| `isPaused()` | `bool` | Vault pause state |
| `owner()` | `address` | Current owner |
| `isStrategist(address)` | `bool` | Role check |
| `getActiveStrategy()` | `address` | Current strategy target |
| `isRegisteredStrategy(address)` | `bool` | Strategy registry check |
| `getCommitment(address)` | `(bytes32, uint256)` | Pending commitment hash + block |
| `lastHarvestTimestamp()` | `uint256` | Timestamp of last harvest |

### Events (16 total)

| Event | Indexed Fields |
|---|---|
| `Initialized` | `owner` |
| `Deposit` | `depositor` |
| `Withdraw` | `withdrawer` |
| `HarvestCommitted` | `strategist`, `commitment` |
| `HarvestRevealed` | `strategist` |
| `CommitmentCancelled` | `strategist` |
| `StrategyRegistered` | `strategy`, `by` |
| `StrategyRemoved` | `strategy`, `by` |
| `Rebalance` | `strategist`, `strategy` |
| `StrategistAdded` | `account`, `by` |
| `StrategistRemoved` | `account`, `by` |
| `OwnershipTransferStarted` | `current_owner`, `pending_owner` |
| `OwnershipTransferred` | `previous_owner`, `new_owner` |
| `VaultPaused` | `by` |
| `VaultUnpaused` | `by` |
| `EmergencyWithdraw` | `owner` |

---

## Security Considerations

- **No reentrancy by default** — Stylus contracts revert on reentrant calls unless the `reentrant` feature is explicitly enabled. This vault does not enable it.
- **MEV protection** — Commit-reveal harvest with block-based timing prevents sandwich attacks. The yield amount is hidden behind a keccak256 hash during the commit phase.
- **Two-step ownership** — Prevents fat-finger transfers to an incorrect address.
- **Pause + emergency drain** — Owner can freeze all operations and recover funds.
- **No floating-point math** — All arithmetic uses `U256` integers.
- **Storage caching** — The Stylus SDK's built-in cache eliminates redundant SLOAD/SSTORE operations.
- **Formal invariants** — 8 protocol invariants in `formal/invariants.sol` ready for Certora/Halmos.

> **Disclaimer:** This contract is provided as a portfolio demonstration and has not been professionally audited. Do not use in production with real funds without a thorough security review.

---

## License

Dual-licensed under [MIT](https://opensource.org/licenses/MIT) or [Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0), at your option.
