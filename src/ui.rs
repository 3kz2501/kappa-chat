//! Render-side application state and drawing.

use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use crate::config::{Colors, ResolvedConfig};
use crate::event::{ConnState, Input};
use crate::message::ChatMessage;
use crate::ring::RingBuffer;
use crate::wrap::wrap_message;

pub struct App {
    ring: RingBuffer,
    channel: String,
    colors: Colors,
    no_color: bool,
    conn: ConnState,
    /// When true the view tracks the newest message; when false it is pinned
    /// `offset` physical lines above the bottom.
    follow: bool,
    offset: usize,
    /// Last notice from the server/ingest (e.g. a NOTICE or a join failure).
    notice: Option<String>,
    pub should_quit: bool,
}

impl App {
    pub fn new(cfg: &ResolvedConfig) -> Self {
        Self {
            ring: RingBuffer::new(cfg.scrollback),
            channel: cfg.channel.clone(),
            colors: cfg.colors.clone(),
            no_color: cfg.no_color,
            conn: ConnState::Connecting,
            follow: true,
            offset: 0,
            notice: None,
            should_quit: false,
        }
    }

    pub fn set_conn(&mut self, state: ConnState) {
        self.conn = state;
    }

    pub fn set_notice(&mut self, notice: String) {
        self.notice = Some(notice);
    }

    pub fn on_chat(&mut self, msg: ChatMessage) {
        self.ring.push(msg);
    }

    /// Apply a decoded input. `page` is the body height in lines, used as the
    /// scroll step for PageUp/PageDown.
    pub fn on_input(&mut self, input: Input, page: usize) {
        match input {
            Input::Quit => self.should_quit = true,
            Input::ScrollUp => {
                self.follow = false;
                self.offset = self.offset.saturating_add(page.max(1));
            }
            Input::ScrollDown => {
                self.offset = self.offset.saturating_sub(page.max(1));
                if self.offset == 0 {
                    self.follow = true;
                }
            }
            Input::Follow => {
                self.follow = true;
                self.offset = 0;
            }
            // Resize: nothing to update; the next draw re-wraps at the new width.
            Input::Redraw => {}
        }
    }

    pub fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let chunks =
            Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).split(area);
        let body = chunks[0];
        let status = chunks[1];

        let colored = !self.no_color;
        let mention_bg = self.colors.mention_bg;
        let ts_color = self.colors.timestamp;

        // Level-B reflow: re-wrap every retained message at the current width.
        let mut physical: Vec<Line> = Vec::new();
        for msg in self.ring.iter() {
            physical.extend(wrap_message(msg, body.width, mention_bg, ts_color, colored));
        }

        let h = body.height as usize;
        let total = physical.len();

        // Clamp scroll so we cannot page above the first line.
        let max_offset = total.saturating_sub(h);
        if self.offset > max_offset {
            self.offset = max_offset;
        }

        let end = if self.follow {
            total
        } else {
            total.saturating_sub(self.offset)
        };
        let start = end.saturating_sub(h);
        let visible = &physical[start..end];

        // Bottom-align: chat flows up from the bottom, so pad the top when the
        // buffer is shorter than the pane.
        let window: Vec<Line> = if visible.len() < h {
            let mut v = vec![Line::default(); h - visible.len()];
            v.extend_from_slice(visible);
            v
        } else {
            visible.to_vec()
        };
        // `window` already holds exactly `h` lines (0 only when the body height
        // is 0): `visible` is at most `h` lines and the branch above top-pads a
        // shorter buffer up to `h`, so no truncation is needed.

        frame.render_widget(Paragraph::new(window), body);
        frame.render_widget(self.status_line(), status);
    }

    fn status_line(&self) -> Paragraph<'static> {
        let (label, color) = match self.conn {
            ConnState::Connecting => ("connecting", self.colors.status_warn),
            ConnState::Connected => ("connected", self.colors.status_ok),
            ConnState::Reconnecting => ("reconnecting", self.colors.status_warn),
            ConnState::Disconnected => ("disconnected", self.colors.status_err),
        };
        let color = if self.no_color { Color::Reset } else { color };

        let mut spans = vec![
            Span::styled(format!(" #{} ", self.channel), Style::default().fg(color)),
            Span::styled(format!("[{label}]"), Style::default().fg(color)),
        ];
        if !self.follow {
            spans.push(Span::raw(format!("  [SCROLL -{}]", self.offset)));
        }
        if let Some(notice) = &self.notice {
            spans.push(Span::raw(format!("  {notice}")));
        }
        Paragraph::new(Line::from(spans))
    }
}
