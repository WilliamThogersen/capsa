#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
app="$HOME/Applications/Capsa.app"
bin="$HOME/.local/bin"
agent="$HOME/Library/LaunchAgents/app.capsa.plist"
login=1

for arg in "$@"; do
  case "$arg" in
    --no-login) login=0 ;;
    *) echo "usage: scripts/install.sh [--no-login]" >&2; exit 1 ;;
  esac
done

export DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer
export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)"

cargo build --release --manifest-path "$root/Cargo.toml"

pkill -x capsa 2>/dev/null || true
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$bin"
cp "$root/target/release/capsa" "$app/Contents/MacOS/capsa"
cp "$root/assets/Capsa.icns" "$app/Contents/Resources/Capsa.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Capsa</string>
  <key>CFBundleDisplayName</key><string>Capsa</string>
  <key>CFBundleIdentifier</key><string>app.capsa</string>
  <key>CFBundleExecutable</key><string>capsa</string>
  <key>CFBundleIconFile</key><string>Capsa</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
codesign --force --sign - "$app" >/dev/null 2>&1 || true
touch "$app"
ln -sf "$app/Contents/MacOS/capsa" "$bin/capsa"

if [ "$login" -eq 1 ]; then
  mkdir -p "$(dirname "$agent")"
  cat > "$agent" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>app.capsa</string>
  <key>ProgramArguments</key><array><string>/usr/bin/open</string><string>-a</string><string>$app</string></array>
  <key>RunAtLoad</key><true/>
</dict>
</plist>
PLIST
fi

open "$app"
echo "Capsa $version installed in $app; the capsa command is $bin/capsa."
