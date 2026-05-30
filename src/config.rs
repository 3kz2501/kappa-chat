//! Config file (`config.toml`) loading and merge with CLI args.
//!
//! Precedence: CLI args > config file > built-in defaults. A missing config
//! file is not an error; a malformed one is (a typo should be surfaced, not
//! silently ignored). Individual unparseable color values fall back to default.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ratatui::style::Color;
use serde::Deserialize;

use crate::cli::{self, Args};

const DEFAULT_SCROLLBACK: usize = 2000;

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct FileConfig {
    pub channel: Option<String>,
    pub me: Option<String>,
    #[serde(default)]
    pub colors: ColorsConfig,
}

#[derive(Debug, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ColorsConfig {
    pub mention_bg: Option<String>,
    pub timestamp: Option<String>,
    pub status_ok: Option<String>,
    pub status_warn: Option<String>,
    pub status_err: Option<String>,
}

/// Fully resolved runtime configuration.
#[derive(Debug)]
pub struct ResolvedConfig {
    pub channel: String,
    pub me: Option<String>,
    pub scrollback: usize,
    pub no_color: bool,
    pub colors: Colors,
}

#[derive(Debug, Clone)]
pub struct Colors {
    pub mention_bg: Color,
    pub timestamp: Color,
    pub status_ok: Color,
    pub status_warn: Color,
    pub status_err: Color,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            mention_bg: Color::Rgb(58, 42, 0),
            timestamp: Color::DarkGray,
            status_ok: Color::Green,
            status_warn: Color::Yellow,
            status_err: Color::Red,
        }
    }
}

/// Resolve CLI args against the config file into the final runtime config.
pub fn resolve(args: Args) -> Result<ResolvedConfig> {
    let path = args.config.clone().or_else(default_config_path);
    let file = match &path {
        Some(p) if p.exists() => load_file(p)?,
        _ => FileConfig::default(),
    };

    let channel_input = args.channel.or(file.channel).context(
        "no channel given: pass a channel URL/name as an argument or set `channel` in config.toml",
    )?;
    let channel = cli::parse_channel(&channel_input)?;

    let me = args.me.or(file.me);
    let scrollback = args.scrollback.unwrap_or(DEFAULT_SCROLLBACK);

    let mut colors = Colors::default();
    apply_color(&mut colors.mention_bg, &file.colors.mention_bg);
    apply_color(&mut colors.timestamp, &file.colors.timestamp);
    apply_color(&mut colors.status_ok, &file.colors.status_ok);
    apply_color(&mut colors.status_warn, &file.colors.status_warn);
    apply_color(&mut colors.status_err, &file.colors.status_err);

    Ok(ResolvedConfig {
        channel,
        me,
        scrollback,
        no_color: args.no_color,
        colors,
    })
}

fn default_config_path() -> Option<PathBuf> {
    directories::ProjectDirs::from("", "", "kappa")
        .map(|d| d.config_dir().join("config.toml"))
}

fn load_file(path: &Path) -> Result<FileConfig> {
    let text = std::fs::read_to_string(path)
        .with_context(|| format!("reading config {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("parsing config {}", path.display()))
}

/// Overwrite `target` only when `raw` is present and parses; otherwise keep the
/// default so one bad color never blocks startup.
fn apply_color(target: &mut Color, raw: &Option<String>) {
    if let Some(s) = raw
        && let Some(c) = parse_color(s)
    {
        *target = c;
    }
}

/// Parse `#rrggbb` hex or a small set of named colors into a ratatui `Color`.
fn parse_color(s: &str) -> Option<Color> {
    let s = s.trim();
    if let Some(hex) = s.strip_prefix('#') {
        // Validate ASCII hex + length BEFORE slicing, so a multibyte string can
        // never cause a non-char-boundary panic.
        if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            return Some(Color::Rgb(r, g, b));
        }
        return None;
    }
    match s.to_ascii_lowercase().as_str() {
        "black" => Some(Color::Black),
        "red" => Some(Color::Red),
        "green" => Some(Color::Green),
        "yellow" => Some(Color::Yellow),
        "blue" => Some(Color::Blue),
        "magenta" => Some(Color::Magenta),
        "cyan" => Some(Color::Cyan),
        "gray" | "grey" => Some(Color::Gray),
        "darkgray" | "darkgrey" => Some(Color::DarkGray),
        "white" => Some(Color::White),
        _ => None,
    }
}
