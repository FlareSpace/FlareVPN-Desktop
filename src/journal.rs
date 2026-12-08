use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

const CAPACITY: usize = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Debug,
    Info,
    Warn,
    Error,
    Fatal,
    Default,
}

impl LogLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Debug => "DEBUG",
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Fatal => "FATAL",
            Self::Default => "",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: LogLevel,
    pub message: String,
}

pub fn parse_line(raw: &str, fallback: LogLevel) -> LogEntry {
    let trimmed = strip_ansi(raw).trim().to_string();
    let Some((index, level)) = find_level(&trimmed) else {
        let (timestamp, message) = split_clock_prefix(&trimmed);
        return LogEntry {
            timestamp,
            level: fallback,
            message,
        };
    };

    let timestamp = trimmed[..index].trim().to_string();
    let mut message = trimmed[index + level.label().len()..].trim_start();
    if let Some(rest) = message.strip_prefix('[') {
        message = rest
            .split_once(']')
            .map_or(rest, |(_, tail)| tail)
            .trim_start();
    }
    let message = message
        .trim_start_matches([':', '-', ' '])
        .trim_end()
        .to_string();

    LogEntry {
        timestamp,
        level,
        message,
    }
}

fn find_level(line: &str) -> Option<(usize, LogLevel)> {
    let mut offset = 0;
    for token in line.split_whitespace() {
        let index = line[offset..].find(token).map_or(offset, |at| offset + at);
        offset = index + token.len();
        if index > 64 {
            break;
        }
        for (prefix, level) in [
            ("FATAL", LogLevel::Fatal),
            ("ERROR", LogLevel::Error),
            ("WARN", LogLevel::Warn),
            ("INFO", LogLevel::Info),
            ("DEBUG", LogLevel::Debug),
        ] {
            if let Some(rest) = token.strip_prefix(prefix) {
                if rest.is_empty() || rest.starts_with(['[', ':', ' ', '\t']) {
                    return Some((index, level));
                }
            }
        }
    }
    None
}

fn split_clock_prefix(line: &str) -> (String, String) {
    let bytes = line.as_bytes();
    let clock = bytes.len() >= 8
        && bytes[0].is_ascii_digit()
        && bytes[1].is_ascii_digit()
        && bytes[2] == b':'
        && bytes[3].is_ascii_digit()
        && bytes[4].is_ascii_digit()
        && bytes[5] == b':'
        && bytes[6].is_ascii_digit()
        && bytes[7].is_ascii_digit();
    if clock {
        return (line[..8].to_string(), line[8..].trim_start().to_string());
    }
    (String::new(), line.to_string())
}

fn strip_ansi(line: &str) -> String {
    let mut result = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(character) = chars.next() {
        if character != '\u{1b}' {
            result.push(character);
            continue;
        }
        if chars.next() == Some('[') {
            for escape in chars.by_ref() {
                if escape.is_ascii_alphabetic() {
                    break;
                }
            }
        }
    }
    result
}

#[derive(Clone, Default)]
pub struct CoreLog {
    lines: Arc<Mutex<VecDeque<String>>>,
}

impl CoreLog {
    pub fn push(&self, line: String) {
        if line.trim().is_empty() {
            return;
        }
        if let Ok(mut lines) = self.lines.lock() {
            if lines.len() == CAPACITY {
                lines.pop_front();
            }
            lines.push_back(line);
        }
    }

    pub fn entries(&self) -> Vec<LogEntry> {
        match self.lines.lock() {
            Ok(lines) => lines
                .iter()
                .map(|line| parse_line(line, LogLevel::Debug))
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn lines(&self) -> Vec<String> {
        self.lines
            .lock()
            .map(|lines| lines.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn clear(&self) {
        if let Ok(mut lines) = self.lines.lock() {
            lines.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timestamped_core_line() {
        let entry = parse_line(
            "+0500 2026-07-21 07:26:15 INFO network: updated default interface",
            LogLevel::Debug,
        );
        assert_eq!(entry.level, LogLevel::Info);
        assert_eq!(entry.timestamp, "+0500 2026-07-21 07:26:15");
        assert_eq!(entry.message, "network: updated default interface");
    }

    #[test]
    fn parses_bracketed_core_line() {
        let entry = parse_line("WARN[0000] outbound DNS rule is deprecated", LogLevel::Info);
        assert_eq!(entry.level, LogLevel::Warn);
        assert_eq!(entry.timestamp, "");
        assert_eq!(entry.message, "outbound DNS rule is deprecated");
    }

    #[test]
    fn strips_ansi_sequences() {
        let entry = parse_line(
            "\u{1b}[31mFATAL\u{1b}[0m[0000] create service",
            LogLevel::Info,
        );
        assert_eq!(entry.level, LogLevel::Fatal);
        assert_eq!(entry.message, "create service");
    }

    #[test]
    fn keeps_app_journal_clock() {
        let entry = parse_line("12:34:56  connected", LogLevel::Info);
        assert_eq!(entry.level, LogLevel::Info);
        assert_eq!(entry.timestamp, "12:34:56");
        assert_eq!(entry.message, "connected");
    }
}
