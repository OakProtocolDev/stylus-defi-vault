#!/usr/bin/env bash
# ──────────────────────────────────────────────────────────────────────────────
# deploy.sh — Build, check, deploy, and verify the Stylus DeFi Vault
# ──────────────────────────────────────────────────────────────────────────────
#
# Usage:
#   ./scripts/deploy.sh                  # full pipeline: build → check → deploy → verify
#   ./scripts/deploy.sh --check-only     # just build + check (no deploy)
#   ./scripts/deploy.sh --export-abi     # print the Solidity ABI and exit
#
# Prerequisites:
#   • Rust 1.83+ with wasm32-unknown-unknown target
#   • cargo-stylus  ≥ 0.5.6   (cargo install cargo-stylus)
#   • Docker                    (needed for reproducible deploy)
#   • .env file at project root (see .env.example)
# ──────────────────────────────────────────────────────────────────────────────

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

RED='\033[0;31m'
GREEN='\033[0;32m'
CYAN='\033[0;36m'
BOLD='\033[1m'
NC='\033[0m'

info()  { echo -e "${CYAN}[INFO]${NC}  $*"; }
ok()    { echo -e "${GREEN}[OK]${NC}    $*"; }
err()   { echo -e "${RED}[ERR]${NC}   $*" >&2; }

# ── Load environment ─────────────────────────────────────────────────────────

if [[ -f "$PROJECT_ROOT/.env" ]]; then
    set -a
    # shellcheck disable=SC1091
    source "$PROJECT_ROOT/.env"
    set +a
fi

PRIVATE_KEY="${PRIVATE_KEY:?Set PRIVATE_KEY in .env}"
RPC_URL="${RPC_URL:-https://sepolia-rollup.arbitrum.io/rpc}"

# ── ABI export shortcut ─────────────────────────────────────────────────────

if [[ "${1:-}" == "--export-abi" ]]; then
    info "Exporting Solidity ABI..."
    cd "$PROJECT_ROOT"
    cargo run --features export-abi --target-dir target/abi-export 2>/dev/null
    exit 0
fi

# ── Step 1: Build ────────────────────────────────────────────────────────────

info "Building release WASM binary..."
cd "$PROJECT_ROOT"
cargo build --release --target wasm32-unknown-unknown
ok "Build succeeded."

# ── Step 2: Check ────────────────────────────────────────────────────────────

info "Running cargo stylus check (validates WASM against on-chain constraints)..."
cargo stylus check --endpoint "$RPC_URL"
ok "Contract passes on-chain validation."

if [[ "${1:-}" == "--check-only" ]]; then
    ok "Check-only mode — skipping deploy."
    exit 0
fi

# ── Step 3: Deploy ───────────────────────────────────────────────────────────

info "Deploying to ${BOLD}Arbitrum Sepolia${NC}..."
DEPLOY_OUTPUT=$(cargo stylus deploy \
    --private-key="$PRIVATE_KEY" \
    --endpoint "$RPC_URL" \
    --verbose 2>&1)

echo "$DEPLOY_OUTPUT"

DEPLOY_TX=$(echo "$DEPLOY_OUTPUT" | grep -oP 'deployment tx hash: \K0x[0-9a-fA-F]+' || true)

if [[ -z "$DEPLOY_TX" ]]; then
    err "Could not parse deployment tx hash from output."
    exit 1
fi

ok "Deployed.  tx = ${BOLD}$DEPLOY_TX${NC}"

# ── Step 4: Verify ───────────────────────────────────────────────────────────

info "Verifying contract (reproducible build via Docker)..."
cargo stylus verify \
    --deployment-tx="$DEPLOY_TX" \
    --endpoint "$RPC_URL"
ok "Contract verified on-chain."

echo ""
echo -e "${GREEN}${BOLD}✓ Deployment complete.${NC}"
echo -e "  Deployment tx : $DEPLOY_TX"
echo -e "  Network       : Arbitrum Sepolia"
echo -e "  RPC           : $RPC_URL"
