//! Terminal lifecycle guard.

use ratatui::DefaultTerminal;

/// RAII guard owning the terminal handle. `ratatui::init()` enters the alternate
/// screen, enables raw mode, and installs a panic hook that calls `restore()`.
/// This guard additionally calls `restore()` on `Drop`, covering the normal
/// return and `?`-early-return paths. Calling `restore()` twice is harmless.
pub struct TerminalGuard {
    pub terminal: DefaultTerminal,
}

impl TerminalGuard {
    pub fn new() -> Self {
        Self {
            terminal: ratatui::init(),
        }
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        ratatui::restore();
    }
}
