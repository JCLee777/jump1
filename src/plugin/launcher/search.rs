//! Pure launcher search model and matching rules.

use std::path::PathBuf;

use crate::{platform::home_dir, plugin::protocol::*, text_search};

pub fn search(query: &str, apps: &[ApplicationEntry]) -> Vec<SearchResult> {
    let query = query.trim();
    let mut results = Vec::new();

    if query.is_empty() {
        if let Some(home) = home_dir() {
            results.push(SearchResult {
                title: ResultTitle::OpenHome,
                detail: ResultDetail::Literal(home.display().to_string()),
                kind: ResultKind::QuickAction,
                icon_path: None,
                action: CommandAction::Path(home.clone()),
            });
            let downloads = home.join("Downloads");
            if downloads.exists() {
                results.push(SearchResult {
                    title: ResultTitle::OpenDownloads,
                    detail: ResultDetail::Literal(downloads.display().to_string()),
                    kind: ResultKind::QuickAction,
                    icon_path: None,
                    action: CommandAction::Path(downloads),
                });
            }
            let documents = home.join("Documents");
            if documents.exists() {
                results.push(SearchResult {
                    title: ResultTitle::OpenDocuments,
                    detail: ResultDetail::Literal(documents.display().to_string()),
                    kind: ResultKind::QuickAction,
                    icon_path: None,
                    action: CommandAction::Path(documents),
                });
            }
        }
    }

    let mut path_results = Vec::new();
    if !query.is_empty() {
        if let Some(path) = resolve_local_path(query) {
            let display_name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| path.display().to_string());
            let detail = ResultDetail::Literal(path.display().to_string());
            path_results.push(SearchResult {
                title: ResultTitle::RevealPath(display_name.clone()),
                detail: detail.clone(),
                kind: ResultKind::Path,
                icon_path: None,
                action: CommandAction::RevealPath(path.clone()),
            });
            if path.is_file() {
                path_results.push(SearchResult {
                    title: ResultTitle::OpenPath(display_name),
                    detail,
                    kind: ResultKind::Path,
                    icon_path: None,
                    action: CommandAction::Path(path),
                });
            }
        }
    }

    let lowered = query.to_lowercase();
    let normalized = text_search::normalize(query);
    let mut matching_apps: Vec<_> = if query.is_empty() {
        Vec::new()
    } else {
        apps.iter()
            .filter_map(|app| {
                app.search_terms
                    .iter()
                    .filter_map(|term| application_match_score(term, &lowered, &normalized))
                    .min()
                    .map(|score| (score, app))
            })
            .collect()
    };
    matching_apps.sort_by(|(left_score, left), (right_score, right)| {
        left_score
            .cmp(right_score)
            .then_with(|| left.name.cmp(&right.name))
    });
    results.extend(path_results);
    results.extend(
        matching_apps
            .into_iter()
            .take(20)
            .map(|(_, app)| SearchResult {
                title: ResultTitle::Application(app.name.clone()),
                detail: ResultDetail::Literal(String::new()),
                kind: ResultKind::Application,
                icon_path: app.icon_path.clone(),
                action: CommandAction::Application(app.clone()),
            }),
    );

    if !query.is_empty() {
        let url = if query.starts_with("https://") || query.starts_with("http://") {
            query.to_owned()
        } else {
            format!("https://www.google.com/search?q={}", percent_encode(query))
        };
        results.push(SearchResult {
            title: if query.starts_with("https://") || query.starts_with("http://") {
                ResultTitle::OpenUrl
            } else {
                ResultTitle::SearchWeb(query.to_owned())
            },
            detail: ResultDetail::Literal(url.clone()),
            kind: ResultKind::Web,
            icon_path: None,
            action: CommandAction::Url(url),
        });
    }

    results
}

fn application_match_score(term: &str, lowered_query: &str, normalized_query: &str) -> Option<u8> {
    if lowered_query.is_empty() {
        return None;
    }

    let normalized_term = text_search::normalize(term);
    if term == lowered_query
        || (!normalized_query.is_empty() && normalized_term == normalized_query)
    {
        return Some(0);
    }
    if term.starts_with(lowered_query)
        || (!normalized_query.is_empty() && normalized_term.starts_with(normalized_query))
    {
        return Some(1);
    }

    let token_prefix_match = term
        .split(|character: char| !character.is_alphanumeric())
        .any(|token| token.starts_with(lowered_query));
    if token_prefix_match {
        return Some(2);
    }

    // Short queries are common launcher prefixes. Matching them in the middle
    // of words makes unrelated shortcuts such as “Administrative Tools” noisy.
    if lowered_query.chars().count() <= 2 {
        return None;
    }

    if term.contains(lowered_query)
        || (!normalized_query.is_empty() && normalized_term.contains(normalized_query))
    {
        Some(3)
    } else {
        None
    }
}

/// Recognizes an existing local filesystem path from user input or clipboard text.
/// Supports `~`, `~/...`, `file://` URLs, quoted paths, shell-escaped spaces, and `:line[:col]`.
pub fn resolve_local_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\n') || trimmed.contains('\r') {
        return None;
    }

    let cleaned = strip_surrounding_quotes(trimmed);
    if cleaned.is_empty() {
        return None;
    }

    if let Some(rest) = cleaned.strip_prefix("file://") {
        let raw_path = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = percent_decode(raw_path)?;
        // Strip leading slash before a Windows drive letter like `/C:/foo`.
        let normalized = if decoded.len() >= 3
            && decoded.as_bytes()[0] == b'/'
            && decoded.as_bytes()[1].is_ascii_alphabetic()
            && decoded.as_bytes()[2] == b':'
        {
            &decoded[1..]
        } else {
            decoded.as_str()
        };
        return existing_absolute_path(normalized);
    }

    if let Some(path) = existing_absolute_path(cleaned) {
        return Some(path);
    }

    if cleaned.contains('\\') && (cleaned.starts_with('/') || cleaned.starts_with('~')) {
        let unescaped = unescape_shell_path(cleaned);
        if let Some(path) = existing_absolute_path(&unescaped) {
            return Some(path);
        }
    }

    if let Some(without_location) = strip_line_col_suffix(cleaned) {
        if let Some(path) = existing_absolute_path(without_location) {
            return Some(path);
        }
    }

    None
}

fn strip_surrounding_quotes(value: &str) -> &str {
    for quote in ['"', '\'', '`'] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|s| s.strip_suffix(quote))
        {
            return inner.trim();
        }
    }
    value
}

fn existing_absolute_path(candidate: &str) -> Option<PathBuf> {
    let path = expand_path(candidate)?;
    (path.is_absolute() && path.exists()).then_some(path)
}

fn expand_path(query: &str) -> Option<PathBuf> {
    if query == "~" {
        return home_dir();
    }
    if let Some(rest) = query.strip_prefix("~/") {
        return home_dir().map(|home| home.join(rest));
    }
    let path = PathBuf::from(query);
    path.is_absolute().then_some(path)
}

fn unescape_shell_path(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if matches!(next, ' ' | '(' | ')' | '[' | ']' | '\'' | '"' | '&' | ';') {
                    out.push(next);
                    chars.next();
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

fn strip_line_col_suffix(input: &str) -> Option<&str> {
    let (base, last) = input.rsplit_once(':')?;
    if last.is_empty() || !last.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some((earlier, mid)) = base.rsplit_once(':') {
        if !mid.is_empty() && mid.bytes().all(|b| b.is_ascii_digit()) {
            return Some(earlier);
        }
    }
    Some(base)
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)? as u8;
            let lo = (bytes[i + 2] as char).to_digit(16)? as u8;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

pub(super) fn percent_encode(value: &str) -> String {
    let mut encoded = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_existing_paths_in_common_formats() {
        let cwd = std::env::current_dir().expect("cwd");
        let cargo_toml = cwd.join("Cargo.toml");
        assert_eq!(
            resolve_local_path(&cargo_toml.display().to_string()),
            Some(cargo_toml.clone())
        );
        assert_eq!(
            resolve_local_path(&format!("\"{}\"", cargo_toml.display())),
            Some(cargo_toml.clone())
        );
        assert_eq!(
            resolve_local_path(&format!("file://{}", cargo_toml.display())),
            Some(cargo_toml.clone())
        );
        assert_eq!(
            resolve_local_path(&format!("{}:12:4", cargo_toml.display())),
            Some(cargo_toml)
        );
        assert!(resolve_local_path("not a path").is_none());
    }
}
