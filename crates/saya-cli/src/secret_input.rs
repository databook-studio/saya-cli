//! Reading a secret the user types: nothing is echoed. On a terminal the line
//! is read key by key in raw mode (so it never reaches the screen or the
//! scrollback); a pipe or a file is read as one bounded line. The value is
//! returned to the caller and never printed or logged here.

use std::io::{self, BufRead, IsTerminal, Read};

use ratatui::crossterm::{
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    terminal::{disable_raw_mode, enable_raw_mode, is_raw_mode_enabled},
};

/// The longest secret accepted, in bytes. Provider keys are far shorter.
pub(crate) const SECRET_MAX_BYTES: usize = 8 * 1024;

/// Why no secret was read.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SecretInputError {
    /// The user pressed Esc or Ctrl-C, or the input ended without a line.
    Cancelled,
    /// The line was blank.
    Empty,
    /// The line exceeded [`SECRET_MAX_BYTES`].
    TooLong,
    /// The terminal could not be read or put into no-echo mode.
    Terminal,
}

impl std::fmt::Display for SecretInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Cancelled => "no key was entered",
            Self::Empty => "the key must not be empty",
            Self::TooLong => "the key is longer than 8 KiB",
            Self::Terminal => "the terminal could not be read without echo",
        })
    }
}

/// Whether stdin is a terminal, i.e. whether typing would be echoed.
pub(crate) fn stdin_is_terminal() -> bool {
    io::stdin().is_terminal()
}

/// One secret line. `hidden` reads from the terminal with echo off; otherwise
/// one bounded line comes from `input` (a pipe, or a scripted test input).
pub(crate) fn read_secret(
    input: &mut dyn BufRead,
    hidden: bool,
) -> Result<String, SecretInputError> {
    let raw = if hidden {
        read_hidden()?
    } else {
        read_bounded_line(input)?
    };
    finish(raw)
}

/// Everything up to the first newline, at most one byte past the bound so an
/// oversized line is detected without buffering it.
fn read_bounded_line(input: &mut dyn BufRead) -> Result<String, SecretInputError> {
    let mut bytes = Vec::new();
    let limit = (SECRET_MAX_BYTES + 3) as u64;
    let taken = input
        .take(limit)
        .read_until(b'\n', &mut bytes)
        .map_err(|_| SecretInputError::Terminal)?;
    if taken == 0 {
        return Err(SecretInputError::Cancelled);
    }
    String::from_utf8(bytes).map_err(|_| SecretInputError::Terminal)
}

fn finish(raw: String) -> Result<String, SecretInputError> {
    let value = raw.trim_end_matches(['\r', '\n']).trim();
    if value.is_empty() {
        return Err(SecretInputError::Empty);
    }
    if value.len() > SECRET_MAX_BYTES {
        return Err(SecretInputError::TooLong);
    }
    Ok(value.to_owned())
}

struct RawMode;

impl RawMode {
    fn enter() -> Result<Self, SecretInputError> {
        if is_raw_mode_enabled().map_err(|_| SecretInputError::Terminal)? {
            return Err(SecretInputError::Terminal);
        }
        enable_raw_mode().map_err(|_| SecretInputError::Terminal)?;
        Ok(Self)
    }
}

impl Drop for RawMode {
    fn drop(&mut self) {
        let _ = disable_raw_mode();
    }
}

/// Key-by-key read with nothing echoed. Bracketed paste is never enabled, so
/// pasted text arrives as keys and meets the same bound.
fn read_hidden() -> Result<String, SecretInputError> {
    let _raw = RawMode::enter()?;
    let mut line = String::new();
    loop {
        let Event::Key(key) = event::read().map_err(|_| SecretInputError::Terminal)? else {
            continue;
        };
        if key.kind == KeyEventKind::Release {
            continue;
        }
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if key.code == KeyCode::Esc || (control && key.code == KeyCode::Char('c')) {
            return Err(SecretInputError::Cancelled);
        }
        match key.code {
            KeyCode::Enter => return Ok(line),
            KeyCode::Backspace => {
                line.pop();
            }
            KeyCode::Char(character) if !control => {
                if line.len() + character.len_utf8() > SECRET_MAX_BYTES {
                    return Err(SecretInputError::TooLong);
                }
                line.push(character);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "secret_input_tests.rs"]
mod tests;
