//! Codec & JWT / Hash built-in tool plugin.

pub mod engine;
pub mod view;

use gpui_kit::{App, AppContext as _, Entity, FocusHandle, Window};

use crate::{
    i18n::Locale,
    plugin::{
        PluginEventHandler, PluginId,
        api::{Plugin, PluginKind, PluginManifest},
    },
};

pub struct CodecPlugin {
    page: Entity<view::CodecPage>,
}

impl CodecPlugin {
    pub fn new(
        locale: Locale,
        on_event: PluginEventHandler,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let page = cx.new(|cx| view::CodecPage::new(locale, on_event, window, cx));
        Self { page }
    }

    pub fn page(&self) -> &Entity<view::CodecPage> {
        &self.page
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.page.read(cx).focus_handle(cx)
    }

    pub fn set_locale(&self, locale: Locale, window: &mut Window, cx: &mut App) {
        self.page
            .update(cx, |page, cx| page.set_locale(locale, window, cx));
    }

    pub fn set_source_text(&self, text: String, window: &mut Window, cx: &mut App) {
        self.page
            .update(cx, |page, cx| page.set_source_text(text, window, cx));
    }

    pub fn matches_launcher_query(query: &str) -> bool {
        let query = query.trim().to_ascii_lowercase();
        query.is_empty()
            || [
                "codec",
                "encode",
                "decode",
                "base64",
                "b64",
                "url",
                "jwt",
                "token",
                "hash",
                "md5",
                "sha",
                "sha256",
                "编解码",
                "编码",
                "解码",
                "哈希",
            ]
            .iter()
            .any(|term| term.contains(&query) || query.contains(term))
    }

    pub fn manifest(&self) -> PluginManifest {
        PluginManifest {
            id: PluginId::Codec,
            name: "Codec",
            version: "0.1.0",
            kind: PluginKind::Page,
            permissions: &[],
        }
    }
}

impl Plugin for CodecPlugin {
    fn manifest(&self) -> PluginManifest {
        CodecPlugin::manifest(self)
    }
}
