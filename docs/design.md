# Capsa design

Capsa is a local key gateway for macOS with a native app. Programs on the Mac (AI agents, scripts, SDKs, curl) call
APIs through Capsa. Capsa adds the real API key on the way out, checks every request against the rules of that key,
and removes the key from what comes back. The program never holds the key.

## One process

`capsa` with no arguments starts the app: a window, a menu bar item and the gateway, all in one process. Closing the
window hides it; the gateway keeps running until Quit. Every other invocation (`capsa status`, `capsa keys`,
`capsa request ...`) is a small CLI that talks to the running app over the gateway's control paths.

## Calling an API through Capsa

The gateway listens on `127.0.0.1:7878`.

```
http://127.0.0.1:7878/<key>/<path>   ->   <upstream of key>/<path>
```

The caller proves who it is with a client token (`capsa_...`), in one of two places:

- the `Capsa-Token` header, or
- the header the key is injected into, as the value an SDK would send its own API key in
  (`Authorization: Bearer capsa_...` or `x-api-key: capsa_...`).

The second form means an SDK only needs two settings: its base URL set to `http://127.0.0.1:7878/<key>` and its API
key set to the client token. Capsa replaces the token with the real key.

## Keys

A key is stored with:

| Field | Meaning |
|---|---|
| name | The path segment callers use, `[a-z0-9-]`, 1 to 40 characters |
| upstream | `https://host[:port][/base]`; `http://` only for `127.0.0.1` and `localhost` |
| secret | The real key |
| header | Header the secret goes in, e.g. `Authorization` or `x-api-key` |
| format | How the header value is built, `{}` is the secret, e.g. `Bearer {}` |
| query | Optional query parameter the secret goes in instead of a header |
| methods | Allowed methods; empty means all |
| paths | Allowed path prefixes, whole segments; empty means all |
| confirm | `never`, `writes` (everything but GET, HEAD, OPTIONS) or `always`: ask in the app before sending |
| auth | `static` (default: the secret itself goes in the header or query) or `clientCredentials` (below) |

### Client credentials

Some APIs, like Shopware's Admin API, take a short-lived access token that is fetched with a client ID and a client
secret (OAuth2 client credentials). Such a key stores `auth: {kind: "clientCredentials", tokenUrl, clientId,
tokenFormat}`, and its `secret` is the client secret. `tokenUrl` follows the same rules as `upstream`; `tokenFormat`
is `json` (default, `{"grant_type":"client_credentials","client_id":...,"client_secret":...}`) or `form`
(`application/x-www-form-urlencoded`). The Shopware preset derives the token URL as `{shop}/api/oauth/token`.

Before forwarding, the gateway `POST`s to the token URL (15 s timeout, same agent settings as upstream calls, answer
capped at 64 KB) and puts the access token where the secret would go: `format` with `{}` as the token. The token is
cached per key name, together with a hash of token URL, client ID, client secret and format, so a changed key fetches
a new one. It is used until `expires_in` minus 30 seconds (300 s when the answer has no `expires_in`). A 401 from the
upstream drops the cached token without retrying; the next call fetches a fresh one. When the token endpoint fails,
the caller gets a 502 naming the token URL. Both the client secret and the current access token are redacted from
responses, errors and the activity log; the client ID is not secret.

## Clients

A client is a caller with its own token: "Claude Code", "n8n", "a script". Capsa keeps only the SHA-256 of the token
and shows the token once, when the client is made. Each client lists the keys it may use. A token is worthless
outside this Mac and does nothing its keys do not allow, so it is fine for an agent to read it from its environment.

## What is checked on every request

1. Host header is `127.0.0.1:<port>` or `localhost:<port>`, so a web page cannot reach Capsa through DNS rebinding.
2. A known client token, and the client may use the key.
3. Path: decoded once, no `..`, no encoded `.`, `/`, `\` or `%`; must start with one of the key's path prefixes.
4. Method: in the key's methods. When a key has method or confirm rules, `X-HTTP-Method-Override` and friends are
   refused.
5. Confirm: the request waits for Allow or Deny in the app, a notification or the menu bar item, at most 2 minutes,
   then it is denied.

Then the request goes to the upstream with the key added, without redirects, without proxy environment variables,
with `Accept-Encoding: identity` so the response can be scanned. The secret is replaced with `[capsa:<key>]` in
response headers and body, raw, JSON-escaped, hex, percent-encoded (upper and lower case) and base64 (also inside a
longer base64 string, at any byte offset), also when it is split across chunks of a streamed response.

## Where things live

| What | Where |
|---|---|
| Keys (with secrets) and clients (token hashes) | One macOS Keychain item, service `capsa`, account `vault` |
| Key requests from agents | A second Keychain item, service `capsa`, account `requests` |
| Activity log | `~/Library/Application Support/Capsa/activity.jsonl`, rotated at 2 MB |
| Settings (port) | `~/Library/Application Support/Capsa/settings.json` |

Everything that decides what may happen (keys, rules, clients) lives in the Keychain, so a program that can write
files in the user's home folder still cannot add a client or loosen a rule.

## Asking for a key

An agent that needs an API Capsa has no key for runs:

```
capsa request github --upstream https://api.github.com --why "List my open pull requests"
```

The request shows up in the app under Requests. The user adds the key from there (the form is prefilled) or
dismisses it. Nothing in a request is trusted: it only fills in a form a person reads. A request for a name that
exists must send the secret to the same place (upstream, token URL, header, format, query); otherwise it is refused,
and the card shows how its rules differ from the current key.

## Not in the first version

- Touch ID before changing a key. Today the app window is the only way to change anything, and an agent cannot
  click it without computer use.
- Identifying the calling process. Clients are identified by token.
- An HTTPS proxy mode (`HTTPS_PROXY` with a local CA) for programs that cannot change their base URL.
- OAuth sign-in in a browser (authorization code) for keys that need refreshing. Client credentials are supported.
- Launch at login.
