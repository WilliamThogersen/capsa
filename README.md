# Capsa

A local key gateway for macOS, with a native app. Programs on your Mac (AI agents, scripts, SDKs, curl) call APIs
through Capsa. Capsa adds the real API key on the way out, checks the request against the rules you set for that key,
and removes the key from whatever comes back. The program never holds the key.

Rust with [GPUI](https://www.gpui.rs) through [gpui-kit](https://gpui-kit.com), in the style of Loqui.

- **Keys** live in the macOS Keychain. Each has an upstream (`https://api.github.com`), where the key goes (a header
  like `Authorization: Bearer {}`, or a query parameter), and optional rules: allowed methods, allowed path prefixes,
  and whether to ask you first (never, for writes, always).
- **Clients** are the programs that call through Capsa. Each gets its own token (`capsa_...`) and the keys you allow
  it. Capsa keeps only a hash of the token.
- **Ask me first**: a request that needs your answer waits, and Capsa comes to the front with Allow and Deny. No answer
  in 2 minutes is a no.
- **Ledger**: every call, refused or sent, with client, key, method, path, status and time. Never the key.
- **Requests**: an agent that needs an API you have no key for runs `capsa request`, and it shows up here with the
  form filled in.

## Using Capsa

**Agents** get Capsa as an MCP server. Under Connected apps in the sidebar, Connect next to Claude Code (or Claude Desktop, Cursor) makes a client
for it and writes the MCP config. The agent then has three tools: `list_keys`, `call` and `request_key`.

**Programs and SDKs** start through `capsa run`, which sets the variables their SDK reads:

```sh
capsa run -- python summarize.py      # ANTHROPIC_BASE_URL, ANTHROPIC_API_KEY, OPENAI_BASE_URL, CAPSA_<KEY>_URL, ...
```

**The terminal** uses `capsa call`, JSON in and JSON out:

```sh
capsa call github /user
capsa call github /repos/acme/shop/issues -X POST -d @issue.json
```

`capsa call`, `run`, `keys` and `mcp` need `CAPSA_TOKEN`, the token of a client made in the app. Under the hood every
call is `http://127.0.0.1:7878/<key>/<path>` with that token; Capsa swaps it for the real key.

## Command line

```sh
capsa                                          # open the app (gateway, window and menu bar)
capsa call <key> <path> [-X M] [-d JSON|@file|@-] [-H "Name: value"]
capsa run [--only a,b] -- <command> [args]
capsa mcp                                      # MCP server on stdin and stdout
capsa keys | status | version
capsa request <name> --upstream <url> --why <text>
```

Output is JSON on stdout; errors are `{"error": "..."}` on stderr with exit code 1.

## Install

```sh
scripts/install.sh            # release build into ~/Applications/Capsa.app, capsa in ~/.local/bin, starts at login
scripts/install.sh --no-login # the same, without starting at login
```

Run it again to update. The first start asks for Keychain access: choose Always Allow.

## Build and run

```sh
scripts/check.sh            # cargo fmt --check, clippy -D warnings, cargo test, no-comments check
cargo run
```

Build with Xcode's SDK (`DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`, `SDKROOT` from
`xcrun --sdk macosx --show-sdk-path`); `scripts/check.sh` sets both.

## Data

| What | Where |
|---|---|
| Keys (with secrets) and clients (token hashes) | macOS Keychain, service `capsa`, account `vault` |
| Key requests | `~/Library/Application Support/Capsa/requests.json` |
| Activity | `~/Library/Application Support/Capsa/activity.jsonl`, rotated at 2 MB |
| Settings (`port`, default 7878) | `~/Library/Application Support/Capsa/settings.json` |

`CAPSA_DIR` moves the folder, for tests and development. See [docs/design.md](docs/design.md) for how requests are
checked, and [docs/code-rules.md](docs/code-rules.md) for the code rules.
