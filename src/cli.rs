//! Command-line surface and channel-name extraction.

use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::Parser;

#[derive(Parser, Debug)]
#[command(name = "kappa", about = "Read-only Twitch chat viewer TUI")]
pub struct Args {
    /// Channel URL (https://twitch.tv/<name>) or a bare channel name.
    pub channel: Option<String>,

    /// Your own handle; messages mentioning it are highlighted.
    #[arg(long, visible_alias = "highlight")]
    pub me: Option<String>,

    /// Path to config.toml (overrides the default XDG location).
    #[arg(long)]
    pub config: Option<PathBuf>,

    /// Max chat messages retained for scrollback.
    #[arg(long)]
    pub scrollback: Option<usize>,

    /// Disable all ANSI colors.
    #[arg(long)]
    pub no_color: bool,
}

/// Extract the Twitch channel login from a URL or bare name.
///
/// Accepts `https://twitch.tv/foo`, `twitch.tv/foo`, `#foo`, or `foo`, possibly
/// with a trailing `/` or `?query`. Validates the login charset so a malformed
/// input fails before we try to JOIN.
pub fn parse_channel(input: &str) -> Result<String> {
    let trimmed = input.trim();
    // Drop any query string; keep `#` since it is the IRC channel prefix.
    let path = trimmed.split('?').next().unwrap_or(trimmed);
    let segment = path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim_start_matches('#');
    let login = segment.to_ascii_lowercase();

    if login.is_empty() {
        bail!("could not extract a channel name from {input:?}");
    }
    if !login.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("invalid Twitch channel name {login:?} (allowed: a-z, 0-9, _)");
    }
    Ok(login)
}

#[cfg(test)]
mod tests {
    use super::parse_channel;

    #[test]
    fn extracts_from_url() {
        assert_eq!(parse_channel("https://twitch.tv/Foo").unwrap(), "foo");
        assert_eq!(parse_channel("https://www.twitch.tv/foo/").unwrap(), "foo");
        assert_eq!(parse_channel("twitch.tv/Bar").unwrap(), "bar");
    }

    #[test]
    fn extracts_from_bare_and_hash() {
        assert_eq!(parse_channel("foo").unwrap(), "foo");
        assert_eq!(parse_channel("#Foo").unwrap(), "foo");
        assert_eq!(parse_channel("  foo_123  ").unwrap(), "foo_123");
    }

    #[test]
    fn strips_query() {
        assert_eq!(parse_channel("https://twitch.tv/foo?lang=en").unwrap(), "foo");
    }

    #[test]
    fn rejects_invalid() {
        assert!(parse_channel("").is_err());
        assert!(parse_channel("bad name").is_err());
        assert!(parse_channel("foo!").is_err());
    }
}
