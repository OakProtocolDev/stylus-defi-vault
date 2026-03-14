use stylus_sdk::{alloy_primitives::Address, msg};

use crate::{AlreadyInitialized, Unauthorized, VaultError, VaultIsPaused};

/// Role-based access control trait.
///
/// Implemented by the vault to keep guard logic decoupled from business logic.
/// Each guard reads storage through the trait methods instead of reaching into
/// concrete fields, making it straightforward to swap storage backends or
/// compose with other contracts via `#[inherit]`.
pub trait AccessControl {
    fn owner_address(&self) -> Address;
    fn is_strategist_internal(&self, account: Address) -> bool;
    fn is_paused_internal(&self) -> bool;
    fn is_initialized_internal(&self) -> bool;

    fn require_owner(&self) -> Result<(), VaultError> {
        if msg::sender() != self.owner_address() {
            return Err(VaultError::Unauthorized(Unauthorized {}));
        }
        Ok(())
    }

    fn require_strategist(&self) -> Result<(), VaultError> {
        let caller = msg::sender();
        if caller != self.owner_address() && !self.is_strategist_internal(caller) {
            return Err(VaultError::Unauthorized(Unauthorized {}));
        }
        Ok(())
    }

    fn require_not_paused(&self) -> Result<(), VaultError> {
        if self.is_paused_internal() {
            return Err(VaultError::VaultIsPaused(VaultIsPaused {}));
        }
        Ok(())
    }

    fn require_not_initialized(&self) -> Result<(), VaultError> {
        if self.is_initialized_internal() {
            return Err(VaultError::AlreadyInitialized(AlreadyInitialized {}));
        }
        Ok(())
    }
}
