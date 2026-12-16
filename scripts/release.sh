#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
repo="WilliamThogersen/capsa"
tap_repo="WilliamThogersen/homebrew-tap"

[ -z "$(git -C "$root" status --porcelain)" ] || { echo "commit your changes first" >&2; exit 1; }
[ "$(git -C "$root" rev-parse HEAD)" = "$(git -C "$root" rev-parse origin/main)" ] || { echo "release from main as pushed to origin" >&2; exit 1; }
"$root/scripts/check.sh"

out="$("$root/scripts/bundle.sh" | tail -2)"
tarball="$(echo "$out" | head -1)"
sha="$(echo "$out" | tail -1)"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not a version: $version" >&2; exit 1; }
[[ "$sha" =~ ^[0-9a-f]{64}$ ]] || { echo "not a sha256: $sha" >&2; exit 1; }

notes="$root/packaging/release-notes/$version.md"
[ -f "$notes" ] || { echo "write $notes first" >&2; exit 1; }
gh release create "v$version" "$tarball" -R "$repo" --target main --title "Capsa $version" --notes-file "$notes"

tap="$(mktemp -d)/tap"
gh repo clone "$tap_repo" "$tap" -- --depth 1
mkdir -p "$tap/Casks"
sed -e "s/@VERSION@/$version/" -e "s/@SHA256_ARM64@/$sha/" "$root/packaging/homebrew/Casks/capsa.rb.in" >"$tap/Casks/capsa.rb"
git -C "$tap" add Casks/capsa.rb
git -C "$tap" -c user.name="$(git -C "$root" config user.name)" -c user.email="$(git -C "$root" config user.email)" commit -m "capsa $version"
git -C "$tap" push
git -C "$root" fetch --tags -q origin
echo "released Capsa $version: brew upgrade --cask capsa"
