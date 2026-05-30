//! kappa — a read-only Twitch chat viewer TUI.

mod cli;
mod config;
mod event;
mod irc;
mod message;
mod ring;
mod term;
mod ui;
mod wrap;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{
    self as cevent, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers,
};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use crate::cli::Args;
use crate::config::ResolvedConfig;
use crate::event::{AppEvent, Input};
use crate::term::TerminalGuard;
use crate::ui::App;

#[tokio::main]
async fn main() -> Result<()> {
    // Install the process-wide rustls CryptoProvider before any TLS is set up.
    // async-tungstenite enables only rustls's roots, not a crypto provider, so
    // rustls cannot auto-select one and panics on first connect. Applications are
    // expected to install one early in main() (rustls docs).
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("install rustls aws-lc-rs CryptoProvider");

    let args = Args::parse();
    let cfg = config::resolve(args)?;

    let (tx, mut rx) = mpsc::unbounded_channel::<AppEvent>();

    // IRC ingest (anonymous, TLS WS); reconnection handled inside twitch-irc.
    irc::spawn(cfg.channel.clone(), cfg.me.clone(), tx.clone());
    // Input on a dedicated blocking thread, funneled into the same channel so
    // the render loop has a single event source.
    spawn_input_thread(tx);

    // Enter the alternate screen / raw mode. The guard restores on drop.
    let mut guard = TerminalGuard::new();
    let result = run(&mut guard, &mut rx, &cfg).await;
    // Restore the terminal BEFORE any error from `run` is printed by `main`.
    drop(guard);
    result
}

async fn run(
    guard: &mut TerminalGuard,
    rx: &mut UnboundedReceiver<AppEvent>,
    cfg: &ResolvedConfig,
) -> Result<()> {
    let mut app = App::new(cfg);
    guard.terminal.draw(|f| app.draw(f))?;

    loop {
        tokio::select! {
            // External SIGINT (e.g. `kill -INT`). In raw mode an in-terminal
            // Ctrl+C is delivered as a key event instead, handled below.
            _ = tokio::signal::ctrl_c() => break,
            ev = rx.recv() => match ev {
                None => break,
                Some(AppEvent::Chat(msg)) => app.on_chat(*msg),
                Some(AppEvent::Conn(state)) => app.set_conn(state),
                Some(AppEvent::Notice(text)) => app.set_notice(text),
                Some(AppEvent::Input(input)) => {
                    let page = guard
                        .terminal
                        .size()
                        .map(|s| s.height as usize)
                        .unwrap_or(10)
                        .saturating_sub(1)
                        .max(1);
                    app.on_input(input, page);
                }
            },
        }

        if app.should_quit {
            break;
        }
        guard.terminal.draw(|f| app.draw(f))?;
    }

    Ok(())
}

/// Read terminal events on a dedicated OS thread (crossterm's `read()` blocks),
/// decode them to `Input`, and forward over the shared channel.
fn spawn_input_thread(tx: UnboundedSender<AppEvent>) {
    std::thread::spawn(move || {
        while let Ok(ev) = cevent::read() {
            if let Some(input) = decode_event(&ev) {
                // Channel closed => render loop gone => stop reading.
                if tx.send(AppEvent::Input(input)).is_err() {
                    break;
                }
            }
        }
    });
}

fn decode_event(ev: &Event) -> Option<Input> {
    match ev {
        Event::Resize(_, _) => Some(Input::Redraw),
        // Ignore key-release events (Windows reports them; Unix does not).
        Event::Key(KeyEvent {
            kind: KeyEventKind::Release,
            ..
        }) => None,
        Event::Key(key) => decode_key(key),
        _ => None,
    }
}

fn decode_key(key: &KeyEvent) -> Option<Input> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Char('c') if ctrl => Some(Input::Quit),
        KeyCode::Char('q') => Some(Input::Quit),
        KeyCode::PageUp => Some(Input::ScrollUp),
        KeyCode::PageDown => Some(Input::ScrollDown),
        KeyCode::End => Some(Input::Follow),
        _ => None,
    }
}
