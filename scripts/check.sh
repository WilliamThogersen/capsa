#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
source scripts/sdk.sh

echo "== cargo fmt --check"
cargo fmt --check
echo "== cargo clippy"
cargo clippy --all-targets -- -D warnings
echo "== cargo test"
cargo test
echo "== no comments"
scripts/check-no-comments.sh
echo "All checks passed."
