//! Bounded chat history. Owned solely by the render loop (no shared-state locks).

use std::collections::VecDeque;

use crate::message::ChatMessage;

/// A fixed-capacity ring of chat messages. The oldest is dropped once `cap` is
/// reached. Physical wrapped lines are NOT stored here — they are recomputed per
/// frame at the current width.
pub struct RingBuffer {
    buf: VecDeque<ChatMessage>,
    cap: usize,
}

impl RingBuffer {
    pub fn new(cap: usize) -> Self {
        Self {
            // Don't eagerly allocate the full cap: a large `--scrollback` would
            // otherwise reserve memory the user may never fill.
            buf: VecDeque::with_capacity(cap.min(1024)),
            cap: cap.max(1),
        }
    }

    pub fn push(&mut self, msg: ChatMessage) {
        if self.buf.len() == self.cap {
            self.buf.pop_front();
        }
        self.buf.push_back(msg);
    }

    pub fn iter(&self) -> impl Iterator<Item = &ChatMessage> {
        self.buf.iter()
    }
}
