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
- **Activity**: every call, refused or sent, with client, key, method, path, status and time. Never the key.
- **Requests**: an agent that needs an API you have no key for runs `capsa request`, and it shows up here with the
  form filled in.

## Calling an API through Capsa

```sh
curl -H "Capsa-Token: $CAPSA_TOKEN" http://127.0.0.1:7878/github/user
```

The first path segment is the key name; the rest goes to the key's upstream. SDKs only need two settings:

```python
Anthropic(base_url="http://127.0.0.1:7878/anthropic", api_key=os.environ["CAPSA_TOKEN"])
```

Capsa finds the client token where the SDK puts its API key and swaps it for the real one. The Connect page in the
app has a block to paste into `CLAUDE.md` so agents use Capsa.

## Command line

```sh
capsa                                          # open the app (gateway, window and menu bar)
capsa status                                   # is the gateway running, and on which port
capsa keys                                     # the keys this client may use (reads CAPSA_TOKEN)
capsa request <name> --upstream <url> --why <text>
capsa version
```

Output is JSON on stdout; errors are `{"error": "..."}` on stderr with exit code 1.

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
