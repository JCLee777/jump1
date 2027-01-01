//! In-process UI end-to-end tests (方案一).
//!
//! These tests render the production [`Jump1Shell`] in GPUI Kit's headless
//! test window, dispatch real keyboard/mouse input through
//! `gpui_kit::test::TestWindowExt`, and assert shell state plus on-disk
//! results. The shell runs isolated: storage is rooted in a temporary
//! directory and global shortcuts, clipboard polling, app discovery, and
//! update checks are disabled, so tests never touch real user data.
//!
//! Native-only behavior (global hotkey registration, pasting into other
//! apps, Secure Event Input focus) cannot run headless and is intentionally
//! not covered here.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{
    AnyWindowHandle, AppContext as _, Bounds, Entity, TestAppContext, WindowBounds, WindowOptions,
    px, size,
};

use crate::{
    app::Jump1Shell,
    i18n::{I18n, Locale, Message},
    plugin::{
        PluginId,
        clipboard::{ClipboardPlugin, ClipboardSortMode},
        codec::engine::{CodecDirection, CodecMode},
        compare::Comparison,
        launcher::{files::Search as FileSearch, search},
        protocol::{ApplicationEntry, ResultTitle},
        shortcuts::ShortcutPlugin,
        storage::PluginStorage,
        system::ThemeChoice,
        translate::TranslationDirection,
    },
    state::Preferences,
    theme::{AccentColor, PanelSizePreset},
    update::is_newer_version,
};

/// Temporary storage root that cleans itself up.
struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("jump1-e2e-{label}-{}-{unique}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("create temp storage root");
        Self(root)
    }

    fn path(&self) -> PathBuf {
        self.0.clone()
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn app(name: &str, terms: &[&str]) -> ApplicationEntry {
    ApplicationEntry {
        name: name.to_owned(),
        search_terms: terms.iter().map(|term| (*term).to_owned()).collect(),
        path: PathBuf::from(format!("/Applications/{name}.app")),
        icon_path: None,
    }
}

fn seed_apps() -> Vec<ApplicationEntry> {
    vec![
        app("Safari", &["safari"]),
        app("Terminal", &["terminal"]),
        app("微信", &["微信", "weixin", "wx"]),
    ]
}

/// Open the production shell in a headless window with isolated storage.
fn open_shell(cx: &mut TestAppContext, root: PathBuf) -> (AnyWindowHandle, Entity<Jump1Shell>) {
    cx.update(gpui_kit::init);
    let (handle, shell) = cx.update(|cx| {
        cx.set_reduce_motion(true);
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    Default::default(),
                    size(px(760.), px(560.)),
                ))),
                ..Default::default()
            },
            cx,
            move |window, cx| cx.new(|cx| Jump1Shell::new_for_test(root, window, cx)),
        )
        .expect("open headless Jump1 window")
    });
    cx.update(|cx| {
        shell.update(cx, |shell, cx| {
            shell.seed_apps(seed_apps());
            cx.notify();
        });
    });
    (handle, shell)
}

fn shell_state<T>(
    cx: &mut TestAppContext,
    shell: &Entity<Jump1Shell>,
    read: impl FnOnce(&Jump1Shell) -> T,
) -> T {
    cx.update(|cx| read(shell.read(cx)))
}

/// Search in the launcher and press Enter on the first result, in separate
/// event-loop turns so the input subscription dispatches between them.
fn open_plugin(cx: &mut TestAppContext, handle: AnyWindowHandle, query: &str) {
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("launcher-search-input", cx);
        window.input(query, cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();
}

fn seed_plugin_file(root: &std::path::Path, plugin: &str, name: &str, contents: &str) {
    let dir = root.join("plugins").join(plugin);
    std::fs::create_dir_all(&dir).expect("create plugin storage dir");
    std::fs::write(dir.join(name), contents).expect("seed plugin file");
}

#[gpui_kit::test]
fn search_select_and_escape(cx: &mut TestAppContext) {
    let root = TempRoot::new("search");
    let (handle, shell) = open_shell(cx, root.path());

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("launcher-search-input").visible());
        window.click("launcher-search-input", cx);
        window.input("saf", cx);
        window.render_frame(cx);
        assert!(window.find("launcher-result-0").visible());
    })
    .unwrap();

    assert_eq!(
        shell_state(cx, &shell, |shell| shell.launcher_query().to_owned()),
        "saf"
    );
    assert!(shell_state(cx, &shell, |shell| shell.result_count()) >= 2);
    assert_eq!(shell_state(cx, &shell, |shell| shell.selected_index()), 0);

    cx.update_window(handle, |_, window, cx| {
        window.press("down", cx);
    })
    .unwrap();
    assert_eq!(shell_state(cx, &shell, |shell| shell.selected_index()), 1);

    cx.update_window(handle, |_, window, cx| {
        window.press("up", cx);
        window.press("escape", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(shell_state(cx, &shell, |shell| shell.selected_index()), 0);
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.launcher_query().to_owned()),
        ""
    );
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Launcher
    );
}

#[gpui_kit::test]
fn plugin_switch_and_back(cx: &mut TestAppContext) {
    let root = TempRoot::new("plugin");
    let (handle, shell) = open_shell(cx, root.path());

    // Keyboard path: search "json", Enter opens the JSON plugin, Esc returns.
    // Input and the following key press run in separate update_window turns
    // so the input-change subscription is dispatched between them, matching
    // real event-loop turns.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("launcher-search-input", cx);
        window.input("json", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Json
    );

    cx.update_window(handle, |_, window, cx| {
        window.press("escape", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Launcher
    );

    // Mouse path: search "codec", click the first result row, Esc returns.
    cx.update_window(handle, |_, window, cx| {
        window.click("launcher-search-input", cx);
        window.input("codec", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.click("launcher-result-0", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Codec
    );

    cx.update_window(handle, |_, window, cx| {
        window.press("escape", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Launcher
    );
}

#[gpui_kit::test]
fn settings_change_persists_to_isolated_storage(cx: &mut TestAppContext) {
    let root = TempRoot::new("settings");
    let (handle, shell) = open_shell(cx, root.path());

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("launcher-search-input", cx);
        window.input("settings", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.press("enter", cx);
        window.render_frame(cx);
        assert!(window.find("accent-color-purple").visible());
        window.click("accent-color-purple", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Settings
    );

    let preferences_path = root.path().join("preferences.conf");
    let contents = std::fs::read_to_string(&preferences_path)
        .expect("settings change writes preferences.conf in isolated root");
    assert!(
        contents.contains("accent_color=purple"),
        "preferences.conf should record the accent change, got: {contents}"
    );
    assert_eq!(
        Preferences::load_from(&preferences_path).accent_color,
        AccentColor::Purple
    );
}

/// Flow-level complement: pinyin / initials matching over seeded apps.
#[test]
fn pinyin_search_matches_chinese_app() {
    let apps = seed_apps();
    for query in ["wx", "weixin", "微信"] {
        let results = search(query, &apps);
        assert!(
            matches!(
                results.first().map(|result| &result.title),
                Some(ResultTitle::Application(name)) if name == "微信"
            ),
            "query {query:?} should rank 微信 first"
        );
    }
}

/// Flow-level complement: clipboard history persists and reloads from
/// isolated plugin storage, with duplicate capture de-duplicated.
#[test]
fn clipboard_history_persistence_roundtrip() {
    let root = TempRoot::new("clipboard");
    let storage = || Some(PluginStorage::for_test(root.path().join("clipboard")));

    let mut plugin = ClipboardPlugin::load(storage());
    assert!(plugin.capture_for_test(gpui_kit::ClipboardItem::new_string(
        "jump1 e2e clipboard".into()
    )));
    // Capturing the same content again is a no-op, not a duplicate entry.
    assert!(
        !plugin.capture_for_test(gpui_kit::ClipboardItem::new_string(
            "jump1 e2e clipboard".into()
        ))
    );
    drop(plugin);

    let reloaded = ClipboardPlugin::load(storage());
    let entries = reloaded.current_entries();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].content.searchable_text(), "jump1 e2e clipboard");
}

#[gpui_kit::test]
fn json_plugin_sort_and_invalid_input(cx: &mut TestAppContext) {
    let root = TempRoot::new("json");
    seed_plugin_file(&root.path(), "json", "draft.json", "{\"b\":1,\"a\":2}");
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "json");
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Json
    );
    let page = shell_state(cx, &shell, |shell| {
        shell
            .plugins()
            .json()
            .expect("json plugin loaded")
            .page()
            .clone()
    });
    assert!(cx.update(|cx| page.read(cx).is_valid()));

    cx.update_window(handle, |_, window, cx| {
        window.click("json-sort", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let sorted = cx.update(|cx| page.read(cx).text().to_owned());
    assert!(
        sorted.find("\"a\"") < sorted.find("\"b\""),
        "sort keys should order a before b, got: {sorted}"
    );
    assert!(cx.update(|cx| page.read(cx).is_valid()));

    cx.update_window(handle, |_, window, cx| {
        window.click("json-clear", cx);
        window.render_frame(cx);
        window.click("json-editor", cx);
        window.input("not json", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    // Validation is debounced by 180ms on the background executor.
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(250));
    cx.run_until_parked();
    assert!(
        cx.update(|cx| page.read(cx).is_invalid()),
        "invalid JSON should surface validation error state"
    );
}

#[gpui_kit::test]
fn json_compare_formatting_only_difference(cx: &mut TestAppContext) {
    let root = TempRoot::new("json-compare");
    seed_plugin_file(&root.path(), "json", "draft.json", "{\"a\":1,\"b\":2}");
    seed_plugin_file(
        &root.path(),
        "json",
        "compare.json",
        "{\n  \"b\": 2,\n  \"a\": 1\n}",
    );
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "json");
    let page = shell_state(cx, &shell, |shell| {
        shell
            .plugins()
            .json()
            .expect("json plugin loaded")
            .page()
            .clone()
    });
    cx.update_window(handle, |_, window, cx| {
        window.click("json-compare", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        cx.update(|cx| page.read(cx).comparison()),
        Comparison::FormattingDifferent,
        "same structure with different formatting/key order should be flagged as formatting-only"
    );
}

#[gpui_kit::test]
fn yaml_plugin_sort_keys(cx: &mut TestAppContext) {
    let root = TempRoot::new("yaml");
    seed_plugin_file(&root.path(), "yaml", "draft.yaml", "b: 1\na: 2\n");
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "yaml");
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Yaml
    );
    let page = shell_state(cx, &shell, |shell| {
        shell
            .plugins()
            .yaml()
            .expect("yaml plugin loaded")
            .page()
            .clone()
    });
    assert!(cx.update(|cx| page.read(cx).is_valid()));
    cx.update_window(handle, |_, window, cx| {
        window.click("yaml-sort", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let sorted = cx.update(|cx| page.read(cx).text().to_owned());
    assert!(
        sorted.find("a:") < sorted.find("b:"),
        "yaml sort keys should order a before b, got: {sorted}"
    );
    assert!(cx.update(|cx| page.read(cx).is_valid()));
}

#[gpui_kit::test]
fn codec_plugin_base64_roundtrip_via_swap(cx: &mut TestAppContext) {
    let root = TempRoot::new("codec");
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "codec");
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Codec
    );
    let page = shell_state(cx, &shell, |shell| {
        shell
            .plugins()
            .codec()
            .expect("codec plugin loaded")
            .page()
            .clone()
    });

    // Type plain text; default mode is Base64 encode.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.input("jump1", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        cx.update(|cx| page.read(cx).mode_direction()),
        (CodecMode::Base64, CodecDirection::Encode)
    );
    assert_eq!(cx.update(|cx| page.read(cx).output_text(cx)), "anVtcDE=");

    // Swap: encoded text becomes the source and direction flips to decode,
    // so the output is the original text again.
    cx.update_window(handle, |_, window, cx| {
        window.click("codec-swap", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        cx.update(|cx| page.read(cx).mode_direction()),
        (CodecMode::Base64, CodecDirection::Decode)
    );
    assert_eq!(cx.update(|cx| page.read(cx).source_text(cx)), "anVtcDE=");
    assert_eq!(cx.update(|cx| page.read(cx).output_text(cx)), "jump1");
}

#[gpui_kit::test]
fn clipboard_page_filter_and_sort_toggle(cx: &mut TestAppContext) {
    let root = TempRoot::new("clipboard-ui");
    {
        let storage = PluginStorage::for_test(root.path().join("plugins").join("clipboard"));
        let mut plugin = ClipboardPlugin::load(Some(storage));
        for text in ["alpha note", "beta note", "alpha again"] {
            assert!(plugin.capture_for_test(gpui_kit::ClipboardItem::new_string(text.into())));
        }
    }
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "clipboard");
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Clipboard
    );
    assert_eq!(
        shell_state(cx, &shell, |shell| shell
            .plugins()
            .clipboard()
            .filtered_len()),
        3
    );
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.plugins().clipboard().sort_mode()),
        ClipboardSortMode::Recent
    );

    // Typing on the clipboard page filters the history.
    cx.update_window(handle, |_, window, cx| {
        window.click("clipboard-search-input", cx);
        window.input("alpha", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell
            .plugins()
            .clipboard()
            .current_entries()
            .len()),
        2,
        "filter should keep only the two alpha entries"
    );

    // The sort toggle switches between recent and frequent ordering.
    cx.update_window(handle, |_, window, cx| {
        window.click("clipboard-sort-toggle", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.plugins().clipboard().sort_mode()),
        ClipboardSortMode::Frequent
    );
}

#[gpui_kit::test]
fn settings_theme_and_panel_size_persist(cx: &mut TestAppContext) {
    let root = TempRoot::new("settings-theme");
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "settings");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.find("theme-dark").visible());
        window.click("theme-dark", cx);
        window.render_frame(cx);
        window.click("panel-size-large", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Settings
    );
    let preferences = Preferences::load_from(&root.path().join("preferences.conf"));
    assert_eq!(preferences.theme, ThemeChoice::Dark);
    assert_eq!(preferences.panel_size.preset, PanelSizePreset::Large);
}

/// Flow-level: f/d/p prefixed file, folder, and project search over a
/// temporary home directory.
#[test]
fn file_folder_project_prefix_search() {
    let home = TempRoot::new("files");
    let project = home.path().join("jump1-demo");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("Cargo.toml"), "[package]\n").unwrap();
    std::fs::write(home.path().join("需求文档.pdf"), "x").unwrap();
    std::fs::create_dir_all(home.path().join("资料归档")).unwrap();

    let run = |query: &str| {
        let mut search = FileSearch::default();
        let request = search
            .start(query, home.path())
            .unwrap_or_else(|| panic!("query {query:?} should start a file search"));
        request
            .run()
            .expect("search completes")
            .results
            .iter()
            .map(|result| format!("{:?}", result.title))
            .collect::<Vec<_>>()
    };
    let titles = |results: &[String]| results.join(" | ");

    let files = run("f 需求");
    assert!(
        titles(&files).contains("需求文档.pdf"),
        "f prefix should find the pdf, got: {}",
        titles(&files)
    );
    let folders = run("d 资料");
    assert!(
        titles(&folders).contains("资料归档"),
        "d prefix should find the folder, got: {}",
        titles(&folders)
    );
    let projects = run("p jump1");
    assert!(
        titles(&projects).contains("jump1-demo"),
        "p prefix should find the Cargo project, got: {}",
        titles(&projects)
    );
}

/// Flow-level: shortcut bindings persist to isolated storage and reload.
#[test]
fn shortcut_binding_persistence_roundtrip() {
    let root = TempRoot::new("shortcuts");
    let storage = || Some(PluginStorage::for_test(root.path().join("shortcuts")));

    let mut plugin = ShortcutPlugin::load(storage());
    let id = plugin.add_binding();
    assert!(plugin.set_shortcut(id, "cmd+shift+j".into()));
    assert!(plugin.set_query(id, "json".into()));
    assert!(plugin.set_auto_copy(id, true));
    drop(plugin);

    let reloaded = ShortcutPlugin::load(storage());
    let binding = reloaded.binding(id).expect("binding reloads from storage");
    assert_eq!(binding.shortcut, "cmd+shift+j");
    assert_eq!(binding.query, "json");
    assert!(binding.auto_copy);
}

/// Flow-level: translation direction detection and update version comparison
/// are pure logic; no network is involved.
#[test]
fn translate_direction_and_version_compare() {
    assert_eq!(
        TranslationDirection::detect("你好，世界"),
        TranslationDirection::ChineseToEnglish
    );
    assert_eq!(
        TranslationDirection::detect("hello world"),
        TranslationDirection::EnglishToChinese
    );
    assert_eq!(
        TranslationDirection::detect("hello 世界"),
        TranslationDirection::ChineseToEnglish
    );

    assert!(is_newer_version("0.1.43", "0.1.42"));
    assert!(is_newer_version("v0.2.0", "0.1.42"));
    assert!(!is_newer_version("0.1.42", "0.1.42"));
    assert!(!is_newer_version("0.1.41", "0.1.42"));
    assert!(!is_newer_version("not-a-version", "0.1.42"));
}

/// Flow-level: switching locale changes product-facing copy.
#[test]
fn i18n_locale_switch_changes_copy() {
    let mut i18n = I18n::new(Locale::ZhCn);
    assert_eq!(i18n.text(Message::PasteEntry), "粘贴");
    assert_eq!(i18n.open_with("Safari"), "使用 Safari 打开");
    i18n.set_locale(Locale::EnUs);
    assert_eq!(i18n.text(Message::PasteEntry), "Paste");
    assert_eq!(i18n.open_with("Safari"), "Open with Safari");
}

#[gpui_kit::test]
fn markdown_plugin_mode_switch(cx: &mut TestAppContext) {
    let root = TempRoot::new("markdown");
    seed_plugin_file(&root.path(), "markdown", "draft.md", "# Hello\n\nbody");
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "markdown");
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Markdown
    );
    let page = shell_state(cx, &shell, |shell| {
        shell
            .plugins()
            .markdown()
            .expect("markdown plugin loaded")
            .page()
            .clone()
    });
    assert!(cx.update(|cx| page.read(cx).draft().contains("# Hello")));
    cx.update_window(handle, |_, window, cx| {
        window.click("markdown-mode-preview", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert!(cx.update(|cx| page.read(cx).is_preview()));
    cx.update_window(handle, |_, window, cx| {
        window.click("markdown-mode-edit", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert!(cx.update(|cx| page.read(cx).is_edit()));
}

#[gpui_kit::test]
fn codec_plugin_url_mode_roundtrip_via_swap(cx: &mut TestAppContext) {
    let root = TempRoot::new("codec-url");
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "codec");
    let page = shell_state(cx, &shell, |shell| {
        shell
            .plugins()
            .codec()
            .expect("codec plugin loaded")
            .page()
            .clone()
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("codec-mode-url", cx);
        window.render_frame(cx);
        window.input("a b&c=d", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        cx.update(|cx| page.read(cx).mode_direction()),
        (CodecMode::Url, CodecDirection::Encode)
    );
    assert_eq!(
        cx.update(|cx| page.read(cx).output_text(cx)),
        "a%20b%26c%3Dd"
    );
    cx.update_window(handle, |_, window, cx| {
        window.click("codec-swap", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(cx.update(|cx| page.read(cx).output_text(cx)), "a b&c=d");
}

#[gpui_kit::test]
fn settings_language_switch_persists(cx: &mut TestAppContext) {
    let root = TempRoot::new("settings-language");
    let (handle, _shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "settings");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("language-en-us", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let preferences = Preferences::load_from(&root.path().join("preferences.conf"));
    assert_eq!(preferences.locale, Locale::EnUs);
}

#[gpui_kit::test]
fn clipboard_favorite_then_favorites_filter(cx: &mut TestAppContext) {
    let root = TempRoot::new("clipboard-favorite");
    {
        let storage = PluginStorage::for_test(root.path().join("plugins").join("clipboard"));
        let mut plugin = ClipboardPlugin::load(Some(storage));
        for text in ["keep me", "other entry"] {
            assert!(plugin.capture_for_test(gpui_kit::ClipboardItem::new_string(text.into())));
        }
    }
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "clipboard");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("clipboard-favorite-0", cx);
        window.render_frame(cx);
        window.click("clipboard-filter-Favorites", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let visible = shell_state(cx, &shell, |shell| {
        shell
            .plugins()
            .clipboard()
            .current_entries()
            .iter()
            .map(|entry| entry.content.searchable_text())
            .collect::<Vec<_>>()
    });
    assert_eq!(
        visible.len(),
        1,
        "favorites filter keeps one entry: {visible:?}"
    );
}

/// Flow-level: translation preferences (provider/endpoint/model) persist to
/// isolated storage; no network request is made.
#[test]
fn translate_preferences_persistence_roundtrip() {
    use crate::plugin::translate::{
        Provider, TranslationPreferences, load_preferences, save_preferences,
    };
    let root = TempRoot::new("translate-prefs");
    let storage = PluginStorage::for_test(root.path().join("translate"));
    let preferences = TranslationPreferences {
        provider: Provider::DeepSeek,
        endpoint: "https://example.invalid/v1".into(),
        model: "test-model".into(),
        api_keys: Default::default(),
    };
    assert!(save_preferences(Some(&storage), &preferences));
    let loaded = load_preferences(Some(&storage));
    assert_eq!(loaded.provider, Provider::DeepSeek);
    assert_eq!(loaded.endpoint, "https://example.invalid/v1");
    assert_eq!(loaded.model, "test-model");
}

/// Flow-level: bilingual release notes resolve per locale with fallback.
#[test]
fn release_notes_locale_resolution() {
    use crate::update::ReleaseNotes;
    let notes = ReleaseNotes::from_markdown_for_test(
        "### 简体中文\n\n- 修复焦点\n\n### English\n\n- Fix focus\n",
    );
    assert_eq!(notes.for_locale(Locale::ZhCn), "- 修复焦点");
    assert_eq!(notes.for_locale(Locale::EnUs), "- Fix focus");
    let plain = ReleaseNotes::from_markdown_for_test("plain notes");
    assert_eq!(plain.for_locale(Locale::ZhCn), "plain notes");
    assert_eq!(plain.for_locale(Locale::EnUs), "plain notes");
}

/// Flow-level: web search engines persist and match by prefix.
#[test]
fn web_search_engines_persistence_and_match() {
    use crate::plugin::launcher::web_search::{load_engines, match_web_search, save_engines};
    let root = TempRoot::new("web-search");
    let storage = PluginStorage::for_test(root.path().join("launcher"));
    let engines = load_engines(Some(&storage));
    assert!(!engines.is_empty(), "default engines exist");
    save_engines(Some(&storage), &engines);
    let reloaded = load_engines(Some(&storage));
    assert_eq!(reloaded.len(), engines.len());
    let first = &reloaded[0];
    let query = format!("{} rust gpui", first.prefix);
    let _result = match_web_search(&query, &reloaded).expect("prefix matches an engine");
    assert!(first.build_url("rust gpui").contains("rust"));
}

#[gpui_kit::test]
async fn home_suggestions_decode_qr_image_and_copy(cx: &mut TestAppContext) {
    use crate::plugin::protocol::Suggestion;

    let root = TempRoot::new("home-qr-suggestion");
    let (handle, shell) = open_shell(cx, root.path());
    let png = crate::qrcode::render_test_qr_png("https://jump1.dev/welcome", 4, false, false);
    let item = gpui_kit::ClipboardItem::new_image(&gpui_kit::Image::from_bytes(
        gpui_kit::ImageFormat::Png,
        png,
    ));
    cx.update(|cx| {
        cx.write_to_clipboard(item.clone());
        shell.update(cx, |shell, cx| {
            assert!(shell.refresh_suggestions_for_test(Some(&item), cx));
        });
    });
    cx.background_executor.run_until_parked();

    let rows = shell_state(cx, &shell, |shell| shell.plugins().results());
    let qr_open = rows
        .iter()
        .find(|r| matches!(r.title, ResultTitle::Suggestion(Suggestion::QrOpenUrl)))
        .expect("expected QrOpenUrl suggestion");
    assert!(
        matches!(
            &qr_open.detail,
            crate::plugin::protocol::ResultDetail::Literal(text) if text == "https://jump1.dev/welcome"
        ),
        "expected decoded QR preview in QrOpenUrl detail: {:?}",
        qr_open.detail
    );
    let qr_copy = rows
        .iter()
        .find(|r| matches!(r.title, ResultTitle::Suggestion(Suggestion::QrCopy)))
        .expect("expected QrCopy suggestion");
    assert!(
        matches!(
            &qr_copy.detail,
            crate::plugin::protocol::ResultDetail::Literal(text) if text == "https://jump1.dev/welcome"
        ),
        "expected decoded QR preview in QrCopy detail: {:?}",
        qr_copy.detail
    );

    // Move to QrCopy (second suggestion row) and press Enter to copy decoded text.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("down", cx);
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();
    let copied = cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("https://jump1.dev/welcome"));
}

#[gpui_kit::test]
async fn clipboard_menu_scans_qr_image_and_copies_text(cx: &mut TestAppContext) {
    let root = TempRoot::new("clipboard-qr-scan");
    {
        let storage = PluginStorage::for_test(root.path().join("plugins").join("clipboard"));
        let mut plugin = ClipboardPlugin::load(Some(storage));
        let png = crate::qrcode::render_test_qr_png("jump1-qr-clipboard", 4, false, false);
        let item = gpui_kit::ClipboardItem::new_image(&gpui_kit::Image::from_bytes(
            gpui_kit::ImageFormat::Png,
            png,
        ));
        assert!(plugin.capture_for_test(item));
    }
    let (handle, shell) = open_shell(cx, root.path());
    open_plugin(cx, handle, "clipboard");

    // Open Ctrl/Cmd+K menu on the QR image entry, move to ScanQr (4th item), and run it.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.press("ctrl-k", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.press("down", cx);
        window.press("down", cx);
        window.press("down", cx);
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.background_executor.run_until_parked();

    let copied = cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("jump1-qr-clipboard"));
    let (status, locale) = shell_state(cx, &shell, |shell| {
        (
            shell.status_text().map(str::to_owned),
            shell.plugins().system().locale(),
        )
    });
    let expected_status = I18n::new(locale).text(Message::QrCopied);
    assert_eq!(status.as_deref(), Some(expected_status));
}

#[gpui_kit::test]
fn selection_wraps_around_at_list_boundaries(cx: &mut TestAppContext) {
    let root = TempRoot::new("wrap-selection");
    let (handle, shell) = open_shell(cx, root.path());

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    let count = shell_state(cx, &shell, |shell| shell.result_count());
    assert!(count >= 2);
    assert_eq!(shell_state(cx, &shell, |shell| shell.selected_index()), 0);

    // Pressing Up at index 0 wraps to the last item.
    cx.update_window(handle, |_, window, cx| {
        window.press("up", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.selected_index()),
        count - 1
    );

    // Pressing Down at the last item wraps back to index 0.
    cx.update_window(handle, |_, window, cx| {
        window.press("down", cx);
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(shell_state(cx, &shell, |shell| shell.selected_index()), 0);
}

#[gpui_kit::test]
fn in_app_clipboard_picker_inserts_into_focused_input(cx: &mut TestAppContext) {
    let root = TempRoot::new("in-app-clipboard-picker");
    {
        let storage = PluginStorage::for_test(root.path().join("plugins").join("clipboard"));
        let mut plugin = ClipboardPlugin::load(Some(storage));
        assert!(plugin.capture_for_test(gpui_kit::ClipboardItem::new_string(
            "alpha-history-item".into()
        )));
        assert!(plugin.capture_for_test(gpui_kit::ClipboardItem::new_string(
            "beta-history-item".into()
        )));
    }
    let (handle, shell) = open_shell(cx, root.path());

    // Focus the launcher search input, type a prefix, then press Cmd/Ctrl+V to open the picker.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("launcher-search-input", cx);
        window.input("find ", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.press("ctrl-v", cx);
        window.render_frame(cx);
        assert!(window.find("clipboard-picker-input").visible());
        assert!(window.find("launcher-search-input").visible());
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.input("alpha", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.press("enter", cx);
        window.render_frame(cx);
    })
    .unwrap();
    // Flush the deferred in-app Paste action and InputEvent::Change subscription.
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    let copied = cx.update(|cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("alpha-history-item"));

    assert_eq!(
        shell_state(cx, &shell, |shell| shell.active_plugin()),
        PluginId::Launcher
    );
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.launcher_query().to_owned()),
        "find alpha-history-item"
    );

    // Pressing Ctrl/Cmd+V twice quickly inserts the top (most recent) history item.
    cx.update_window(handle, |_, window, cx| {
        window.input(" ", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.press("ctrl-v", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.press("ctrl-v", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    assert_eq!(
        shell_state(cx, &shell, |shell| shell.launcher_query().to_owned()),
        "find alpha-history-item beta-history-item"
    );
}
