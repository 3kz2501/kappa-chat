# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

`kappa` (crate `kappa-chat`, binary `kappa`) is a read-only, anonymous Twitch
chat viewer rendered as a frameless full-screen TUI. Edition 2024. No login, no
OAuth, no token storage — it connects as a `justinfan` anonymous user. See
`README.md` for end-user usage, keys, and flags.

## Commands

```sh
cargo build --release            # binary at target/release/kappa
cargo run -- <CHANNEL> --me <H>  # run against a live channel
cargo test                       # all unit tests (cli, config, message, irc, wrap)
cargo test wrap::                # one module's tests
cargo test wraps_latin_by_cell_width   # a single test by name
cargo clippy --all-targets
cargo fmt --check
```

There is no live integration test: IRC parsing is exercised by feeding raw IRC
lines through `classify` (see `irc.rs` tests), not by connecting.

## Architecture

**Single-consumer event loop, no shared-state locks.** Two producers feed one
`tokio::sync::mpsc::UnboundedSender<AppEvent>`; the render loop in
`main::run` is the sole consumer and sole owner of all UI state. There are no
`Arc<Mutex<…>>` anywhere — concurrency is handled entirely by funneling
everything into one channel.

- Producer 1 — `irc::spawn` (tokio task): anonymous TLS-WebSocket ingest via
  `twitch-irc`. Reconnect/re-join is internal to `twitch-irc`; we only surface
  state transitions. `classify()` is the pure, testable routing function (which
  `ServerMessage` variants become which `AppEvent`); the one stateful concern —
  the "first message means connected" latch — deliberately stays in the loop,
  not in `classify`.
- Producer 2 — `main::spawn_input_thread` (dedicated OS thread, **not** a tokio
  task): crossterm's `read()` blocks, so it must not run on the async runtime.
  It decodes raw key/resize events to `Input` and sends them over the same
  channel, so the render loop has exactly one event source.
- Consumer — `main::run`: `tokio::select!` over `ctrl_c()` and `rx.recv()`,
  mutates `ui::App`, redraws every iteration.

**`AppEvent` (`event.rs`)** is the only type crossing the channel. `Chat` is
boxed because `ChatMessage` is the largest and hottest variant — boxing keeps
the enum small so the common non-chat events don't pay for chat's size.

**Logical vs. physical lines — "Level-B reflow".** `ChatMessage` (`message.rs`)
is width-independent; `RingBuffer` (`ring.rs`) stores only these logical
messages. Physical wrapped lines are **never stored** — `App::draw` re-wraps
*every* retained message at the current width *every frame* (`wrap::wrap_message`).
This is what makes pane resize reflow cleanly with no stale misaligned lines;
the cost is re-wrapping the whole scrollback per frame, which is fine at this
scale. Don't add a wrapped-line cache without first reconsidering the resize
contract.

**Width is measured in terminal cells, not chars** (`unicode-width`). CJK
full-width characters count as 2 cells; getting this wrong misaligns Japanese
chat. `wrap.rs` wraps per-character (not per-word), suiting CJK; long Latin
words may break mid-word by design.

**Scroll model** (`ui::App`): `follow` (track newest) vs. pinned `offset`
physical lines above the bottom. PageUp drops follow and raises offset; reaching
offset 0 re-enables follow. The view bottom-aligns (chat flows up; the top is
padded when the buffer is shorter than the pane).

## Trust boundary — required when touching ingest or rendering

All text from the network is hostile input rendered straight to a terminal.
**Every string that reaches the screen must pass `message::sanitize`**, which
strips C0/C1 control chars including ESC — without this, a chat message could
inject terminal escape sequences. Sanitization is applied at the ingest
boundary to: PRIVMSG text, the sender display name, and NOTICE text. If you add
any new server-sourced field that gets rendered, sanitize it at the boundary too
(the existing call sites are tagged `W1`/`W2` in comments).

Related panic-safety choices already made (keep them): `config::parse_color`
validates ASCII-hex length *before* slicing so a multibyte string can't hit a
non-char-boundary panic; `message::pseudo_color` uses `wrapping_mul` to avoid
the debug-build overflow panic.

## Config (`config.rs`)

Precedence: **CLI args > config file > built-in defaults**. A missing config
file is fine; a malformed one is a hard error (a typo should surface, not be
swallowed). `FileConfig`/`ColorsConfig` use `#[serde(deny_unknown_fields)]`, so
an unknown key fails parsing. Exception: an individual unparseable *color* value
falls back to its default rather than aborting startup (`apply_color`). Default
config path is the XDG location via `directories` (`~/.config/kappa/config.toml`).

## Terminal lifecycle

`term::TerminalGuard` is RAII over `ratatui::init()`/`restore()`. `ratatui::init`
installs a panic hook that restores; the guard additionally restores on `Drop`,
covering normal return and `?`-early-return. In `main`, the guard is dropped
*before* any error from `run` is printed, so an error message isn't swallowed by
the alternate screen. Double-`restore()` is harmless.

The process-wide `rustls` `CryptoProvider` is installed at the top of `main`
before any TLS — `twitch-irc`/`async-tungstenite` enable rustls roots but no
crypto provider, so it can't auto-select one and would panic on first connect.
`rustls` is a direct dependency *solely* for this install call.

## Conventions

- Code comments in English; `NOTE:`/`TODO:`/`FIXME:`/`SAFETY:` prefixes.
- Keep `classify` (and similar routing/transform logic) pure and unit-tested by
  feeding canonical raw IRC lines, rather than reaching for a live connection.
- Prefer checked/saturating arithmetic at trust boundaries (already the pattern
  throughout).
