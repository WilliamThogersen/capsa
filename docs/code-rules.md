# Code rules

Capsa follows NASA/JPL's ["Power of 10"](https://spinroot.com/gerard/pdf/P10.pdf) rules, read for a single-binary
desktop app (GPUI) that runs a local HTTP gateway, the same way Loqui does.

The rules are enforced by lints: `[lints]` in `Cargo.toml` and the thresholds in `clippy.toml`.
`cargo clippy --all-targets -- -D warnings` must pass, and `cargo fmt --check`. A lint is switched off at one place
only with `#[expect(lint, reason = "...")]`.

## No comments

No `//`, `/* */` or `///` in Rust. Names carry the what; the why lives in `CLAUDE.md` and these docs. Checked by
`scripts/check-no-comments.sh`. `unsafe_code` is forbidden.

## Rules

| # | Rule | In Capsa |
|---|------|---------|
| 1 | Simple control flow, no recursion | No `unwrap`, `expect`, `panic!`, `unreachable!`, `todo!` or indexing that can fail, outside tests |
| 2 | Every loop has a provable limit | See the list below for loops whose bound is not in their condition |
| 3 | No allocation after start-up | Does not fit a desktop app. Everything read from outside has a cap (below), every network call a timeout |
| 4 | Functions fit on a page | At most 60 lines, at most 7 arguments |
| 5 | Check assumptions | Invariants become errors the caller handles (`ensure!`, `bail!`), never a crash |
| 6 | Smallest scope | No global mutable state. Shared state is the `Hub`, passed as `Arc<Hub>` |
| 7 | Check inputs and return values | JSON from disk and requests is parsed into typed structs. A `Result` is dropped only with `let _ =` |
| 8 | Little preprocessor use | No `macro_rules!`; library macros (`derive`, `actions!`, `json!`) are fine |
| 9 | Restricted pointer use | No `unsafe` |
| 10 | Zero warnings | `clippy::pedantic` plus the lints above |

## Loops whose bound isn't in their condition (rule 2)

| Where | Bound |
|-------|-------|
| `gateway::accept` | Runs while the listener lives, which is the life of the app |
| `gateway::http::read_request` reading the head | At most `MAX_HEAD` bytes, each turn reads at least one byte |
| `gateway::http::read_chunked` | At most `MAX_BODY` bytes, each turn reads at least one line |
| `core::redact::RedactingReader::next_chunk` | Ends at the end of the upstream body, capped at `MAX_RESPONSE`, and the upstream call has `TOTAL_TIMEOUT` |
| `gateway::preview::hide_tokens` | Each turn drops at least the token prefix from what is left of a preview of at most 2 KB |
| `app` poll loop | Ends when the window's view is gone |

## Caps on outside input (rule 3)

| What | Cap |
|------|-----|
| Request head | 64 KB, 100 headers |
| Request body | 32 MB |
| Response body | 4 GB, 30 minutes per call, 15 s to connect |
| Token endpoint answer | 64 KB, 15 s per fetch, access token at most 8 KB |
| Cached access tokens | One per key, so at most 200 |
| Secrets in one redactor | 4 (client secret and access token), each in at most 17 encodings |
| Connections at once | 64 |
| Requests waiting for an answer | 20, each at most 2 minutes |
| Notifications waiting for a click | 40 threads, each at most 2 minutes |
| Keys, clients | 200 keys, 100 clients |
| Key requests | 50, the reason cut to 500 characters |
| Activity | 500 in memory, the file rotated at 2 MB |
