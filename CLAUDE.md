# Capsa

Local key gateway for macOS in Rust with GPUI (gpui-kit 0.12), built in the style of Loqui
(`~/Developer/loqui`). See `README.md` for what it does, `docs/design.md` for how requests are checked, and
`docs/code-rules.md` for the code rules. Follow those rules. Capsa has nothing to do with toolbox (`tb`): no import,
no compatibility, no shared names.

## Build and check

```sh
scripts/check.sh            # cargo fmt --check, clippy -D warnings, cargo test, no-comments check
cargo build
```

The scripts source `scripts/sdk.sh`, which picks Xcode when it is installed and the Command Line Tools otherwise, and
sets `SDKROOT`. Older Command Line Tools failed to link with `tapi error: unknown architecture` (`arm64e.x1`); SDK 27.2
links fine. For plain `cargo`, set `DEVELOPER_DIR` the same way. `check.sh` does not build the binary: run
`cargo build` before launching it.

## Layout

- `core/`: the vault (keys, clients, Keychain), rules, redaction, activity log, approvals, key requests, and `Hub`,
  the shared state the gateway and the app both hold.
- `gateway/`: a small HTTP/1.1 server on std `TcpListener` and `httparse`, one thread per connection, one request per
  connection (`Connection: close`). Upstream calls go through `ureq`.
- `app/` and `ui/`: the GPUI window and menu bar item. The window has three columns: section tiles
  (`ui/sidebar.rs`), the list of the section (`ui/list.rs`) and the detail of what is selected (`ui/detail.rs`). Colours
  and type live in `ui::Palette` and the helpers in `ui/mod.rs`.
- `cli/`: `call`, `run`, `mcp` and the control commands, all through `cli/client.rs`, which talks to the running app.
- `connect.rs`: writes Capsa's MCP entry for Claude Code (through `claude mcp add`), Claude Desktop and Cursor.

## Why the code is the way it is

- The gateway has its own HTTP server instead of tiny_http: tiny_http's chunked writer buffers 8 KB before it sends,
  which holds back server-sent events from LLM APIs. Capsa writes and flushes each chunk as it arrives.
- Redaction holds back only the tail of a chunk that could be the start of the secret (`Redactor::partial_tail`), so
  a streamed response is not delayed unless a secret could be split across chunks.
- Upstream requests send `Accept-Encoding: identity`, so the body can be scanned for the secret. ureq's own
  `User-Agent` and `Accept-Encoding` are off, redirects are off, and proxy environment variables are ignored.
- Everything that decides what may happen (keys, rules, client token hashes) is one Keychain item. Key requests are
  a second Keychain item (account `requests`): a request names the client that "Save and allow" gives the key to,
  so a file would let any program pick that client. Files in Application Support hold only the activity log and the
  settings, which a program could edit without gaining anything.
- A key request cannot change where an existing key's secret goes (upstream, token URL, header, format, query): the
  gateway refuses it, and saving checks again. Only the rules may differ, and the card shows each change old to new.
- Redaction also looks for the secret JSON-escaped, hex, percent-encoded in upper and lower case, and inside longer
  base64 at all three byte offsets (as in `Basic id:secret`). Encodings shorter than 8 characters are skipped, so a
  short secret does not blank out ordinary text. Embedded in base64, a few bits of the first and last byte can stay
  visible.
- Requests with an `Origin` header are refused, so a web page cannot use the gateway. The `Host` header must be
  `127.0.0.1`, `localhost` or `[::1]` with Capsa's port, against DNS rebinding.
- The client token is found in `Capsa-Token`, in the key's own header or query parameter, or in any header value that
  holds a `capsa_` token. That lets an SDK send it as its API key, and gives a missing key a 404 with a hint instead
  of a 401.
- `POST /_capsa/requests` needs `Content-Type: application/json`, which a web page cannot send without a CORS
  preflight that Capsa never answers.
- Icons that gpui-kit's built-in assets do not carry are copied from the Lucide set in gpui-kit-assets into
  `assets/icons` and served by `app/assets.rs`. Add the SVG there when using a new `IconName`, and its name to the
  test in that file.
- `let _ =` is used for writes to a client connection that may already be closed, for socket timeouts, and for
  appending to the activity log and saving key requests: losing one of those does not change what is allowed. It is also
  used for `write!` into a `String`, which cannot fail.
- `capsa run` has no GitHub preset: `GITHUB_TOKEN` is also read by tools that call github.com directly, which would
  send the Capsa token there. Presets exist only for SDKs whose base URL variable sends them to Capsa.
- Connecting an agent from the app makes a client with no keys: least privilege, the user switches keys on.
  Connecting is only possible from the app, never from the CLI, so an agent cannot mint its own client.
- Client-credentials keys (Shopware) fetch an access token in `gateway/oauth.rs` and cache it per key name with a
  hash of token URL, client ID, secret and format, so editing a key never reuses an old token. A 401 drops the cached
  token but is not retried: a retry would resend a body that may not be safe to send twice.
- `Redactor` takes up to four secrets, so a client-credentials key hides both the client secret and the access
  token. Request previews are redacted with the cached token too, in case a caller echoes it back.
- Claude Code's MCP entry is written with `claude mcp add -s user`, not by editing `~/.claude.json`, which Claude
  Code rewrites while it runs.
- The UI font for keys, paths and labels is Menlo: SF Mono is not a public font family, so GPUI cannot load it by
  name.
- `CAPSA_VAULT=demo` uses the Keychain accounts `demo` and `demo-requests` instead of `vault` and `requests`, so a
  demo or test run (with `CAPSA_DIR`) never shows or changes the real keys. It gains a caller nothing: a vault it
  points to holds only what that caller put there. Names that would land on Capsa's own items are refused. The README
  screenshots in `docs/screenshots` come from such a demo vault with made-up keys.
- `connect::is_connected` reads the agents' config files, which can be large (`~/.claude.json`), so the result is kept
  in `CapsaApp::connected` and refreshed only at start and after Connect or Disconnect, not on every render.
- Capsa is signed with the self-signed "Capsa Code Signing" identity in the owner's login keychain, as Loqui is
  (`scripts/signing-identity.sh` makes it, `scripts/bundle.sh` refuses to bundle without it). Ad-hoc signing makes the
  designated requirement the cdhash, so every build would lose the Keychain's Always Allow for the vault; a fixed
  certificate keeps the requirement the same. Releases must be built on the Mac with that keychain. No Developer ID,
  so no notarization: the cask removes the quarantine flag in `postflight_steps`.
- Releases are on GitHub: `scripts/release.sh` uploads `Capsa-<version>-arm64.tar.gz` to a GitHub release and writes
  `Casks/capsa.rb` in `WilliamThogersen/homebrew-tap` from `packaging/homebrew/Casks/capsa.rb.in`. The cask's
  `uninstall launchctl` removes the open-at-login LaunchAgent; `zap` also deletes the Keychain items.
- `settings.json` (port, appearance) is the only setting the app writes. Open at login is the LaunchAgent
  `~/Library/LaunchAgents/app.capsa.plist` itself, so `scripts/install.sh` and the Settings switch agree on one file.
- The theme defaults to Light: the design was drawn light. System follows macOS.
- Approval notifications use `UNUserNotificationCenter` through `mac-usernotifications`, which needs a bundle id
  (`Capsa.app` from the cask or `scripts/install.sh`) and crashes without one, so `app/notify.rs` checks
  `check_bundle` first and sends nothing under `cargo run`. Each notification waits on its own thread for at most
  the 2 minutes an approval lives; answered or expired approvals have their notification withdrawn, and a late
  click answers an id that is gone, which does nothing. Dismissing a notification is not a Deny. While
  notifications are on and allowed, a new approval does not pull the window forward.
- The mark is an open ring with a dot (a case holding a secret). `assets/Capsa.icns` is made by
  `scripts/make-icon.swift`; the menu bar draws the same mark in `app/menu_bar.rs`, and the sidebar uses
  `assets/icons/capsa-mark.svg`. Two vertical bars were dropped: they read as a pause button and as another brand's mark.
