<p align="center">
  <img src="docs/logo.svg" width="96" height="96" alt="Capsa">
</p>

<h1 align="center">Capsa</h1>

<p align="center">
  <strong>A local key gateway for macOS.</strong><br>
  Your agents and scripts call APIs through Capsa. They never hold the keys.
</p>

<p align="center">
  <img src="https://img.shields.io/badge/macOS-native-000000?logo=apple&logoColor=white" alt="macOS">
  <img src="https://img.shields.io/badge/Rust-1.100-B7410E?logo=rust&logoColor=white" alt="Rust 1.100">
  <img src="https://img.shields.io/badge/UI-GPUI-E042FF" alt="GPUI">
  <img src="https://img.shields.io/badge/MCP-server-6B4FBB" alt="MCP server">
</p>

<p align="center">
  <img src="docs/screenshots/keys.png" width="840" alt="Capsa: the keys, with calls of the last hour">
</p>

AI agents, scripts and SDKs need API keys, and anything that holds a key can leak it, log it or use it for more than
you meant. Capsa sits between them and the API. The program sends its request to Capsa with a token that is worthless
anywhere else. Capsa checks the request against your rules for that key, adds the real key on the way out, and scrubs
the key from whatever comes back.

```mermaid
flowchart LR
    A["Agent, script or SDK<br/>capsa_ token"] -->|"127.0.0.1:7878/github/user"| C{{"Capsa"}}
    C -->|"checks rules<br/>asks you if needed"| K[("Keychain")]
    C -->|"real key added"| U["api.github.com"]
    U -->|"response"| C
    C -->|"key redacted"| A
```

## A look around

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/key.png" alt="A key with its rules and who may use it"></td>
    <td width="50%"><img src="docs/screenshots/ledger.png" alt="The ledger with one call opened"></td>
  </tr>
  <tr>
    <td><strong>A key</strong>: its calls, which clients may use it, how to call it, and its rules.</td>
    <td><strong>Ledger</strong>: every call, sent or refused, with a redacted preview of request and response.</td>
  </tr>
  <tr>
    <td><img src="docs/screenshots/clients.png" alt="A client with a switch per key"></td>
    <td><img src="docs/screenshots/requests.png" alt="A key request from an agent"></td>
  </tr>
  <tr>
    <td><strong>Clients</strong>: one switch per key. A new client starts with none.</td>
    <td><strong>Requests</strong>: an agent asked for Notion. You paste the key and allow it.</td>
  </tr>
</table>

## What you get

| | |
|---|---|
| **Keys in the Keychain** | Each key has an upstream, the header or query parameter it goes in, and optional rules: allowed methods, allowed path prefixes, and whether to ask you first. |
| **A token per client** | Every program that calls through Capsa gets its own `capsa_...` token and only the keys you switch on. Capsa stores only a hash. |
| **Ask me first** | A request that needs your answer waits for Allow or Deny in a notification, the menu bar or the window. No answer in 2 minutes is a no. |
| **Redaction** | The key is replaced with `[capsa:<name>]` in response headers and bodies, raw, JSON-escaped, hex, percent-encoded or base64 (also inside a longer base64 string), even when it is split across chunks of a streamed response. |
| **Ledger** | Every call, sent or refused, with client, key, method, path, status and time. Never the key. |
| **Key requests** | An agent that needs an API you have no key for asks for it, with the form filled in. You paste the secret and allow it. A request can never change where an existing key is sent. |
| **OAuth client credentials** | Keys like Shopware's Admin API fetch and cache their own short-lived access token. |

Presets fill in the form for GitHub, GitLab, Anthropic, OpenAI, Gemini, Linear, monday.com, Stripe, Slack, Notion and
Shopware.

## Install

Requires a Mac with Apple silicon and macOS 13 or later.

```sh
brew install --cask williamthogersen/tap/capsa
```

That puts Capsa in `/Applications` and `capsa` on your `PATH`. Open it once; the first start asks for Keychain access:
choose **Always Allow**. Update with `brew upgrade --cask capsa`.

Capsa is signed with its own certificate, not an Apple Developer ID, and not notarized. The cask removes the
quarantine flag so macOS opens it; the signature stays the same from release to release, so the Keychain grant holds
through updates.

<details>
<summary><strong>From source</strong></summary>

```sh
git clone https://github.com/WilliamThogersen/capsa.git
cd capsa
scripts/install.sh            # Capsa.app in ~/Applications, capsa in ~/.local/bin, starts at login
scripts/install.sh --no-login # the same, without starting at login
```

The first run makes a "Capsa Code Signing" certificate in your login keychain to sign the app with.

</details>

## Use it

### From an AI agent

Open Capsa's **Settings** and, under **Connected apps**, click **Connect** next to Claude Code, Claude Desktop or
Cursor. Capsa makes
a client for it with no keys switched on and adds itself as an MCP server. The agent gets three tools:

| Tool | Does |
|---|---|
| `list_keys` | Lists the APIs it may call |
| `call` | Makes a request; Capsa adds the key |
| `request_key` | Asks you for a key it does not have yet |

### From a program or SDK

`capsa run` starts a command with the variables its SDK reads, all pointing at Capsa:

```sh
capsa run -- python summarize.py   # ANTHROPIC_BASE_URL, ANTHROPIC_API_KEY, OPENAI_BASE_URL, CAPSA_<KEY>_URL, ...
```

### From the terminal

```sh
capsa call github /user
capsa call github /repos/acme/shop/issues -X POST -d @issue.json
```

`call`, `run`, `keys` and `mcp` need `CAPSA_TOKEN`, the token of a client made in the app. Under the hood every call is
`http://127.0.0.1:7878/<key>/<path>` with that token, and Capsa swaps it for the real key.

<details>
<summary><strong>All commands</strong></summary>

```sh
capsa                                          # open the app (gateway, window and menu bar)
capsa call <key> <path> [-X M] [-d JSON|@file|@-] [-H "Name: value"]
capsa run [--only a,b] -- <command> [args]
capsa mcp                                      # MCP server on stdin and stdout
capsa keys | status | version
capsa request <name> --upstream <url> --why <text>
```

Output is JSON on stdout; errors are `{"error": "..."}` on stderr with exit code 1.

</details>

## How it fits together

Capsa is one binary. With no arguments it is the app: window, menu bar item and gateway in one process, sharing one
`Hub`. Every other command is a small client that talks to the running app over HTTP on `127.0.0.1`.

```mermaid
flowchart TB
    subgraph callers["Callers"]
        MCP["capsa mcp<br/>(Claude Code, Claude Desktop, Cursor)"]
        RUN["capsa run -- your-program"]
        CALL["capsa call / keys / request"]
        SDK["Any HTTP client"]
    end

    subgraph app["Capsa.app (one process)"]
        GW["Gateway<br/>HTTP/1.1 on 127.0.0.1:7878"]
        HUB["Hub<br/>vault, rules, approvals,<br/>key requests, ledger"]
        UI["Window and menu bar<br/>(GPUI)"]
        NOTE["Notifications<br/>Allow / Deny"]
    end

    KC[("macOS Keychain<br/>keys, rules, client hashes,<br/>key requests")]
    FILES[("Application Support<br/>ledger, settings")]
    API["Upstream APIs<br/>GitHub, Anthropic, Stripe, ..."]

    MCP & RUN & CALL & SDK -->|"capsa_ token"| GW
    GW <--> HUB
    UI <--> HUB
    NOTE <--> HUB
    HUB <--> KC
    HUB --> FILES
    GW -->|"real key, no redirects"| API
```

| Part | Lives in | Does |
|---|---|---|
| Gateway | `src/gateway` | Parses requests, checks them, forwards them with `ureq`, streams and redacts the response, fetches OAuth tokens |
| Core | `src/core` | The vault and key requests in the Keychain, rules, redaction, approvals, key requests, the ledger and `Hub`, the state shared by gateway and app |
| App | `src/app`, `src/ui` | The window (sections, list, detail), menu bar item, notifications and open at login |
| CLI | `src/cli` | `call`, `run`, `mcp` and the control commands, all through the running app |
| Connect | `src/connect.rs` | Writes Capsa's MCP entry for Claude Code, Claude Desktop and Cursor |

## Security model

- **Only this Mac.** The gateway listens on `127.0.0.1`. The `Host` header must be Capsa's own, against DNS
  rebinding, and any request with an `Origin` header is refused, so a web page cannot use it.
- **The Keychain decides.** Keys, rules and client token hashes are one Keychain item, and key requests a second. A
  program that can write files in your home folder still cannot add a client, loosen a rule or pick who gets a key.
- **Strict paths.** Paths are decoded once; `..` and encoded `.`, `/`, `\` or `%` are refused before the prefix rules
  are checked.
- **Plain upstream calls.** No redirects, no proxy environment variables, and `Accept-Encoding: identity` so every
  response can be scanned for the key.
- **No self-service.** Agents can be connected only from the app, never from the command line, so an agent cannot mint
  its own client.

See [docs/design.md](docs/design.md) for the full picture.

## Where things live

| What | Where |
|---|---|
| Keys (with secrets) and clients (token hashes) | macOS Keychain, service `capsa`, account `vault` |
| Key requests | macOS Keychain, service `capsa`, account `requests` |
| Ledger | `~/Library/Application Support/Capsa/activity.jsonl`, rotated at 2 MB |
| Settings (port, default 7878; appearance) | `~/Library/Application Support/Capsa/settings.json` |

`CAPSA_DIR` moves the folder and `CAPSA_VAULT` picks another Keychain account, for tests, development and demos. The
screenshots above come from a demo vault with made-up keys.

## Develop

Built in Rust with [GPUI](https://www.gpui.rs) through [gpui-kit](https://gpui-kit.com).

```sh
scripts/check.sh   # cargo fmt --check, clippy -D warnings, cargo test, no-comments check
cargo run
```

The scripts use Xcode when it is installed and the Command Line Tools otherwise (`scripts/sdk.sh`). The code rules are
in [docs/code-rules.md](docs/code-rules.md).

A release is `scripts/release.sh` from `main` as pushed, with `version` set in `Cargo.toml` and
`packaging/release-notes/<version>.md` written: it builds and signs `Capsa.app`, uploads it to a GitHub release and
updates the cask in [WilliamThogersen/homebrew-tap](https://github.com/WilliamThogersen/homebrew-tap).
