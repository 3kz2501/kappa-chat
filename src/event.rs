//! Events multiplexed over a single channel into the render loop.
//!
//! Both the IRC ingest task and the blocking input thread produce `AppEvent`s,
//! so the render loop only ever reads from one `mpsc` receiver.

use crate::message::ChatMessage;

/// Connection lifecycle, surfaced on the status line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnState {
    Connecting,
    Connected,
    Reconnecting,
    Disconnected,
}

/// A decoded terminal input action (already mapped from a raw key/resize event).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Quit,
    ScrollUp,
    ScrollDown,
    Follow,
    Redraw,
}

/// The single event type the render loop consumes.
#[derive(Debug)]
pub enum AppEvent {
    // Boxed to keep the enum small; `ChatMessage` is by far the largest variant
    // and is the hot one, so a heap indirection here avoids bloating every event.
    Chat(Box<ChatMessage>),
    Conn(ConnState),
    Notice(String),
    Input(Input),
}
