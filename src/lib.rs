#![cfg_attr(not(any(feature = "export-abi", test)), no_main)]
extern crate alloc;

mod access;
pub mod constants;
pub mod mev;
pub mod traits;

use alloy_sol_types::sol;
use stylus_sdk::{
    alloy_primitives::{Address, FixedBytes, U256},
    block, call, evm, msg,
    prelude::*,
    storage::{StorageAddress, StorageBool, StorageMap, StorageU256},
};

use access::AccessControl;
use constants::{COMMIT_EXPIRY_BLOCKS, REVEAL_DELAY_BLOCKS};
use mev::{b256_to_u256, compute_commitment, u256_to_b256};

// ════════════════════════════════════════════════════════════════════════════
//  ABI-compatible events — every state change is traceable
// ════════════════════════════════════════════════════════════════════════════

sol! {
    // ── Lifecycle ────────────────────────────────────────────────────
    event Initialized(address indexed owner);
    event Deposit(
        address indexed depositor,
        uint256 assets,
        uint256 shares_minted,
        uint256 new_total_assets,
        uint256 new_total_shares
    );
    event Withdraw(
        address indexed withdrawer,
        uint256 assets,
        uint256 shares_burned,
        uint256 new_total_assets,
        uint256 new_total_shares
    );

    // ── Commit-reveal harvest (MEV protection) ──────────────────────
    event HarvestCommitted(
        address indexed strategist,
        bytes32 indexed commitment,
        uint256 commit_block
    );
    event HarvestRevealed(
        address indexed strategist,
        uint256 yield_amount,
        uint256 new_total_assets,
        uint256 timestamp
    );
    event CommitmentCancelled(address indexed strategist);

    // ── Strategy registry ───────────────────────────────────────────
    event StrategyRegistered(address indexed strategy, address indexed by);
    event StrategyRemoved(address indexed strategy, address indexed by);
    event Rebalance(
        address indexed strategist,
        address indexed strategy,
        uint256 assets_deployed
    );

    // ── Access control ──────────────────────────────────────────────
    event StrategistAdded(address indexed account, address indexed by);
    event StrategistRemoved(address indexed account, address indexed by);
    event OwnershipTransferStarted(
        address indexed current_owner,
        address indexed pending_owner
    );
    event OwnershipTransferred(
        address indexed previous_owner,
        address indexed new_owner
    );

    // ── Circuit breaker ─────────────────────────────────────────────
    event VaultPaused(address indexed by);
    event VaultUnpaused(address indexed by);
    event EmergencyWithdraw(address indexed owner, uint256 total_assets);

    // ── Errors ──────────────────────────────────────────────────────
    error ZeroDeposit();
    error ZeroWithdraw();
    error InsufficientShares(uint256 requested, uint256 available);
    error VaultIsPaused();
    error Unauthorized();
    error ZeroAddress();
    error TransferFailed();
    error AlreadyInitialized();
    error CommitmentNotFound();
    error RevealTooEarly(uint256 earliest_block, uint256 current_block);
    error RevealTooLate(uint256 deadline_block, uint256 current_block);
    error InvalidReveal();
    error CommitmentAlreadyPending();
    error StrategyNotRegistered(address strategy);
}

// ════════════════════════════════════════════════════════════════════════════
//  Typed error enum — Solidity ABI revert data on the wire
// ════════════════════════════════════════════════════════════════════════════

#[derive(SolidityError)]
pub enum VaultError {
    ZeroDeposit(ZeroDeposit),
    ZeroWithdraw(ZeroWithdraw),
    InsufficientShares(InsufficientShares),
    VaultIsPaused(VaultIsPaused),
    Unauthorized(Unauthorized),
    ZeroAddress(ZeroAddress),
    TransferFailed(TransferFailed),
    AlreadyInitialized(AlreadyInitialized),
    CommitmentNotFound(CommitmentNotFound),
    RevealTooEarly(RevealTooEarly),
    RevealTooLate(RevealTooLate),
    InvalidReveal(InvalidReveal),
    CommitmentAlreadyPending(CommitmentAlreadyPending),
    StrategyNotRegistered(StrategyNotRegistered),
}

// ════════════════════════════════════════════════════════════════════════════
//  Contract storage layout
// ════════════════════════════════════════════════════════════════════════════

#[storage]
#[entrypoint]
pub struct DeFiVault {
    // ── Core accounting ──────────────────────────────────────────────
    initialized: StorageBool,
    total_assets: StorageU256,
    total_shares: StorageU256,
    shares: StorageMap<Address, StorageU256>,
    cumulative_deposits: StorageMap<Address, StorageU256>,

    // ── Commit-reveal (MEV protection) ──────────────────────────────
    /// keccak256(yield_amount ‖ salt) stored as U256.
    commit_hashes: StorageMap<Address, StorageU256>,
    /// Block number at which the commitment was made.
    commit_blocks: StorageMap<Address, StorageU256>,

    // ── Strategy registry ───────────────────────────────────────────
    /// Whether a given address is a registered strategy contract.
    registered_strategies: StorageMap<Address, StorageBool>,
    /// Currently active strategy (receives capital on `rebalance`).
    active_strategy: StorageAddress,

    // ── Operational state ───────────────────────────────────────────
    paused: StorageBool,
    last_harvest: StorageU256,

    // ── Access control ──────────────────────────────────────────────
    owner: StorageAddress,
    pending_owner: StorageAddress,
    strategists: StorageMap<Address, StorageBool>,
}

// ════════════════════════════════════════════════════════════════════════════
//  Public (external) API
// ════════════════════════════════════════════════════════════════════════════

#[public]
impl DeFiVault {
    // ── Initializer ──────────────────────────────────────────────────

    /// One-time setup.  Sets the caller as `owner` and first `strategist`.
    /// Must be called immediately after deployment (Stylus has no constructor).
    pub fn initialize(&mut self) -> Result<(), VaultError> {
        self.require_not_initialized()?;

        let caller = msg::sender();
        self.initialized.set(true);
        self.owner.set(caller);
        self.strategists.setter(caller).set(true);

        evm::log(Initialized { owner: caller });
        Ok(())
    }

    // ── Deposit / Withdraw ───────────────────────────────────────────

    /// Deposit ETH and receive proportional vault shares.
    ///
    /// Share ratio follows the ERC-4626 model:
    ///   `shares = (assets * total_shares) / total_assets`
    /// with a 1:1 bootstrap when the vault is empty.
    #[payable]
    pub fn deposit(&mut self) -> Result<U256, VaultError> {
        self.require_not_paused()?;

        let assets = msg::value();
        if assets == U256::ZERO {
            return Err(VaultError::ZeroDeposit(ZeroDeposit {}));
        }

        let total_assets = self.total_assets.get();
        let total_shares = self.total_shares.get();

        let shares_to_mint = if total_shares == U256::ZERO || total_assets == U256::ZERO {
            assets
        } else {
            (assets * total_shares) / total_assets
        };

        let depositor = msg::sender();

        let prev = self.shares.get(depositor);
        self.shares.setter(depositor).set(prev + shares_to_mint);

        let prev_cum = self.cumulative_deposits.get(depositor);
        self.cumulative_deposits
            .setter(depositor)
            .set(prev_cum + assets);

        let new_total_shares = total_shares + shares_to_mint;
        let new_total_assets = total_assets + assets;
        self.total_shares.set(new_total_shares);
        self.total_assets.set(new_total_assets);

        evm::log(Deposit {
            depositor,
            assets,
            shares_minted: shares_to_mint,
            new_total_assets,
            new_total_shares,
        });

        Ok(shares_to_mint)
    }

    /// Burn `share_amount` shares and receive the proportional ETH back.
    pub fn withdraw(&mut self, share_amount: U256) -> Result<U256, VaultError> {
        self.require_not_paused()?;

        if share_amount == U256::ZERO {
            return Err(VaultError::ZeroWithdraw(ZeroWithdraw {}));
        }

        let caller = msg::sender();
        let user_shares = self.shares.get(caller);

        if user_shares < share_amount {
            return Err(VaultError::InsufficientShares(InsufficientShares {
                requested: share_amount,
                available: user_shares,
            }));
        }

        let total_assets = self.total_assets.get();
        let total_shares = self.total_shares.get();
        let payout = (share_amount * total_assets) / total_shares;

        let new_total_shares = total_shares - share_amount;
        let new_total_assets = total_assets - payout;

        self.shares.setter(caller).set(user_shares - share_amount);
        self.total_shares.set(new_total_shares);
        self.total_assets.set(new_total_assets);

        call::transfer_eth(caller, payout)
            .map_err(|_| VaultError::TransferFailed(TransferFailed {}))?;

        evm::log(Withdraw {
            withdrawer: caller,
            assets: payout,
            shares_burned: share_amount,
            new_total_assets,
            new_total_shares,
        });

        Ok(payout)
    }

    // ── MEV-protected harvest (commit-reveal) ────────────────────────

    /// **Phase 1** — publish an opaque commitment.
    ///
    /// The strategist computes `commitment = keccak256(yield_amount ‖ salt)`
    /// off-chain and submits the hash.  MEV bots see only 32 opaque bytes
    /// and cannot sandwich the upcoming harvest.
    pub fn commit_harvest(&mut self, commitment: FixedBytes<32>) -> Result<(), VaultError> {
        self.require_strategist()?;
        self.require_not_paused()?;

        let caller = msg::sender();

        let existing = self.commit_hashes.get(caller);
        if existing != U256::ZERO {
            let commit_block = self.commit_blocks.get(caller);
            let current_block = U256::from(block::number());
            let deadline = commit_block + COMMIT_EXPIRY_BLOCKS;
            if current_block <= deadline {
                return Err(VaultError::CommitmentAlreadyPending(
                    CommitmentAlreadyPending {},
                ));
            }
            // Stale commitment — allow overwrite silently
        }

        let current_block = U256::from(block::number());
        self.commit_hashes
            .setter(caller)
            .set(b256_to_u256(commitment));
        self.commit_blocks.setter(caller).set(current_block);

        evm::log(HarvestCommitted {
            strategist: caller,
            commitment,
            commit_block: current_block,
        });

        Ok(())
    }

    /// **Phase 2** — reveal the yield amount and salt, execute the harvest.
    ///
    /// The contract recomputes `keccak256(yield_amount ‖ salt)` and verifies
    /// it matches the stored commitment.  The reveal must happen within the
    /// `[REVEAL_DELAY_BLOCKS, COMMIT_EXPIRY_BLOCKS]` window.
    ///
    /// Gas optimisation: instead of N storage writes per depositor, only
    /// `total_assets` is updated.  Every share-holder's entitlement rises
    /// automatically because `price_per_share = total_assets / total_shares`.
    pub fn reveal_harvest(
        &mut self,
        yield_amount: U256,
        salt: FixedBytes<32>,
    ) -> Result<(), VaultError> {
        self.require_strategist()?;
        self.require_not_paused()?;

        let caller = msg::sender();

        // ── Retrieve commitment ──────────────────────────────────────
        let stored_hash = self.commit_hashes.get(caller);
        if stored_hash == U256::ZERO {
            return Err(VaultError::CommitmentNotFound(CommitmentNotFound {}));
        }

        let commit_block = self.commit_blocks.get(caller);
        let current_block = U256::from(block::number());

        // ── Timing window checks ─────────────────────────────────────
        let earliest = commit_block + REVEAL_DELAY_BLOCKS;
        if current_block < earliest {
            return Err(VaultError::RevealTooEarly(RevealTooEarly {
                earliest_block: earliest,
                current_block,
            }));
        }

        let deadline = commit_block + COMMIT_EXPIRY_BLOCKS;
        if current_block > deadline {
            // Expired — clear and reject.
            self.commit_hashes.setter(caller).set(U256::ZERO);
            self.commit_blocks.setter(caller).set(U256::ZERO);
            return Err(VaultError::RevealTooLate(RevealTooLate {
                deadline_block: deadline,
                current_block,
            }));
        }

        // ── Hash verification ────────────────────────────────────────
        let computed = compute_commitment(yield_amount, salt);
        if b256_to_u256(computed) != stored_hash {
            return Err(VaultError::InvalidReveal(InvalidReveal {}));
        }

        // ── Apply harvest ────────────────────────────────────────────
        let new_total = self.total_assets.get() + yield_amount;
        self.total_assets.set(new_total);

        let ts = U256::from(block::timestamp());
        self.last_harvest.set(ts);

        // Clear commitment slot.
        self.commit_hashes.setter(caller).set(U256::ZERO);
        self.commit_blocks.setter(caller).set(U256::ZERO);

        evm::log(HarvestRevealed {
            strategist: caller,
            yield_amount,
            new_total_assets: new_total,
            timestamp: ts,
        });

        Ok(())
    }

    /// Cancel an active commitment (before or after expiry).
    pub fn cancel_commitment(&mut self) -> Result<(), VaultError> {
        self.require_strategist()?;

        let caller = msg::sender();
        if self.commit_hashes.get(caller) == U256::ZERO {
            return Err(VaultError::CommitmentNotFound(CommitmentNotFound {}));
        }

        self.commit_hashes.setter(caller).set(U256::ZERO);
        self.commit_blocks.setter(caller).set(U256::ZERO);

        evm::log(CommitmentCancelled {
            strategist: caller,
        });

        Ok(())
    }

    // ── Strategy registry ────────────────────────────────────────────

    /// Register an external strategy contract.
    pub fn register_strategy(&mut self, strategy: Address) -> Result<(), VaultError> {
        self.require_owner()?;
        if strategy == Address::ZERO {
            return Err(VaultError::ZeroAddress(ZeroAddress {}));
        }
        self.registered_strategies.setter(strategy).set(true);

        let caller = msg::sender();
        evm::log(StrategyRegistered {
            strategy,
            by: caller,
        });
        Ok(())
    }

    /// Unregister an external strategy.  Clears `active_strategy` if it
    /// was the one being removed.
    pub fn remove_strategy(&mut self, strategy: Address) -> Result<(), VaultError> {
        self.require_owner()?;
        self.registered_strategies.setter(strategy).set(false);

        if self.active_strategy.get() == strategy {
            self.active_strategy.set(Address::ZERO);
        }

        let caller = msg::sender();
        evm::log(StrategyRemoved {
            strategy,
            by: caller,
        });
        Ok(())
    }

    /// Set the currently active strategy that `rebalance` will target.
    pub fn set_active_strategy(&mut self, strategy: Address) -> Result<(), VaultError> {
        self.require_owner()?;
        if strategy != Address::ZERO && !self.registered_strategies.get(strategy) {
            return Err(VaultError::StrategyNotRegistered(StrategyNotRegistered {
                strategy,
            }));
        }
        self.active_strategy.set(strategy);
        Ok(())
    }

    /// Deploy `amount` of ETH to the active strategy contract.
    ///
    /// Emits `Rebalance` for off-chain tracking.  The actual capital
    /// movement happens via a value-carrying call to the strategy.
    pub fn rebalance(&mut self, amount: U256) -> Result<(), VaultError> {
        self.require_strategist()?;
        self.require_not_paused()?;

        let strategy = self.active_strategy.get();
        if strategy == Address::ZERO || !self.registered_strategies.get(strategy) {
            return Err(VaultError::StrategyNotRegistered(StrategyNotRegistered {
                strategy,
            }));
        }

        call::transfer_eth(strategy, amount)
            .map_err(|_| VaultError::TransferFailed(TransferFailed {}))?;

        evm::log(Rebalance {
            strategist: msg::sender(),
            strategy,
            assets_deployed: amount,
        });

        Ok(())
    }

    // ── Views ────────────────────────────────────────────────────────

    /// Current ETH value of one share (18-decimal precision).
    pub fn price_per_share(&self) -> Result<U256, VaultError> {
        let total_shares = self.total_shares.get();
        if total_shares == U256::ZERO {
            return Ok(constants::ONE_ETHER);
        }
        Ok((self.total_assets.get() * constants::ONE_ETHER) / total_shares)
    }

    /// Preview shares that a given deposit would mint.
    pub fn preview_deposit(&self, assets: U256) -> Result<U256, VaultError> {
        let ta = self.total_assets.get();
        let ts = self.total_shares.get();
        if ts == U256::ZERO || ta == U256::ZERO {
            return Ok(assets);
        }
        Ok((assets * ts) / ta)
    }

    /// Preview ETH that burning `share_amount` would return.
    pub fn preview_withdraw(&self, share_amount: U256) -> Result<U256, VaultError> {
        let ts = self.total_shares.get();
        if ts == U256::ZERO {
            return Ok(U256::ZERO);
        }
        Ok((share_amount * self.total_assets.get()) / ts)
    }

    pub fn total_assets(&self) -> Result<U256, VaultError> {
        Ok(self.total_assets.get())
    }

    pub fn total_shares(&self) -> Result<U256, VaultError> {
        Ok(self.total_shares.get())
    }

    pub fn shares_of(&self, account: Address) -> Result<U256, VaultError> {
        Ok(self.shares.get(account))
    }

    pub fn is_paused(&self) -> Result<bool, VaultError> {
        Ok(self.paused.get())
    }

    pub fn last_harvest_timestamp(&self) -> Result<U256, VaultError> {
        Ok(self.last_harvest.get())
    }

    pub fn get_active_strategy(&self) -> Result<Address, VaultError> {
        Ok(self.active_strategy.get())
    }

    pub fn is_registered_strategy(&self, strategy: Address) -> Result<bool, VaultError> {
        Ok(self.registered_strategies.get(strategy))
    }

    /// Return the commitment hash and block for a given strategist.
    /// Returns `(0x0, 0)` if no commitment is pending.
    pub fn get_commitment(
        &self,
        account: Address,
    ) -> Result<(FixedBytes<32>, U256), VaultError> {
        let hash = u256_to_b256(self.commit_hashes.get(account));
        let blk = self.commit_blocks.get(account);
        Ok((hash, blk))
    }

    // ── Admin ────────────────────────────────────────────────────────

    pub fn pause(&mut self) -> Result<(), VaultError> {
        self.require_owner()?;
        self.paused.set(true);
        evm::log(VaultPaused { by: msg::sender() });
        Ok(())
    }

    pub fn unpause(&mut self) -> Result<(), VaultError> {
        self.require_owner()?;
        self.paused.set(false);
        evm::log(VaultUnpaused { by: msg::sender() });
        Ok(())
    }

    /// Drain all ETH to the owner.  Auto-pauses the vault.
    pub fn emergency_withdraw(&mut self) -> Result<(), VaultError> {
        self.require_owner()?;

        let owner = self.owner.get();
        let balance = self.total_assets.get();

        self.paused.set(true);
        self.total_assets.set(U256::ZERO);

        call::transfer_eth(owner, balance)
            .map_err(|_| VaultError::TransferFailed(TransferFailed {}))?;

        evm::log(EmergencyWithdraw {
            owner,
            total_assets: balance,
        });
        Ok(())
    }

    pub fn add_strategist(&mut self, account: Address) -> Result<(), VaultError> {
        self.require_owner()?;
        if account == Address::ZERO {
            return Err(VaultError::ZeroAddress(ZeroAddress {}));
        }
        self.strategists.setter(account).set(true);

        let caller = msg::sender();
        evm::log(StrategistAdded {
            account,
            by: caller,
        });
        Ok(())
    }

    pub fn remove_strategist(&mut self, account: Address) -> Result<(), VaultError> {
        self.require_owner()?;
        self.strategists.setter(account).set(false);

        let caller = msg::sender();
        evm::log(StrategistRemoved {
            account,
            by: caller,
        });
        Ok(())
    }

    pub fn transfer_ownership(&mut self, new_owner: Address) -> Result<(), VaultError> {
        self.require_owner()?;
        if new_owner == Address::ZERO {
            return Err(VaultError::ZeroAddress(ZeroAddress {}));
        }
        self.pending_owner.set(new_owner);

        evm::log(OwnershipTransferStarted {
            current_owner: self.owner.get(),
            pending_owner: new_owner,
        });
        Ok(())
    }

    pub fn accept_ownership(&mut self) -> Result<(), VaultError> {
        let caller = msg::sender();
        if caller != self.pending_owner.get() {
            return Err(VaultError::Unauthorized(Unauthorized {}));
        }
        let previous = self.owner.get();
        self.owner.set(caller);
        self.pending_owner.set(Address::ZERO);

        evm::log(OwnershipTransferred {
            previous_owner: previous,
            new_owner: caller,
        });
        Ok(())
    }

    pub fn owner(&self) -> Result<Address, VaultError> {
        Ok(self.owner.get())
    }

    pub fn is_strategist(&self, account: Address) -> Result<bool, VaultError> {
        Ok(self.strategists.get(account))
    }

    // ── Receive ETH (plain transfers) ────────────────────────────────

    #[payable]
    #[receive]
    pub fn receive_eth(&mut self) -> Result<(), VaultError> {
        Ok(())
    }
}

// ════════════════════════════════════════════════════════════════════════════
//  AccessControl implementation — wires the trait to concrete storage
// ════════════════════════════════════════════════════════════════════════════

impl AccessControl for DeFiVault {
    fn owner_address(&self) -> Address {
        self.owner.get()
    }

    fn is_strategist_internal(&self, account: Address) -> bool {
        self.strategists.get(account)
    }

    fn is_paused_internal(&self) -> bool {
        self.paused.get()
    }

    fn is_initialized_internal(&self) -> bool {
        self.initialized.get()
    }
}
