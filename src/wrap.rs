//! Width-aware wrapping of a logical chat message into physical display lines.
//!
//! Wrapping is by display *cell* width (via `unicode-width`), so East-Asian
//! full-width characters count as 2 cells — getting this wrong misaligns
//! Japanese chat. Lines are recomputed every frame at the current width, which
//! is what makes pane resizing reflow cleanly (no stale, misaligned lines).

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthChar;

use crate::message::ChatMessage;

/// Wrap one message for the given width. When `colored` is false, no fg/bg is
/// applied (the `--no-color` path).
pub fn wrap_message(
    msg: &ChatMessage,
    width: u16,
    mention_bg: Color,
    ts_color: Color,
    colored: bool,
) -> Vec<Line<'static>> {
    let width = (width.max(1)) as usize;

    let ts = msg.local_hhmm();
    // A leading marker reinforces the mention highlight on terminals where the
    // background color is hard to see.
    let marker = if msg.is_self_mention { "▌ " } else { "" };
    let prefix = format!("{marker}{ts} {}: ", msg.display_name);
    let prefix_w = str_width(&prefix);

    // In a pane too narrow to fit the prefix plus at least one text cell, sharing
    // the first line with the prefix would push that text past the right edge,
    // where the terminal clips it away entirely (N2). In that degenerate case put
    // the prefix on its own line and wrap the whole message at full width below.
    let prefix_inline = prefix_w < width;
    let first_avail = if prefix_inline { width - prefix_w } else { width };
    let mut segments = wrap_str(&msg.text, first_avail, width);
    if segments.is_empty() {
        segments.push(String::new());
    }

    let base = if colored && msg.is_self_mention {
        Style::default().bg(mention_bg)
    } else {
        Style::default()
    };

    // Build the prefix spans once; they are consumed by exactly one line below.
    let mut prefix_spans: Vec<Span<'static>> = Vec::new();
    if !marker.is_empty() {
        prefix_spans.push(styled(marker.to_string(), Color::Red, true, colored));
    }
    prefix_spans.push(styled(format!("{ts} "), ts_color, false, colored));
    prefix_spans.push(styled(
        format!("{}: ", msg.display_name),
        msg.name_color,
        true,
        colored,
    ));

    let mut lines = Vec::with_capacity(segments.len() + 1);
    if prefix_inline {
        // Prefix shares the first physical line with the first text segment.
        let mut prefix_spans = Some(prefix_spans);
        for (i, seg) in segments.into_iter().enumerate() {
            let mut spans = if i == 0 {
                prefix_spans.take().unwrap()
            } else {
                Vec::new()
            };
            spans.push(Span::raw(seg));
            lines.push(Line::from(spans).style(base));
        }
    } else {
        // Degenerate narrow pane: prefix alone, then text on its own full-width lines.
        lines.push(Line::from(prefix_spans).style(base));
        for seg in segments {
            lines.push(Line::from(Span::raw(seg)).style(base));
        }
    }
    lines
}

fn styled(content: String, color: Color, bold: bool, colored: bool) -> Span<'static> {
    if !colored {
        return Span::raw(content);
    }
    let mut style = Style::default().fg(color);
    if bold {
        style = style.add_modifier(Modifier::BOLD);
    }
    Span::styled(content, style)
}

/// Total display width of a string in terminal cells.
fn str_width(s: &str) -> usize {
    s.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// Greedy wrap by cell width. `first` is the budget for the first segment,
/// `rest` for each following one. Wrapping is per-character (not per-word),
/// which suits CJK chat; long Latin words may break mid-word.
fn wrap_str(s: &str, first: usize, rest: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut cur_w = 0usize;
    let mut budget = first.max(1);

    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if cur_w + cw > budget && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            cur_w = 0;
            budget = rest.max(1);
        }
        cur.push(ch);
        cur_w += cw;
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{str_width, wrap_message, wrap_str};
    use crate::message::ChatMessage;
    use chrono::DateTime;
    use ratatui::style::Color;

    #[test]
    fn full_width_chars_count_as_two_cells() {
        assert_eq!(str_width("a"), 1);
        assert_eq!(str_width("あ"), 2);
        assert_eq!(str_width("aあ"), 3);
    }

    #[test]
    fn wraps_latin_by_cell_width() {
        assert_eq!(wrap_str("abcd", 2, 2), vec!["ab", "cd"]);
        // First segment budget differs from the rest.
        assert_eq!(wrap_str("abcde", 1, 2), vec!["a", "bc", "de"]);
    }

    #[test]
    fn wraps_full_width_without_splitting_a_cell() {
        // Each "あ" is 2 cells; a width-2 budget fits exactly one per line.
        assert_eq!(wrap_str("ああ", 2, 2), vec!["あ", "あ"]);
        // Mixed: "aあ" in width 2 -> "a" then "あ" (a=1, あ=2 won't fit beside a).
        assert_eq!(wrap_str("aあ", 2, 2), vec!["a", "あ"]);
    }

    #[test]
    fn empty_input_yields_no_segments() {
        assert!(wrap_str("", 4, 4).is_empty());
    }

    fn sample(text: &str, name: &str) -> ChatMessage {
        ChatMessage {
            // Fixed epoch -> deterministic. Only the prefix WIDTH matters here,
            // and "HH:MM" is always 5 cells regardless of the local timezone, so
            // the line-count assertions below hold everywhere.
            timestamp: DateTime::from_timestamp(0, 0).unwrap(),
            display_name: name.to_string(),
            name_color: Color::White,
            text: text.to_string(),
            is_self_mention: false,
        }
    }

    #[test]
    fn narrow_pane_terminates_and_emits_lines() {
        // width 1 with full-width text: the prefix cannot fit, so it takes its own
        // line and each 2-cell char lands on its own line (N1). Must not loop/panic.
        let m = sample("ああ", "bob");
        let lines = wrap_message(&m, 1, Color::Reset, Color::Reset, false);
        assert_eq!(lines.len(), 3); // prefix line + two char lines
    }

    #[test]
    fn oversized_prefix_takes_its_own_line() {
        // Prefix "HH:MM verylongusername: " is 24 cells, wider than an 8-cell pane,
        // so it occupies line 0 alone and "hello" wraps onto its own line (N2).
        let m = sample("hello", "verylongusername");
        let lines = wrap_message(&m, 8, Color::Reset, Color::Reset, false);
        assert_eq!(lines.len(), 2); // prefix line + one text line
    }
}
