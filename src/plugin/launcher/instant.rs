//! Instant launcher results: math calculator, Unix timestamp conversion, `now`, and UUID v4.
//! Pure logic without GPUI or OS subprocess dependencies.

use chrono::{Local, TimeZone, Utc};

use crate::plugin::protocol::{CommandAction, ResultDetail, ResultKind, ResultTitle, SearchResult};

pub fn evaluate(query: &str, seed: u64) -> Vec<SearchResult> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let lowered = trimmed.to_ascii_lowercase();
    if lowered == "uuid" {
        let uuid = generate_uuid_v4(seed);
        return vec![instant_result(
            uuid.clone(),
            "UUID v4 · Enter to copy".to_owned(),
            uuid,
        )];
    }

    if matches!(lowered.as_str(), "now" | "ts" | "timestamp") || trimmed == "时间戳" {
        let now_local = Local::now();
        let seconds = now_local.timestamp();
        let millis = now_local.timestamp_millis();
        let formatted = now_local.format("%Y-%m-%d %H:%M:%S").to_string();
        return vec![
            instant_result(
                seconds.to_string(),
                format!("{formatted} · Unix (s)"),
                seconds.to_string(),
            ),
            instant_result(
                formatted.clone(),
                format!("{millis} · Unix (ms)"),
                formatted,
            ),
        ];
    }

    if let Some(timestamp_result) = evaluate_timestamp(trimmed) {
        return vec![timestamp_result];
    }

    if let Some(calc_result) = evaluate_math(trimmed) {
        return vec![calc_result];
    }

    Vec::new()
}

fn instant_result(title: String, detail: String, copy_text: String) -> SearchResult {
    SearchResult {
        title: ResultTitle::Instant(title),
        detail: ResultDetail::Literal(detail),
        kind: ResultKind::Instant,
        icon_path: None,
        action: CommandAction::CopyText(copy_text),
    }
}

pub(super) fn evaluate_timestamp(input: &str) -> Option<SearchResult> {
    if !input.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }

    match input.len() {
        10 => {
            let seconds: i64 = input.parse().ok()?;
            // 2000-01-01 to 2100-01-01
            if !(946_684_800..=4_102_444_800).contains(&seconds) {
                return None;
            }
            let utc = Utc.timestamp_opt(seconds, 0).single()?;
            let local = utc.with_timezone(&Local);
            let local_str = local.format("%Y-%m-%d %H:%M:%S").to_string();
            let utc_str = utc.format("%Y-%m-%d %H:%M:%S UTC").to_string();
            Some(instant_result(
                local_str.clone(),
                format!("{input}s → {utc_str}"),
                local_str,
            ))
        }
        13 => {
            let millis: i64 = input.parse().ok()?;
            if !(946_684_800_000..=4_102_444_800_000).contains(&millis) {
                return None;
            }
            let utc = Utc.timestamp_millis_opt(millis).single()?;
            let local = utc.with_timezone(&Local);
            let local_str = local.format("%Y-%m-%d %H:%M:%S%.3f").to_string();
            let utc_str = utc.format("%Y-%m-%d %H:%M:%S%.3f UTC").to_string();
            Some(instant_result(
                local_str.clone(),
                format!("{input}ms → {utc_str}"),
                local_str,
            ))
        }
        _ => None,
    }
}

fn generate_uuid_v4(seed: u64) -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};

    let mut bytes = [0u8; 16];
    let s1 = RandomState::new();
    let mut h1 = s1.build_hasher();
    h1.write_u64(seed);
    h1.write_u64(0x9e37_79b9_7f4a_7c15);
    let part1 = h1.finish();

    let s2 = RandomState::new();
    let mut h2 = s2.build_hasher();
    h2.write_u64(seed.wrapping_mul(0xbf58_476d_1ce4_e5b9));
    h2.write_u64(part1);
    let part2 = h2.finish();

    bytes[..8].copy_from_slice(&part1.to_le_bytes());
    bytes[8..].copy_from_slice(&part2.to_le_bytes());

    // Set RFC 4122 version 4 and variant 10xx bits.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15],
    )
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Number(f64),
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    LParen,
    RParen,
}

fn evaluate_math(input: &str) -> Option<SearchResult> {
    let (tokens, has_operator_or_radix) = tokenize(input)?;
    if !has_operator_or_radix || tokens.is_empty() {
        return None;
    }

    let mut parser = Parser {
        tokens: &tokens,
        pos: 0,
    };
    let value = parser.parse_expr()?;
    if parser.pos != tokens.len() || !value.is_finite() {
        return None;
    }

    let formatted = format_number(value);
    let detail = if input.starts_with("0x")
        || input.starts_with("0X")
        || input.starts_with("0b")
        || input.starts_with("0B")
    {
        if value >= 0.0 && value.fract() == 0.0 && value <= u64::MAX as f64 {
            let int_val = value as u64;
            format!("{input} = {formatted} · 0x{int_val:X}")
        } else {
            format!("{input} = {formatted}")
        }
    } else {
        format!("{input} = {formatted}")
    };

    Some(instant_result(formatted.clone(), detail, formatted))
}

fn format_number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    let rounded = value.round();
    if (value - rounded).abs() < 1e-10 && rounded.abs() < 1e15 {
        return format!("{}", rounded as i64);
    }
    // Trim floating-point noise such as 0.1 + 0.2 = 0.30000000000000004.
    let s = format!("{value:.10}");
    let trimmed = s.trim_end_matches('0').trim_end_matches('.');
    if trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn tokenize(input: &str) -> Option<(Vec<Token>, bool)> {
    let bytes = input.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();
    let mut has_operator_or_radix = false;

    while i < bytes.len() {
        let ch = bytes[i];
        if ch.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match ch {
            b'+' => {
                tokens.push(Token::Plus);
                has_operator_or_radix = true;
                i += 1;
            }
            b'-' => {
                tokens.push(Token::Minus);
                has_operator_or_radix = true;
                i += 1;
            }
            b'*' => {
                tokens.push(Token::Star);
                has_operator_or_radix = true;
                i += 1;
            }
            b'/' => {
                tokens.push(Token::Slash);
                has_operator_or_radix = true;
                i += 1;
            }
            b'%' => {
                tokens.push(Token::Percent);
                has_operator_or_radix = true;
                i += 1;
            }
            b'^' => {
                tokens.push(Token::Caret);
                has_operator_or_radix = true;
                i += 1;
            }
            b'(' => {
                tokens.push(Token::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(Token::RParen);
                i += 1;
            }
            b'0' if i + 1 < bytes.len() && matches!(bytes[i + 1], b'x' | b'X' | b'b' | b'B') => {
                let radix = if matches!(bytes[i + 1], b'x' | b'X') {
                    16
                } else {
                    2
                };
                i += 2;
                let start = i;
                while i < bytes.len()
                    && ((radix == 16 && bytes[i].is_ascii_hexdigit())
                        || (radix == 2 && matches!(bytes[i], b'0' | b'1'))
                        || bytes[i] == b'_')
                {
                    i += 1;
                }
                if start == i {
                    return None;
                }
                let digits: String = input[start..i].chars().filter(|&c| c != '_').collect();
                let value = u64::from_str_radix(&digits, radix).ok()?;
                tokens.push(Token::Number(value as f64));
                has_operator_or_radix = true;
            }
            b'0'..=b'9' | b'.' => {
                let start = i;
                let mut seen_dot = ch == b'.';
                i += 1;
                while i < bytes.len() {
                    if bytes[i].is_ascii_digit() || bytes[i] == b'_' {
                        i += 1;
                    } else if bytes[i] == b'.' && !seen_dot {
                        seen_dot = true;
                        i += 1;
                    } else {
                        break;
                    }
                }
                let raw: String = input[start..i].chars().filter(|&c| c != '_').collect();
                let value: f64 = raw.parse().ok()?;
                tokens.push(Token::Number(value));
            }
            _ => return None,
        }
    }

    Some((tokens, has_operator_or_radix))
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&Token> {
        let token = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(token)
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut left = self.parse_term()?;
        while let Some(token) = self.peek() {
            match token {
                Token::Plus => {
                    self.next();
                    left += self.parse_term()?;
                }
                Token::Minus => {
                    self.next();
                    left -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut left = self.parse_power()?;
        while let Some(token) = self.peek() {
            match token {
                Token::Star => {
                    self.next();
                    left *= self.parse_power()?;
                }
                Token::Slash => {
                    self.next();
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return None;
                    }
                    left /= right;
                }
                Token::Percent => {
                    self.next();
                    let right = self.parse_power()?;
                    if right == 0.0 {
                        return None;
                    }
                    left %= right;
                }
                _ => break,
            }
        }
        Some(left)
    }

    fn parse_power(&mut self) -> Option<f64> {
        let base = self.parse_unary()?;
        if matches!(self.peek(), Some(Token::Caret)) {
            self.next();
            let exponent = self.parse_power()?;
            Some(base.powf(exponent))
        } else {
            Some(base)
        }
    }

    fn parse_unary(&mut self) -> Option<f64> {
        match self.peek() {
            Some(Token::Plus) => {
                self.next();
                self.parse_unary()
            }
            Some(Token::Minus) => {
                self.next();
                Some(-self.parse_unary()?)
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.next()? {
            Token::Number(value) => Some(*value),
            Token::LParen => {
                let value = self.parse_expr()?;
                if !matches!(self.next(), Some(Token::RParen)) {
                    return None;
                }
                Some(value)
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_basic_math() {
        let results = evaluate("(12 + 8) * 3.5", 1);
        assert_eq!(results.len(), 1);
        assert!(matches!(&results[0].title, ResultTitle::Instant(value) if value == "70"));

        let float_results = evaluate("0.1 + 0.2", 1);
        assert!(matches!(&float_results[0].title, ResultTitle::Instant(value) if value == "0.3"));

        let hex_results = evaluate("0xff", 1);
        assert!(matches!(&hex_results[0].title, ResultTitle::Instant(value) if value == "255"));

        // Plain numbers without operators should not trigger calculator.
        assert!(evaluate("12345", 1).is_empty());
    }

    #[test]
    fn evaluates_timestamps_and_uuid() {
        let ts = evaluate("1733188800", 1);
        assert_eq!(ts.len(), 1);

        let now = evaluate("now", 1);
        assert_eq!(now.len(), 2);

        let uuid = evaluate("uuid", 42);
        assert_eq!(uuid.len(), 1);
        let ResultTitle::Instant(text) = &uuid[0].title else {
            panic!("expected instant result");
        };
        assert_eq!(text.len(), 36);
        assert_eq!(&text[14..15], "4");
    }
}
