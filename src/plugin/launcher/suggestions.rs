//! Local clipboard suggestions. Keep the clipboard payload out of rendered rows.
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use crate::{
    plugin::{
        PluginId,
        codec::engine::{self, CodecDirection},
        protocol::{
            CommandAction, ResultDetail, ResultKind, ResultTitle, SearchResult, Suggestion,
        },
    },
    qrcode::{self, QrScanSource},
};
use gpui_kit::{ClipboardEntry, ClipboardItem};

const LIMIT: usize = 64 * 1024;

#[derive(Clone, Debug)]
pub struct QrScanJob {
    pub revision: u64,
    pub source: QrScanSource,
}

#[derive(Default, PartialEq)]
enum Source {
    #[default]
    Empty,
    Text(String),
    Image(u64),
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.len().hash(&mut hasher);
    bytes.hash(&mut hasher);
    hasher.finish()
}

impl Source {
    fn read(item: Option<&ClipboardItem>) -> (Self, Option<QrScanSource>) {
        let Some(item) = item else {
            return (Self::Empty, None);
        };
        if let Some(paths) = item.entries().iter().find_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths()),
            _ => None,
        }) {
            return match paths {
                [path] => {
                    let qr = qrcode::is_supported_image_path(path)
                        .then(|| QrScanSource::Path(path.clone()));
                    (Self::Text(path.display().to_string()), qr)
                }
                _ => (Self::Empty, None),
            };
        }
        if let Some(image) = item.entries().iter().find_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(image),
            _ => None,
        }) {
            let bytes = image.bytes();
            let qr = (bytes.len() <= qrcode::MAX_AUTO_DECODE_BYTES)
                .then(|| QrScanSource::Bytes(bytes.to_vec()));
            return (Self::Image(hash_bytes(bytes)), qr);
        }
        if item
            .entries()
            .iter()
            .map(|entry| match entry {
                ClipboardEntry::String(s) => s.text().len(),
                _ => 0,
            })
            .sum::<usize>()
            > LIMIT
        {
            return (Self::Empty, None);
        }
        let source = item
            .text()
            .filter(|s| s.len() <= LIMIT && !s.trim().is_empty())
            .map_or(Self::Empty, Self::Text);
        (source, None)
    }
}

#[derive(Default)]
pub struct Suggestions {
    source: Source,
    revision: u64,
    actions: Vec<Suggestion>,
    qr_codes: Vec<String>,
    pending_qr: Option<QrScanJob>,
}

impl Suggestions {
    pub fn update(&mut self, item: Option<&ClipboardItem>) -> bool {
        let (source, qr_source) = Source::read(item);
        if source == self.source {
            return false;
        }
        self.revision = self.revision.wrapping_add(1);
        self.source = source;
        self.qr_codes.clear();
        self.pending_qr = qr_source.map(|source| QrScanJob {
            revision: self.revision,
            source,
        });
        self.actions = match &self.source {
            Source::Empty => vec![],
            Source::Image(_) => vec![Suggestion::Image],
            Source::Text(text) => detect(text.trim()),
        };
        true
    }

    pub fn take_qr_job(&mut self) -> Option<QrScanJob> {
        self.pending_qr.take()
    }

    pub fn apply_qr_result(&mut self, revision: u64, decoded: Vec<String>) -> bool {
        if revision != self.revision || decoded.is_empty() {
            return false;
        }
        let mut qr_actions = Vec::new();
        if decoded.len() == 1 && qrcode::is_safe_http_url(&decoded[0]) {
            qr_actions.push(Suggestion::QrOpenUrl);
        }
        qr_actions.push(Suggestion::QrCopy);
        self.qr_codes = decoded;
        self.actions
            .retain(|action| !matches!(action, Suggestion::QrOpenUrl | Suggestion::QrCopy));
        for action in qr_actions.into_iter().rev() {
            self.actions.insert(0, action);
        }
        true
    }

    fn qr_preview(&self) -> Option<String> {
        if self.qr_codes.is_empty() {
            return None;
        }
        let preview = self
            .qr_codes
            .iter()
            .map(|code| code.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|code| !code.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        (!preview.is_empty()).then_some(preview)
    }

    pub fn rows(&self) -> impl Iterator<Item = SearchResult> + '_ {
        let qr_preview = self.qr_preview();
        self.actions.iter().map(move |&action| {
            let detail = match action {
                Suggestion::QrOpenUrl | Suggestion::QrCopy => qr_preview
                    .clone()
                    .map_or(ResultDetail::Suggestion, ResultDetail::Literal),
                _ => ResultDetail::Suggestion,
            };
            SearchResult {
                kind: ResultKind::Suggestion,
                title: ResultTitle::Suggestion(action),
                detail,
                icon_path: None,
                action: CommandAction::Suggestion(action, self.revision),
            }
        })
    }

    pub fn resolve(&self, action: Suggestion, revision: u64) -> Option<CommandAction> {
        if revision != self.revision || !self.actions.contains(&action) {
            return None;
        }
        if let Some(plugin) = action.plugin() {
            return Some(CommandAction::OpenPlugin(plugin));
        }
        match action {
            Suggestion::QrOpenUrl => self
                .qr_codes
                .first()
                .filter(|url| qrcode::is_safe_http_url(url))
                .map(|url| CommandAction::Url(url.clone())),
            Suggestion::QrCopy => (!self.qr_codes.is_empty())
                .then(|| CommandAction::CopyText(self.qr_codes.join("\n"))),
            _ => {
                let Source::Text(text) = &self.source else {
                    return None;
                };
                let text = text.trim();
                Some(match action {
                    Suggestion::Minify => CommandAction::CopyText(compact_json(text)),
                    Suggestion::Timestamp => super::instant::evaluate_timestamp(text)?.action,
                    Suggestion::Url => CommandAction::Url(text.to_owned()),
                    Suggestion::Reveal => {
                        CommandAction::RevealPath(super::resolve_local_path(text)?)
                    }
                    _ => return None,
                })
            }
        }
    }
}

impl Suggestion {
    fn plugin(self) -> Option<PluginId> {
        match self {
            Self::Json => Some(PluginId::Json),
            Self::Yaml => Some(PluginId::Yaml),
            Self::Markdown => Some(PluginId::Markdown),
            Self::Translate => Some(PluginId::Translate),
            Self::Codec => Some(PluginId::Codec),
            Self::Image => Some(PluginId::Clipboard),
            _ => None,
        }
    }
}

// The detector has validated the JSON. Preserve duplicate keys, number literals and escapes.
fn compact_json(text: &str) -> String {
    let mut quoted = false;
    let mut escaped = false;
    text.chars()
        .filter(|&c| {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = !quoted;
            }
            quoted || !c.is_ascii_whitespace()
        })
        .collect()
}

fn detect(text: &str) -> Vec<Suggestion> {
    use Suggestion::*;
    if super::instant::evaluate_timestamp(text).is_some() {
        return vec![Timestamp];
    }
    if text.starts_with(['{', '[']) && serde_json::from_str::<serde_json::Value>(text).is_ok() {
        return vec![Json, Minify];
    }
    if qrcode::is_safe_http_url(text) {
        return vec![Url];
    }
    if text.len() <= 4096
        && !text.contains(['\n', '\r'])
        && !text.starts_with("\\\\")
        && !text.starts_with("//")
        && (text.starts_with("~/")
            || text.starts_with("file:///")
            || std::path::Path::new(text).is_absolute())
    {
        return vec![Reveal];
    }
    if text
        .lines()
        .any(|line| line.starts_with("# ") || line.starts_with("```"))
    {
        return vec![Markdown];
    }
    if (text.contains(": ") || text.starts_with("- ") || text.contains(":\n"))
        && matches!(
            serde_yaml_ng::from_str::<serde_yaml_ng::Value>(text),
            Ok(serde_yaml_ng::Value::Mapping(_) | serde_yaml_ng::Value::Sequence(_))
        )
    {
        return vec![Yaml];
    }
    if engine::detect_mode(text).1 == CodecDirection::Decode {
        return vec![Codec];
    }
    if text.len() <= crate::plugin::translate::MAX_TRANSLATION_BYTES
        && text.chars().filter(|c| c.is_alphabetic()).take(5).count() >= 5
        && (text.contains(char::is_whitespace)
            || text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)))
    {
        return vec![Translate];
    }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;
    use Suggestion::*;

    #[test]
    fn minify_preserves_literals() {
        assert_eq!(
            compact_json(r#"{ "n": 12345678901234567890123, "n": "a \" b \\" }"#),
            r#"{"n":12345678901234567890123,"n":"a \" b \\"}"#
        );
    }

    #[test]
    fn classify_without_opening_or_sending_anything() {
        for (text, kind) in [
            ("1760000000", Timestamp),
            ("1760000000123", Timestamp),
            ("https://example.org/?a=1", Url),
            ("~/Downloads/test.pdf", Reveal),
            ("# Note\n\nHello", Markdown),
            ("foo: bar\nport: 42", Yaml),
            ("SGVsbG8=", Codec),
            ("hello%20there%21", Codec),
            ("Hello world", Translate),
            ("你好，欢迎使用", Translate),
        ] {
            assert_eq!(detect(text), vec![kind], "{text}");
        }
        for text in [
            "",
            "javascript:alert(1)",
            "123",
            "https://user:pass@example.org",
            "//server/share",
        ] {
            assert!(detect(text).is_empty(), "{text}");
        }
    }

    #[test]
    fn never_apply_an_old_suggestion_to_a_new_clipboard() {
        let mut suggestions = Suggestions::default();
        let item = ClipboardItem::new_string("{ \"a\": 1 }".into());
        assert!(suggestions.update(Some(&item)));
        assert!(!suggestions.update(Some(&item)));
        assert_eq!(suggestions.actions, [Json, Minify]);
        let rev = suggestions.revision;
        assert!(
            matches!(suggestions.resolve(Minify, rev), Some(CommandAction::CopyText(text)) if text == r#"{"a":1}"#)
        );
        suggestions.update(Some(&ClipboardItem::new_string("[1]".into())));
        assert!(suggestions.resolve(Minify, rev).is_none());
        suggestions.update(Some(&ClipboardItem::new_string("a".repeat(LIMIT + 1))));
        assert_eq!(suggestions.rows().count(), 0);
    }

    #[test]
    fn suggestions_are_independent_of_hidden_home_shortcuts() {
        let mut launcher = super::super::LauncherPlugin::load(None);
        launcher
            .suggestions
            .update(Some(&ClipboardItem::new_string("[1]".into())));
        let count = |l: &super::super::LauncherPlugin| {
            l.results()
                .iter()
                .filter(|r| r.kind == ResultKind::Suggestion)
                .count()
        };
        assert_eq!(count(&launcher), 2);
        launcher.set_query("abc".into());
        assert_eq!(count(&launcher), 0);
        launcher.clear_query();
        for key in [
            "plugin_clipboard",
            "plugin_json",
            "plugin_yaml",
            "plugin_markdown",
            "plugin_translate",
        ] {
            assert!(launcher.apply_setting(key, "hide"));
        }
        assert!(!launcher.is_plugin_entry_visible(PluginId::Json));
        assert_eq!(count(&launcher), 2);
        for (text, plugin) in [
            ("name: Jump1", PluginId::Yaml),
            ("# Hello", PluginId::Markdown),
            ("Hello world", PluginId::Translate),
        ] {
            assert!(!launcher.is_plugin_entry_visible(plugin));
            launcher
                .suggestions
                .update(Some(&ClipboardItem::new_string(text.into())));
            assert_eq!(count(&launcher), 1);
            let row = launcher
                .results()
                .into_iter()
                .find(|r| r.kind == ResultKind::Suggestion)
                .unwrap();
            let CommandAction::Suggestion(action, revision) = row.action else {
                panic!()
            };
            assert!(
                matches!(launcher.suggestions.resolve(action, revision), Some(CommandAction::OpenPlugin(id)) if id == plugin)
            );
        }
        launcher.apply_setting("suggestions", "hide");
        assert_eq!(count(&launcher), 0);
    }

    #[test]
    fn qr_suggestions_resolve_and_invalidate_on_clipboard_change() {
        let mut suggestions = Suggestions::default();
        let url_png = qrcode::render_test_qr_png("https://jump1.dev/qr", 4, false, false);
        let item = ClipboardItem::new_image(&gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            url_png,
        ));
        assert!(suggestions.update(Some(&item)));
        assert!(!suggestions.update(Some(&item)));
        let job = suggestions.take_qr_job().expect("qr job queued");
        let decoded = qrcode::decode_source(job.source);
        assert!(suggestions.apply_qr_result(job.revision, decoded));
        assert_eq!(suggestions.actions, [QrOpenUrl, QrCopy, Image]);
        assert!(
            matches!(suggestions.resolve(QrOpenUrl, job.revision), Some(CommandAction::Url(url)) if url == "https://jump1.dev/qr")
        );
        assert!(
            matches!(suggestions.resolve(QrCopy, job.revision), Some(CommandAction::CopyText(text)) if text == "https://jump1.dev/qr")
        );

        let text_png = qrcode::render_test_qr_png("plain qr text", 4, false, false);
        let next_item = ClipboardItem::new_image(&gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            text_png,
        ));
        assert!(suggestions.update(Some(&next_item)));
        assert!(suggestions.resolve(QrCopy, job.revision).is_none());
        let next_job = suggestions.take_qr_job().expect("next qr job queued");
        assert!(!suggestions.apply_qr_result(job.revision, vec!["stale".into()]));
        let decoded = qrcode::decode_source(next_job.source);
        assert!(suggestions.apply_qr_result(next_job.revision, decoded));
        assert_eq!(suggestions.actions, [QrCopy, Image]);
        assert!(
            matches!(suggestions.resolve(QrCopy, next_job.revision), Some(CommandAction::CopyText(text)) if text == "plain qr text")
        );
    }
}
