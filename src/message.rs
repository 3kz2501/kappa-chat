//! The display-ready logical chat message (pre-wrap value object).

use chrono::{DateTime, Local, Utc};
use ratatui::style::Color;
use twitch_irc::message::PrivmsgMessage;

/// One chat line in logical form. Physical (wrapped) lines are derived at draw
/// time from this; nothing here depends on terminal width.
#[derive(Debug, Clone)]
pub struct ChatMessage {
    pub timestamp: DateTime<Utc>,
    pub display_name: String,
    pub name_color: Color,
    pub text: String,
    pub is_self_mention: bool,
}

impl ChatMessage {
    /// Build from a parsed Twitch PRIVMSG. `me` is the local user's handle used
    /// for self-mention highlighting (already without a leading `@`).
    pub fn from_privmsg(msg: PrivmsgMessage, me: Option<&str>) -> Self {
        let text = sanitize(&msg.message_text);
        let is_self_mention = me.is_some_and(|me| mentions(&text, me));
        // Twitch sends `color` only when the user picked one; otherwise derive a
        // stable per-user color (mirrors the website's pseudorandom assignment).
        let name_color = msg
            .name_color
            .map(|c| Color::Rgb(c.r, c.g, c.b))
            .unwrap_or_else(|| pseudo_color(&msg.sender.login));
        Self {
            timestamp: msg.server_timestamp,
            // Sanitize the display name too: it is peer-controlled network input
            // on the same trust boundary as the message text (W1).
            display_name: sanitize(&msg.sender.name),
            name_color,
            text,
            is_self_mention,
        }
    }

    /// Local-time `HH:MM` for the line head.
    pub fn local_hhmm(&self) -> String {
        self.timestamp
            .with_timezone(&Local)
            .format("%H:%M")
            .to_string()
    }
}

/// Strip control characters (C0/C1, incl. ESC) so a hostile chat message cannot
/// inject terminal escape sequences when rendered. This is a trust boundary:
/// the text comes straight from the network.
pub(crate) fn sanitize(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// Case-insensitive whole-word match of `me` (optionally `@`-prefixed in chat).
fn mentions(text: &str, me: &str) -> bool {
    let me = me.trim_start_matches('@').to_ascii_lowercase();
    if me.is_empty() {
        return false;
    }
    text.to_ascii_lowercase()
        // Split on anything that is not a Twitch login char; `@` is a separator,
        // so "@me" and "me," both yield the bare word "me".
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|word| word == me)
}

/// Readable truecolor palette for users without a Twitch-assigned color.
const PALETTE: [Color; 12] = [
    Color::Rgb(255, 99, 99),
    Color::Rgb(255, 165, 71),
    Color::Rgb(240, 219, 79),
    Color::Rgb(141, 214, 99),
    Color::Rgb(99, 214, 168),
    Color::Rgb(86, 196, 222),
    Color::Rgb(108, 154, 255),
    Color::Rgb(160, 130, 255),
    Color::Rgb(214, 124, 224),
    Color::Rgb(255, 130, 178),
    Color::Rgb(199, 178, 153),
    Color::Rgb(120, 200, 160),
];

/// Deterministic per-login color via FNV-1a. `wrapping_mul` avoids the debug-mode
/// overflow panic of bare `*` while giving the usual hash spread.
fn pseudo_color(login: &str) -> Color {
    let mut h: u32 = 0x811c_9dc5;
    for b in login.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    PALETTE[(h as usize) % PALETTE.len()]
}

#[cfg(test)]
mod tests {
    use super::{mentions, sanitize};

    #[test]
    fn mention_is_whole_word_case_insensitive() {
        assert!(mentions("hey @Me how are you", "me"));
        assert!(mentions("ping me, please", "me"));
        assert!(mentions("@me", "@me"));
        assert!(!mentions("meatball time", "me"));
        assert!(!mentions("nothing here", "me"));
        assert!(!mentions("anything", ""));
    }

    #[test]
    fn sanitize_strips_control_and_escapes() {
        // The dangerous byte is ESC (0x1b); once it is removed the remaining
        // "[31m" is inert literal text the terminal cannot interpret as a color
        // code. BEL (0x07) is dropped too. The key safety property is that no
        // ESC survives, so no escape sequence can ever be reconstructed.
        let out = sanitize("a\x1b[31mb\x07c");
        assert_eq!(out, "a[31mbc");
        assert!(!out.contains('\x1b'));
        assert_eq!(sanitize("日本語"), "日本語");
        assert_eq!(sanitize("plain"), "plain");
    }
}
