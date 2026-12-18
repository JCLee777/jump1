//! Shared protocol between plugins and the application host.

use std::path::PathBuf;

use super::PluginId;
use crate::{
    i18n::Locale,
    plugin::system::ThemeChoice,
    theme::{AccentColor, PanelSize},
};

#[derive(Clone, Debug)]
pub struct ApplicationEntry {
    pub name: String,
    pub search_terms: Vec<String>,
    pub path: PathBuf,
    pub icon_path: Option<PathBuf>,
}

#[derive(Clone)]
pub enum CommandAction {
    Application(ApplicationEntry),
    OpenPlugin(PluginId),
    Path(PathBuf),
    Project(PathBuf),
    GitWorkspace(PathBuf),
    OpenWith {
        path: PathBuf,
        tool: String,
        project: bool,
    },
    ToggleProject(PathBuf),
    BrowseGit(GitList),
    ClipboardAction(ClipboardAction),
    RevealPath(PathBuf),
    Url(String),
    CopyText(String),
    Suggestion(Suggestion, u64),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GitList {
    Changes,
    Branches,
    Commits,
    Worktrees,
    Stashes,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ClipboardAction {
    Paste,
    Plain,
    Favorite,
    Preview,
    Import(PluginId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Suggestion {
    Json,
    Minify,
    Yaml,
    Markdown,
    Translate,
    Codec,
    Timestamp,
    Url,
    Reveal,
    Image,
}

#[derive(Clone)]
pub struct SearchResult {
    pub title: ResultTitle,
    pub detail: ResultDetail,
    pub kind: ResultKind,
    pub icon_path: Option<PathBuf>,
    pub action: CommandAction,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResultKind {
    Application,
    RecentApplication,
    Suggestion,
    File,
    Folder,
    Project,
    Git,
    Instant,
    Path,
    Plugin,
    QuickAction,
    Web,
}

#[derive(Clone, Debug)]
pub enum ResultTitle {
    Suggestion(Suggestion),
    Menu(String),
    Application(String),
    Instant(String),
    ClipboardPlugin,
    JsonPlugin,
    YamlPlugin,
    MarkdownPlugin,
    TranslatePlugin,
    CodecPlugin,
    SettingsPlugin,
    OpenHome,
    OpenDownloads,
    OpenDocuments,
    OpenPath(String),
    RevealPath(String),
    OpenUrl,
    SearchWeb(String),
    SearchCustomWeb { engine: String, query: String },
}

#[derive(Clone, Debug)]
pub enum ResultDetail {
    Suggestion,
    ClipboardPlugin,
    JsonPlugin,
    YamlPlugin,
    MarkdownPlugin,
    TranslatePlugin,
    CodecPlugin,
    SettingsPlugin,
    Literal(String),
}

pub enum HostEffect {
    ApplyTheme(ThemeChoice),
    ApplyAccentColor(AccentColor),
    ApplyLocale(Locale),
    ResizePanel(PanelSize),
    LaunchAtLogin(Result<bool, String>),
}
