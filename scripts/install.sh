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

"$root/scripts/signing-identity.sh" >/dev/null
"$root/scripts/bundle.sh" >/dev/null

pkill -x capsa 2>/dev/null || true
rm -rf "$app"
mkdir -p "$(dirname "$app")" "$bin"
cp -R "$root/dist/Capsa.app" "$app"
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
echo "Capsa installed in $app; the capsa command is $bin/capsa."
