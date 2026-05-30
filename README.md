# kappa

A read-only Twitch chat viewer for the terminal. Point it at a channel and it
renders that channel's live chat as a frameless full-screen TUI — designed to
sit in a tmux side-pane while you stream your terminal.

- Anonymous, read-only (no login, no OAuth, no token storage).
- Reflows cleanly on pane resize: the whole buffer re-wraps to the current
  width every frame, so resizing never leaves misaligned lines.
- East-Asian full-width characters (Japanese) are measured as 2 cells, so
  wrapping stays aligned.
- Colored usernames (from Twitch, or a stable per-user color), local-time
  timestamps, and self-mention highlighting.

## Install

From [crates.io](https://crates.io/crates/kappa-chat):

```sh
cargo install kappa-chat
# installs the `kappa` binary into ~/.cargo/bin
```

The crate is published as `kappa-chat`; the installed binary is named `kappa`.

## Build

From source:

```sh
cargo build --release
# binary: target/release/kappa
```

## Usage

```sh
kappa <CHANNEL> [--me <HANDLE>]
```

`<CHANNEL>` accepts a full URL or a bare name:

```sh
kappa https://twitch.tv/somechannel --me my_handle
kappa somechannel --highlight my_handle   # --highlight is an alias for --me
```

### Keys

| Key            | Action                          |
|----------------|---------------------------------|
| `q` / `Ctrl+C` | Quit                            |
| `PageUp`       | Scroll back (pauses follow)     |
| `PageDown`     | Scroll forward                  |
| `End`          | Jump to newest and follow again |

The status line (bottom) shows the channel, connection state, a `[SCROLL]`
indicator when paused, and the last server notice.

### tmux side-pane

```sh
# split a narrow pane on the right and run kappa in it
tmux split-window -h -p 30 'kappa somechannel --me my_handle'
```

Resize the pane freely (`Ctrl-b` then arrows / mouse) — the chat re-wraps to fit.

## Configuration

Optional config at `~/.config/kappa/config.toml` (XDG). CLI args override it.
See `config.example.toml`. A missing file is fine; a malformed one is reported.

## Flags

| Flag               | Description                                         |
|--------------------|-----------------------------------------------------|
| `--me <HANDLE>`    | Your handle; mentions of it are highlighted.        |
| `--config <PATH>`  | Use a specific config file instead of the default.  |
| `--scrollback <N>` | Messages retained for scrollback (default 2000).    |
| `--no-color`       | Disable all ANSI colors.                            |
