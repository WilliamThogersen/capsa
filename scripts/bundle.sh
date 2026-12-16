#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
source "$root/scripts/sdk.sh"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -1)"
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
[ "$(uname -m)" = "arm64" ] || { echo "build Capsa on an Apple silicon Mac" >&2; exit 1; }
identity="Capsa Code Signing"
security find-certificate -c "$identity" >/dev/null 2>&1 || { echo "no \"$identity\" in the keychain; run scripts/signing-identity.sh once" >&2; exit 1; }

cargo build --release --manifest-path "$root/Cargo.toml" >&2

dist="$root/dist"
app="$dist/Capsa.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/target/release/capsa" "$app/Contents/MacOS/capsa"
cp "$root/assets/Capsa.icns" "$app/Contents/Resources/Capsa.icns"
sed "s/@VERSION@/$version/g" "$root/packaging/macos/Info.plist.in" >"$app/Contents/Info.plist"
plutil -lint "$app/Contents/Info.plist" >/dev/null
min_macos="$(plutil -extract LSMinimumSystemVersion raw "$app/Contents/Info.plist")"
minos="$(vtool -show-build "$app/Contents/MacOS/capsa" | awk '/minos/ {print $2}')"
[ "$(printf '%s\n%s\n' "$minos" "$min_macos" | sort -V | tail -1)" = "$min_macos" ] || { echo "capsa needs macOS $minos, Info.plist promises $min_macos" >&2; exit 1; }
codesign --force --sign "$identity" --identifier app.capsa --timestamp=none "$app"
codesign --verify --strict "$app"
codesign -d -r- "$app" 2>&1 | grep -qE 'certificate (leaf|root) = H' || { echo "Capsa.app is not signed with $identity" >&2; exit 1; }

tarball="$dist/Capsa-$version-arm64.tar.gz"
tar -C "$dist" -czf "$tarball" Capsa.app
echo "$tarball"
shasum -a 256 "$tarball" | cut -d' ' -f1
