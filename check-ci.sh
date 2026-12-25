#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")"

RUST_ONLY=0
for arg in "$@"; do
    case "$arg" in
        --rust-only)
            RUST_ONLY=1
            ;;
        *)
            echo "[ERROR] Unknown argument: $arg"
            echo "Usage: $0 [--rust-only]"
            exit 1
            ;;
    esac
done

echo "=================================================="
echo " zk-attendance-tool - Pre-push CI Check"
echo "=================================================="

if [ "$RUST_ONLY" -eq 0 ]; then
    echo
    echo "[1/4] Frontend checks (web/)..."
    (
        cd web
        if [ ! -d node_modules ]; then
            echo "[INFO] web/node_modules missing, running npm ci..."
            npm ci --no-audit --no-fund
        fi
        npm run lint
        npm test
        npm run check-i18n
        npm run build
    )
else
    echo
    echo "[1/4] Frontend checks skipped (--rust-only)."
fi

echo
echo "[2/4] Rust format (cargo fmt)..."
cargo fmt --all
cargo fmt --all -- --check

echo
echo "[3/4] Rust clippy (cargo clippy --workspace --all-targets)..."
cargo clippy --workspace --all-targets

echo
echo "[4/4] Rust tests (cargo test --workspace)..."
cargo test --workspace

if [ -n "$(git status -s -- crates/zk-api/assets/web 2>/dev/null || true)" ]; then
    echo
    echo "[WARN] Built web assets changed. Remember to commit crates/zk-api/assets/web before pushing:"
    git status -s -- crates/zk-api/assets/web
fi

echo
echo "=================================================="
echo " [PASS] All checks passed!"
echo "=================================================="
