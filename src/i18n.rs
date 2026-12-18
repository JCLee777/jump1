//! Small, typed localization boundary for product-facing text.

use crate::plugin::{
    clipboard::ClipboardFormat,
    protocol::{ResultDetail, ResultKind, ResultTitle, Suggestion},
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Locale {
    ZhCn,
    EnUs,
}

impl Locale {
    pub fn from_environment() -> Self {
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .find_map(|name| std::env::var(name).ok())
            .map(|value| {
                if value.to_ascii_lowercase().starts_with("zh") {
                    Self::ZhCn
                } else {
                    Self::EnUs
                }
            })
            .unwrap_or(Self::ZhCn)
    }
}

#[derive(Clone)]
pub struct I18n {
    locale: Locale,
}

impl I18n {
    pub fn new(locale: Locale) -> Self {
        Self { locale }
    }

    pub fn set_locale(&mut self, locale: Locale) {
        self.locale = locale;
    }

    pub fn locale(&self) -> Locale {
        self.locale
    }

    pub fn open_with(&self, tool: &str) -> String {
        match self.locale {
            Locale::ZhCn => format!("使用 {tool} 打开"),
            Locale::EnUs => format!("Open with {tool}"),
        }
    }

    pub fn git_summary(&self, git: &crate::plugin::launcher::projects::GitInfo) -> String {
        let state = match (self.locale, git.changed) {
            (Locale::ZhCn, 0) => "工作区干净".into(),
            (Locale::EnUs, 0) => "Clean".into(),
            (Locale::ZhCn, n) => format!("{n} 项变更"),
            (Locale::EnUs, n) => format!("{n} changes"),
        };
        format!(
            "⎇ {}  ↑{} ↓{}  ·  {state}",
            git.branch, git.ahead, git.behind
        )
    }

    pub fn git_list(&self, list: crate::plugin::protocol::GitList) -> &'static str {
        use crate::plugin::protocol::GitList::*;
        match (self.locale, list) {
            (Locale::ZhCn, Changes) => "Git 工作区变更",
            (Locale::ZhCn, Branches) => "Git 本地分支",
            (Locale::ZhCn, Commits) => "Git 最近提交",
            (Locale::ZhCn, Worktrees) => "Git 工作树 · Worktrees",
            (Locale::ZhCn, Stashes) => "Git 储藏 · Stash",
            (Locale::EnUs, Changes) => "Git changes",
            (Locale::EnUs, Branches) => "Git local branches",
            (Locale::EnUs, Commits) => "Git recent commits",
            (Locale::EnUs, Worktrees) => "Git worktrees",
            (Locale::EnUs, Stashes) => "Git stashes",
        }
    }

    pub fn git_list_short(&self, list: crate::plugin::protocol::GitList) -> &'static str {
        use crate::plugin::protocol::GitList::*;
        match (self.locale, list) {
            (Locale::ZhCn, Changes) => "变更",
            (Locale::ZhCn, Branches) => "分支",
            (Locale::ZhCn, Commits) => "提交",
            (Locale::ZhCn, Worktrees) => "工作树",
            (Locale::ZhCn, Stashes) => "Stash",
            (Locale::EnUs, Changes) => "Changes",
            (Locale::EnUs, Branches) => "Branches",
            (Locale::EnUs, Commits) => "Commits",
            (Locale::EnUs, Worktrees) => "Worktrees",
            (Locale::EnUs, Stashes) => "Stashes",
        }
    }

    pub fn text(&self, message: Message) -> &'static str {
        match (self.locale, message) {
            (Locale::ZhCn, Message::GitOlder) => "加载更早的提交",
            (Locale::EnUs, Message::GitOlder) => "Load older commits",
            (Locale::ZhCn, Message::GitWorkspace) => "Git 工作区与提交",
            (Locale::EnUs, Message::GitWorkspace) => "Git workspace and commits",
            (Locale::ZhCn, Message::GitInvalidName) => "无法解析文件名，已停止操作",
            (Locale::EnUs, Message::GitInvalidName) => "Unsupported filename encoding",
            (Locale::ZhCn, Message::GitNeedMessage) => "填写本地提交说明…",
            (Locale::EnUs, Message::GitNeedMessage) => "Enter a local commit message…",
            (Locale::ZhCn, Message::GitBlocked) => {
                "只读 · 请先处理冲突、进行中的 Git 操作或分离的 HEAD"
            }
            (Locale::EnUs, Message::GitBlocked) => {
                "Read only · Resolve conflicts, unfinished operations or detached HEAD first"
            }
            (Locale::ZhCn, Message::GitStale) => "仓库已变化，请刷新后重新审核",
            (Locale::EnUs, Message::GitStale) => "Repository changed. Refresh and review again.",
            (Locale::ZhCn, Message::GitNeedStage) => "没有可提交的暂存内容",
            (Locale::EnUs, Message::GitNeedStage) => "Nothing staged for commit",
            (Locale::ZhCn, Message::GitFilter) => "筛选文件或提交…",
            (Locale::EnUs, Message::GitFilter) => "Filter files or commits…",
            (Locale::ZhCn, Message::GitCommitted) => "已提交到本地",
            (Locale::EnUs, Message::GitCommitted) => "Committed locally",
            (Locale::ZhCn, Message::GitConfirmTitle) => "确认提交到本地分支",
            (Locale::EnUs, Message::GitConfirmTitle) => "Review local commit on",
            (Locale::ZhCn, Message::GitAllStaged) => {
                "将提交以下全部暂存文件，包括在其他工具中暂存的改动。Git 钩子会照常运行。"
            }
            (Locale::EnUs, Message::GitAllStaged) => {
                "All staged files below will be committed, including changes staged elsewhere. Git hooks run normally."
            }
            (Locale::ZhCn, Message::GitCancel) => "返回修改",
            (Locale::EnUs, Message::GitCancel) => "Back to editing",
            (Locale::ZhCn, Message::GitConfirm) => "确认本地提交",
            (Locale::EnUs, Message::GitConfirm) => "Confirm local commit",
            (Locale::ZhCn, Message::GitDiscardPrompt) => {
                "关闭窗口会丢失提交说明。已暂存的文件将保留。"
            }
            (Locale::EnUs, Message::GitDiscardPrompt) => {
                "Closing discards the commit message. Staged files will be kept."
            }
            (Locale::ZhCn, Message::GitDiscard) => "放弃说明并关闭",
            (Locale::EnUs, Message::GitDiscard) => "Discard message and close",
            (Locale::ZhCn, Message::GitFiles) => "变更",
            (Locale::EnUs, Message::GitFiles) => "Changes",
            (Locale::ZhCn, Message::GitHistory) => "提交历史",
            (Locale::EnUs, Message::GitHistory) => "History",
            (Locale::ZhCn, Message::GitRefresh) => "刷新",
            (Locale::EnUs, Message::GitRefresh) => "Refresh",
            (Locale::ZhCn, Message::GitStaged) => "已暂存",
            (Locale::EnUs, Message::GitStaged) => "Staged",
            (Locale::ZhCn, Message::GitUnstaged) => "未暂存",
            (Locale::EnUs, Message::GitUnstaged) => "Unstaged",
            (Locale::ZhCn, Message::GitStage) => "暂存此文件",
            (Locale::EnUs, Message::GitStage) => "Stage file",
            (Locale::ZhCn, Message::GitUnstage) => "取消暂存",
            (Locale::EnUs, Message::GitUnstage) => "Unstage",
            (Locale::ZhCn, Message::GitReview) => "审核提交",
            (Locale::EnUs, Message::GitReview) => "Review commit",
            (Locale::ZhCn, Message::GitCopyHash) => "复制哈希",
            (Locale::EnUs, Message::GitCopyHash) => "Copy hash",
            (Locale::ZhCn, Message::GitTruncated) => "预览已截断，请在编辑器中查看完整差异",
            (Locale::EnUs, Message::GitTruncated) => {
                "Preview truncated. Open your editor for the full diff."
            }
            (Locale::ZhCn, Message::GitCopyRemote) => "Git 复制远程仓库网页地址",
            (Locale::EnUs, Message::GitCopyRemote) => "Git copy repository web URL",
            (Locale::ZhCn, Message::GitLoading) => "正在读取本地 Git 仓库…",
            (Locale::EnUs, Message::GitLoading) => "Reading local Git repository…",
            (Locale::ZhCn, Message::GitFailed) => "无法读取 Git 数据，请检查仓库状态或 Git 版本",
            (Locale::EnUs, Message::GitFailed) => {
                "Cannot load Git data. Check repository status or Git version."
            }
            (Locale::ZhCn, Message::GitMissing) => "找不到 Git 或项目目录",
            (Locale::EnUs, Message::GitMissing) => "Git or project directory not found",
            (Locale::ZhCn, Message::GitNotRepo) => "此项目目录没有 Git 仓库",
            (Locale::EnUs, Message::GitNotRepo) => "No Git repository in this project directory",
            (Locale::ZhCn, Message::GitClean) => "工作区干净",
            (Locale::EnUs, Message::GitClean) => "Working tree clean",
            (Locale::ZhCn, Message::GitNoStash) => "暂无储藏记录",
            (Locale::EnUs, Message::GitNoStash) => "No stashes",
            (Locale::ZhCn, Message::GitEmpty) => "暂无记录",
            (Locale::EnUs, Message::GitEmpty) => "No entries yet",
            (Locale::ZhCn, Message::GitBranchHint) => "↵ 复制分支名 · Esc 返回",
            (Locale::EnUs, Message::GitBranchHint) => "↵ Copy branch name · Esc Back",
            (Locale::ZhCn, Message::GitHashHint) => "↵ 复制完整哈希 · Esc 返回",
            (Locale::EnUs, Message::GitHashHint) => "↵ Copy full hash · Esc Back",
            (Locale::ZhCn, Message::GitChangesHint) => "左列暂存 · 右列未暂存 · ↵ 定位 · Esc 返回",
            (Locale::EnUs, Message::GitChangesHint) => "Index / Worktree · ↵ Reveal · Esc Back",
            (Locale::ZhCn, Message::GitWorktreeHint) => "↵ 打开工作树 · Esc 返回",
            (Locale::EnUs, Message::GitWorktreeHint) => "↵ Open worktree · Esc Back",
            (Locale::ZhCn, Message::PasteEntry) => "粘贴",
            (Locale::EnUs, Message::PasteEntry) => "Paste",
            (Locale::ZhCn, Message::PlainEntry) => "粘贴为纯文本",
            (Locale::EnUs, Message::PlainEntry) => "Paste as plain text",
            (Locale::ZhCn, Message::FavoriteEntry) => "收藏或取消收藏",
            (Locale::EnUs, Message::FavoriteEntry) => "Toggle favorite",
            (Locale::ZhCn, Message::PreviewEntry) => "显示或关闭预览",
            (Locale::EnUs, Message::PreviewEntry) => "Toggle preview",
            (Locale::ZhCn, Message::ProjectEditor) => "默认项目打开方式",
            (Locale::EnUs, Message::ProjectEditor) => "Default project editor",
            (Locale::ZhCn, Message::ProjectEditorHelp) => {
                "选中项目按回车打开，按 ⌘K 或 Ctrl+K 查看其他操作。"
            }
            (Locale::EnUs, Message::ProjectEditorHelp) => {
                "Enter opens projects. Press ⌘K or Ctrl+K for more actions."
            }
            (Locale::ZhCn, Message::FileManager) => "在文件管理器中显示",
            (Locale::EnUs, Message::FileManager) => "Show in file manager",
            (Locale::ZhCn, Message::Terminal) => "在终端中打开",
            (Locale::EnUs, Message::Terminal) => "Open in terminal",
            (Locale::ZhCn, Message::RemoteRepo) => "打开远程仓库",
            (Locale::EnUs, Message::RemoteRepo) => "Open remote repository",
            (Locale::ZhCn, Message::StarProject) => "收藏项目",
            (Locale::EnUs, Message::StarProject) => "Favorite project",
            (Locale::ZhCn, Message::UnstarProject) => "取消收藏项目",
            (Locale::EnUs, Message::UnstarProject) => "Remove from favorites",
            (Locale::ZhCn, Message::CopyName) => "复制名称",
            (Locale::EnUs, Message::CopyName) => "Copy name",
            (Locale::ZhCn, Message::CopyPath) => "复制完整路径",
            (Locale::EnUs, Message::CopyPath) => "Copy path",
            (Locale::ZhCn, Message::CopyLink) => "复制链接",
            (Locale::EnUs, Message::CopyLink) => "Copy link",
            (Locale::ZhCn, Message::RunDefault) => "执行默认操作",
            (Locale::EnUs, Message::RunDefault) => "Run default action",
            (Locale::ZhCn, Message::SearchActions) => "搜索操作…",
            (Locale::EnUs, Message::SearchActions) => "Search actions…",
            (Locale::ZhCn, Message::ActionHint) => "↑ ↓ 选择 · ↵ 执行 · Esc 返回",
            (Locale::EnUs, Message::ActionHint) => "↑ ↓ Select · ↵ Run · Esc Back",
            (Locale::ZhCn, Message::SaveProjectError) => "无法保存项目设置",
            (Locale::EnUs, Message::SaveProjectError) => "Could not save project preferences",
            (Locale::ZhCn, Message::SearchPlaceholder) => {
                "搜索应用、路径或网页…   f 文件 · d 文件夹 · p 项目 · git 仓库"
            }
            (Locale::ZhCn, Message::EmptyResults) => "没有匹配的项目",
            (Locale::ZhCn, Message::OpenSuccess) => "已交给系统打开",
            (Locale::ZhCn, Message::KeyboardHint) => {
                "↑ ↓ 选择 · ↵ 打开 · ⌘K / Ctrl+K 操作 · Esc 返回"
            }
            (Locale::ZhCn, Message::ClipboardName) => "剪切板",
            (Locale::ZhCn, Message::ClipboardDescription) => {
                "搜索文本、图片和文件，直接粘贴到原位置"
            }
            (Locale::ZhCn, Message::ClipboardSearchPlaceholder) => "搜索剪切板历史…",
            (Locale::ZhCn, Message::ClipboardEmpty) => "复制文本、图片或文件后会显示在这里",
            (Locale::ZhCn, Message::ClipboardCopied) => "已复制到剪切板",
            (Locale::ZhCn, Message::ClipboardKeyboardHint) => {
                "→ 预览 · ↵ 粘贴 · ⌘K / Ctrl+K 操作 · Ctrl+D 固定 · Tab 切换列表 · Esc 返回"
            }
            (Locale::ZhCn, Message::ClipboardPreviewKeyboardHint) => {
                "↑ ↓ 切换   ·   ← / Esc 关闭预览   ·   ↵ 粘贴   ·   Ctrl+D 固定"
            }
            (Locale::ZhCn, Message::ClipboardPreviewMoreFiles) => "其余文件未显示",
            (Locale::ZhCn, Message::ClipboardSortRecent) => "按时间",
            (Locale::ZhCn, Message::ClipboardSortFrequent) => "按使用次数",
            (Locale::ZhCn, Message::ClipboardFilterAll) => "全部",
            (Locale::ZhCn, Message::ClipboardFilterFavorites) => "收藏",
            (Locale::ZhCn, Message::ClipboardFavoritesEmpty) => "没有匹配的收藏内容",
            (Locale::ZhCn, Message::ClipboardClear) => "清空历史",
            (Locale::ZhCn, Message::ClipboardCleared) => "历史已清空，收藏已保留",
            (Locale::ZhCn, Message::ClipboardHistoryUnlimited) => "无限",
            (Locale::ZhCn, Message::JsonName) => "JSON 编辑器",
            (Locale::ZhCn, Message::JsonDescription) => "校验、格式化、压缩和对比 JSON 数据",
            (Locale::ZhCn, Message::JsonFormat) => "格式化",
            (Locale::ZhCn, Message::JsonMinify) => "压缩",
            (Locale::ZhCn, Message::JsonSortKeys) => "排序键",
            (Locale::ZhCn, Message::JsonImportClipboard) => "从剪切板导入",
            (Locale::ZhCn, Message::JsonCopy) => "复制",
            (Locale::ZhCn, Message::JsonClear) => "清空",
            (Locale::ZhCn, Message::CompareOpen) => "左右对比",
            (Locale::ZhCn, Message::CompareClose) => "退出对比",
            (Locale::ZhCn, Message::CompareLeft) => "原文",
            (Locale::ZhCn, Message::CompareRight) => "对比内容",
            (Locale::ZhCn, Message::CompareEmpty) => "在右侧输入内容开始对比",
            (Locale::ZhCn, Message::CompareEqual) => "结构一致",
            (Locale::ZhCn, Message::CompareFormattingDifferent) => "结构一致，文本有差异",
            (Locale::ZhCn, Message::CompareDifferent) => "结构不同",
            (Locale::ZhCn, Message::CompareInvalid) => "请先修正两侧语法",
            (Locale::ZhCn, Message::JsonEmpty) => "输入或粘贴 JSON 数据",
            (Locale::ZhCn, Message::JsonKeyboardHint) => "支持粘贴   ·   Esc 返回",
            (Locale::ZhCn, Message::JsonIndent) => "JSON 缩进",
            (Locale::ZhCn, Message::JsonIndentDescription) => "格式化时使用的空格数量",
            (Locale::ZhCn, Message::YamlName) => "YAML 编辑器",
            (Locale::ZhCn, Message::YamlDescription) => "校验、格式化、整理和对比 YAML 数据",
            (Locale::ZhCn, Message::YamlFormat) => "格式化",
            (Locale::ZhCn, Message::YamlSortKeys) => "排序键",
            (Locale::ZhCn, Message::YamlImportClipboard) => "从剪切板导入",
            (Locale::ZhCn, Message::YamlCopy) => "复制",
            (Locale::ZhCn, Message::YamlClear) => "清空",
            (Locale::ZhCn, Message::YamlEmpty) => "输入或粘贴 YAML 数据",
            (Locale::ZhCn, Message::YamlKeyboardHint) => "支持粘贴   ·   Esc 返回",
            (Locale::ZhCn, Message::YamlIndent) => "YAML 缩进",
            (Locale::ZhCn, Message::YamlIndentDescription) => "编辑时使用的空格数量",
            (Locale::ZhCn, Message::MarkdownName) => "Markdown",
            (Locale::ZhCn, Message::MarkdownDescription) => "编辑并预览 Markdown 文档",
            (Locale::ZhCn, Message::MarkdownEdit) => "编辑",
            (Locale::ZhCn, Message::MarkdownSplit) => "分栏",
            (Locale::ZhCn, Message::MarkdownPreview) => "预览",
            (Locale::ZhCn, Message::MarkdownSource) => "Markdown 源码",
            (Locale::ZhCn, Message::MarkdownRenderedPreview) => "实时预览",
            (Locale::ZhCn, Message::MarkdownImportClipboard) => "从剪切板导入",
            (Locale::ZhCn, Message::MarkdownCopy) => "复制源码",
            (Locale::ZhCn, Message::MarkdownClear) => "清空",
            (Locale::ZhCn, Message::MarkdownCopied) => "已复制 Markdown 源码",
            (Locale::ZhCn, Message::MarkdownKeyboardHint) => "实时预览   ·   Esc 返回",
            (Locale::ZhCn, Message::TranslateName) => "翻译",
            (Locale::ZhCn, Message::TranslateDescription) => "使用大模型翻译文本",
            (Locale::ZhCn, Message::TranslateSourceLabel) => "原文",
            (Locale::ZhCn, Message::TranslateInputPlaceholder) => {
                "输入文本，或从剪切板导入要翻译的内容"
            }
            (Locale::ZhCn, Message::TranslateAutoDirection) => "自动识别方向",
            (Locale::ZhCn, Message::TranslateChineseToEnglish) => "中文 → English",
            (Locale::ZhCn, Message::TranslateEnglishToChinese) => "English → 中文",
            (Locale::ZhCn, Message::TranslateStart) => "翻译",
            (Locale::ZhCn, Message::TranslateWorking) => "正在翻译…",
            (Locale::ZhCn, Message::TranslateOutputLabel) => "译文",
            (Locale::ZhCn, Message::TranslateOutputEmpty) => "翻译结果会显示在这里",
            (Locale::ZhCn, Message::TranslateCopy) => "复制译文",
            (Locale::ZhCn, Message::TranslateCopied) => "已复制译文",
            (Locale::ZhCn, Message::TranslateEmptyInput) => "请先输入要翻译的内容",
            (Locale::ZhCn, Message::TranslateTooLong) => "内容不能超过 32 KB",
            (Locale::ZhCn, Message::TranslateApiKeyRequired) => "请先在设置中保存 API Key",
            (Locale::ZhCn, Message::TranslateSaveFailed) => "无法保存翻译配置",
            (Locale::ZhCn, Message::TranslateSettingsDescription) => {
                "选择服务商和模型，保存 API Key 并测试连接"
            }
            (Locale::ZhCn, Message::TranslateProvider) => "服务商",
            (Locale::ZhCn, Message::TranslateOpenAI) => "OpenAI",
            (Locale::ZhCn, Message::TranslateDeepSeek) => "DeepSeek",
            (Locale::ZhCn, Message::TranslateCustom) => "自定义",
            (Locale::ZhCn, Message::TranslateEndpoint) => "Chat Completions 接口地址",
            (Locale::ZhCn, Message::TranslateEndpointPlaceholder) => "https://…/chat/completions",
            (Locale::ZhCn, Message::TranslateModel) => "模型 ID",
            (Locale::ZhCn, Message::TranslateModelPlaceholder) => "例如 gpt-5-mini",
            (Locale::ZhCn, Message::TranslateApiKey) => "API Key",
            (Locale::ZhCn, Message::TranslateApiKeyPlaceholder) => "sk-…",
            (Locale::ZhCn, Message::TranslateApiKeySaved) => "API Key 已保存在本地设置文件",
            (Locale::ZhCn, Message::TranslateSaveAndTest) => "保存并测试",
            (Locale::ZhCn, Message::TranslateTesting) => "正在测试连接…",
            (Locale::ZhCn, Message::TranslateConnected) => "连接成功，配置已保存",
            (Locale::ZhCn, Message::TranslatePrivacyNote) => {
                "原文会发送到所选服务商；Jump1 不保存翻译内容，API Key 以明文保存在本地设置文件中。"
            }
            (Locale::ZhCn, Message::SettingsName) => "设置",
            (Locale::ZhCn, Message::SettingsDescription) => "主题、语言、面板大小与启动行为",
            (Locale::ZhCn, Message::SettingsGeneral) => "通用",
            (Locale::ZhCn, Message::SettingsSystem) => "系统",
            (Locale::ZhCn, Message::SettingsPlugins) => "插件",
            (Locale::ZhCn, Message::SettingsLauncher) => "主页",
            (Locale::ZhCn, Message::SettingsLauncherDescription) => "应用搜索、最近使用与入口显示",
            (Locale::ZhCn, Message::SettingsGeneralDescription) => {
                "主题、显示语言、面板大小与启动行为"
            }
            (Locale::ZhCn, Message::SettingsPluginsDescription) => "各插件的独立选项",
            (Locale::ZhCn, Message::SettingsTheme) => "主题",
            (Locale::ZhCn, Message::SettingsAccentColor) => "强调色",
            (Locale::ZhCn, Message::SettingsLanguage) => "语言",
            (Locale::ZhCn, Message::SettingsPanelSize) => "面板初始大小",
            (Locale::ZhCn, Message::PanelSizeSmall) => "小",
            (Locale::ZhCn, Message::PanelSizeMedium) => "中",
            (Locale::ZhCn, Message::PanelSizeLarge) => "大",
            (Locale::ZhCn, Message::PanelSizeCustom) => "自定义",
            (Locale::ZhCn, Message::SettingsPanelSizeCustomDimensions) => "自定义宽高",
            (Locale::ZhCn, Message::SettingsPanelSizeDescription) => {
                "单位为像素，可直接输入或使用步进按钮调整"
            }
            (Locale::ZhCn, Message::SettingsPanelWidth) => "宽",
            (Locale::ZhCn, Message::SettingsPanelHeight) => "高",
            (Locale::ZhCn, Message::SettingsLaunchAtLogin) => "登录时启动",
            (Locale::ZhCn, Message::SettingsLaunchAtLoginDescription) => {
                "登录系统后在后台运行，可直接使用全局快捷键"
            }
            (Locale::ZhCn, Message::LaunchAtLoginEnabled) => "已开启登录时启动",
            (Locale::ZhCn, Message::LaunchAtLoginDisabled) => "已关闭登录时启动",
            (Locale::ZhCn, Message::ThemeSystem) => "跟随系统",
            (Locale::ZhCn, Message::ThemeLight) => "浅色",
            (Locale::ZhCn, Message::ThemeDark) => "深色",
            (Locale::ZhCn, Message::LanguageChinese) => "简体中文",
            (Locale::ZhCn, Message::LanguageEnglish) => "English",
            (Locale::ZhCn, Message::SettingsKeyboardHint) => "Esc 返回",
            (Locale::ZhCn, Message::SettingsUpdatesTitle) => "软件更新",
            (Locale::ZhCn, Message::SettingsCurrentVersion) => "当前版本",
            (Locale::ZhCn, Message::SettingsCheckForUpdates) => "检查更新",
            (Locale::ZhCn, Message::SettingsCheckingUpdates) => "正在检查…",
            (Locale::ZhCn, Message::SettingsNeverChecked) => "尚未检查更新",
            (Locale::ZhCn, Message::SettingsCheckFailed) => "检查失败",
            (Locale::ZhCn, Message::SettingsNoReleases) => "GitHub 上还没有已发布的版本",
            (Locale::ZhCn, Message::SettingsUpToDate) => "当前已是最新版本",
            (Locale::ZhCn, Message::SettingsUpdateAvailable) => "发现新版本",
            (Locale::ZhCn, Message::SettingsDownloadUpdate) => "下载更新",
            (Locale::ZhCn, Message::SettingsDownloadingUpdate) => "正在下载更新…",
            (Locale::ZhCn, Message::SettingsUpdateDownloaded) => "更新已下载",
            (Locale::ZhCn, Message::SettingsInstallUpdate) => "安装并重启",
            (Locale::ZhCn, Message::SettingsInstallingUpdate) => "正在安装，应用即将重启…",
            (Locale::ZhCn, Message::SettingsDownloadFailed) => "下载失败",
            (Locale::ZhCn, Message::SettingsInstallFailed) => "安装失败",
            (Locale::ZhCn, Message::SettingsReleaseNotes) => "更新日志",
            (Locale::ZhCn, Message::SettingsOpenRelease) => "在 GitHub 查看",
            (Locale::ZhCn, Message::UpdateReadyTitle) => "版本 {version} 已就绪",
            (Locale::ZhCn, Message::UpdateLater) => "稍后",
            (Locale::ZhCn, Message::ClipboardHistoryLimit) => "历史记录数量",
            (Locale::ZhCn, Message::ClipboardHistoryLimitDescription) => {
                "普通历史条目数量，收藏内容不计入上限"
            }
            (Locale::ZhCn, Message::RecentApplications) => "最近使用",
            (Locale::ZhCn, Message::LauncherRecentLimit) => "最近使用数量",
            (Locale::ZhCn, Message::LauncherRecentLimitDescription) => "主页显示的最近应用数量",
            (Locale::ZhCn, Message::LauncherEntrySort) => "快捷入口排序",
            (Locale::ZhCn, Message::LauncherEntrySortDescription) => {
                "设置首页文件夹和插件入口的排序方式"
            }
            (Locale::ZhCn, Message::LauncherSortByUsage) => "按使用次数",
            (Locale::ZhCn, Message::LauncherSortDefault) => "默认顺序",
            (Locale::ZhCn, Message::LauncherPluginVisibilityDescription) => {
                "控制此插件是否出现在主页默认列表中，仍可搜索打开"
            }
            (Locale::ZhCn, Message::LauncherQuickActionVisibilityDescription) => {
                "控制此操作是否出现在主页快捷操作中"
            }
            (Locale::ZhCn, Message::LauncherVisibilityShow) => "显示",
            (Locale::ZhCn, Message::LauncherVisibilityHide) => "隐藏",
            (Locale::ZhCn, Message::ShortcutBindings) => "快捷方式",
            (Locale::ZhCn, Message::ShortcutBindingsDescription) => {
                "录制全局快捷键，填写目标文本，并可在执行前复制当前选中内容"
            }
            (Locale::ZhCn, Message::ShortcutKeyColumn) => "快捷键",
            (Locale::ZhCn, Message::ShortcutTargetColumn) => "目标文本",
            (Locale::ZhCn, Message::ShortcutAutoCopyColumn) => "自动复制",
            (Locale::ZhCn, Message::ShortcutBindingsEmpty) => "还没有快捷方式",
            (Locale::ZhCn, Message::ShortcutBindingAdd) => "+ 添加快捷方式",
            (Locale::ZhCn, Message::ShortcutRecording) => "请按快捷键…",
            (Locale::ZhCn, Message::ShortcutRecord) => "点击录制",
            (Locale::ZhCn, Message::ShortcutTargetPlaceholder) => "例如：微信、剪贴板、翻译",
            (Locale::ZhCn, Message::ShortcutConflict) => "冲突",
            (Locale::ZhCn, Message::WebSearchTitle) => "自定义网页搜索",
            (Locale::ZhCn, Message::WebSearchDescription) => {
                "输入「前缀 关键词」（如 gh gpui）直接跳转对应搜索引擎"
            }
            (Locale::ZhCn, Message::WebSearchPrefixPlaceholder) => "前缀",
            (Locale::ZhCn, Message::WebSearchNamePlaceholder) => "名称",
            (Locale::ZhCn, Message::WebSearchUrlPlaceholder) => {
                "URL 模板，例如 https://github.com/search?q={query}"
            }
            (Locale::ZhCn, Message::WebSearchAdd) => "添加",
            (Locale::ZhCn, Message::WebSearchInvalidInput) => {
                "请填写无空格前缀、名称和以 http:// 或 https:// 开头的网址"
            }
            (Locale::ZhCn, Message::WebSearchDuplicatePrefix) => "该前缀已存在",
            (Locale::ZhCn, Message::CodecName) => "编解码与哈希",
            (Locale::ZhCn, Message::CodecDescription) => {
                "Base64、URL 编解码、JWT 解析与 MD5 / SHA-256 哈希"
            }
            (Locale::ZhCn, Message::CodecInputLabel) => "输入",
            (Locale::ZhCn, Message::CodecOutputLabel) => "结果",
            (Locale::ZhCn, Message::CodecInputPlaceholder) => {
                "输入文本、Base64、URL 或 JWT（支持 Bearer 前缀）…"
            }
            (Locale::ZhCn, Message::CodecOutputEmpty) => "实时解析结果会显示在这里",
            (Locale::ZhCn, Message::CodecEncode) => "编码",
            (Locale::ZhCn, Message::CodecDecode) => "解码",
            (Locale::ZhCn, Message::CodecSwap) => "互换",
            (Locale::ZhCn, Message::CodecClear) => "清空",
            (Locale::ZhCn, Message::CodecCopy) => "复制",
            (Locale::ZhCn, Message::CodecCopied) => "已复制到剪切板",
            (Locale::ZhCn, Message::CodecInvalidBase64) => "不是有效的 Base64 字符串",
            (Locale::ZhCn, Message::CodecInvalidUtf8) => "解码后的字节不是有效的 UTF-8 文本",
            (Locale::ZhCn, Message::CodecInvalidUrl) => "不是有效的 URL 编码字符串",
            (Locale::ZhCn, Message::CodecInvalidJwt) => "不是有效的 JWT（需要三段式 JSON Token）",
            (Locale::ZhCn, Message::CodecJwtHeader) => "Header",
            (Locale::ZhCn, Message::CodecJwtPayload) => "Payload",
            (Locale::ZhCn, Message::CodecJwtSignature) => "Signature",
            (Locale::ZhCn, Message::CodecJwtValid) => "未过期",
            (Locale::ZhCn, Message::CodecJwtExpired) => "已过期",
            (Locale::ZhCn, Message::RevealInFinder) => "在 Finder 中显示",
            (Locale::EnUs, Message::SearchPlaceholder) => {
                "Search apps, paths or web…   f files · d folders · p projects · git repos"
            }
            (Locale::EnUs, Message::EmptyResults) => "No matching items",
            (Locale::ZhCn, Message::Suggestions) => "剪贴板建议",
            (Locale::EnUs, Message::Suggestions) => "Clipboard suggestions",
            (Locale::ZhCn, Message::SuggestionsDescription) => {
                "在主页根据当前剪贴板内容推荐操作，仅在本地识别。"
            }
            (Locale::EnUs, Message::SuggestionsDescription) => {
                "Suggest actions on Home using local clipboard detection."
            }
            (Locale::ZhCn, Message::SuggestionUnavailable) => "剪贴板已变化或目标不可用",
            (Locale::EnUs, Message::SuggestionUnavailable) => {
                "Clipboard changed or target unavailable"
            }
            (Locale::ZhCn, Message::FileSearching) => "正在搜索本地目录…",
            (Locale::EnUs, Message::FileSearching) => "Searching local folders…",
            (Locale::ZhCn, Message::EditorMissing) => "未找到编辑器或目标路径",
            (Locale::EnUs, Message::EditorMissing) => "Editor or path not found",
            (Locale::ZhCn, Message::FilePartial) => "部分结果 · 可指定目录",
            (Locale::EnUs, Message::FilePartial) => "Partial results",
            (Locale::ZhCn, Message::FileHint) => {
                "↵ 打开 · ⇧↵ 定位 · Alt↵ 复制路径 · ⌘K / Ctrl+K 操作"
            }
            (Locale::EnUs, Message::FileHint) => {
                "↵ Open · ⇧↵ Reveal · Alt↵ Copy path · ⌘K / Ctrl+K Actions"
            }
            (Locale::EnUs, Message::OpenSuccess) => "Sent to the system",
            (Locale::EnUs, Message::KeyboardHint) => {
                "↑ ↓ Select · ↵ Open · ⌘K / Ctrl+K Actions · Esc Back"
            }
            (Locale::EnUs, Message::ClipboardName) => "Clipboard",
            (Locale::EnUs, Message::ClipboardDescription) => {
                "Search text, images, and files, then paste them back"
            }
            (Locale::EnUs, Message::ClipboardSearchPlaceholder) => "Search clipboard history…",
            (Locale::EnUs, Message::ClipboardEmpty) => "Copied text, images, and files appear here",
            (Locale::EnUs, Message::ClipboardCopied) => "Copied to clipboard",
            (Locale::EnUs, Message::ClipboardKeyboardHint) => {
                "→ Preview · ↵ Paste · ⌘K / Ctrl+K Actions · Ctrl+D Pin · Tab Switch · Esc Back"
            }
            (Locale::EnUs, Message::ClipboardPreviewKeyboardHint) => {
                "↑ ↓ Switch   ·   ← / Esc Close preview   ·   ↵ Paste   ·   Ctrl+D Pin"
            }
            (Locale::EnUs, Message::ClipboardPreviewMoreFiles) => "More files not shown",
            (Locale::EnUs, Message::ClipboardSortRecent) => "Recent",
            (Locale::EnUs, Message::ClipboardSortFrequent) => "Most used",
            (Locale::EnUs, Message::ClipboardFilterAll) => "All",
            (Locale::EnUs, Message::ClipboardFilterFavorites) => "Favorites",
            (Locale::EnUs, Message::ClipboardFavoritesEmpty) => "No matching favorites",
            (Locale::EnUs, Message::ClipboardClear) => "Clear history",
            (Locale::EnUs, Message::ClipboardCleared) => "History cleared; favorites kept",
            (Locale::EnUs, Message::ClipboardHistoryUnlimited) => "Unlimited",
            (Locale::EnUs, Message::JsonName) => "JSON Editor",
            (Locale::EnUs, Message::JsonDescription) => {
                "Validate, format, minify, and compare JSON data"
            }
            (Locale::EnUs, Message::JsonFormat) => "Format",
            (Locale::EnUs, Message::JsonMinify) => "Minify",
            (Locale::EnUs, Message::JsonSortKeys) => "Sort keys",
            (Locale::EnUs, Message::JsonImportClipboard) => "Import clipboard",
            (Locale::EnUs, Message::JsonCopy) => "Copy",
            (Locale::EnUs, Message::JsonClear) => "Clear",
            (Locale::EnUs, Message::CompareOpen) => "Compare",
            (Locale::EnUs, Message::CompareClose) => "Close compare",
            (Locale::EnUs, Message::CompareLeft) => "Original",
            (Locale::EnUs, Message::CompareRight) => "Compare with",
            (Locale::EnUs, Message::CompareEmpty) => "Enter content on the right to compare",
            (Locale::EnUs, Message::CompareEqual) => "Same structure",
            (Locale::EnUs, Message::CompareFormattingDifferent) => "Same structure, different text",
            (Locale::EnUs, Message::CompareDifferent) => "Different structure",
            (Locale::EnUs, Message::CompareInvalid) => "Fix syntax on both sides first",
            (Locale::EnUs, Message::JsonEmpty) => "Enter or paste JSON data",
            (Locale::EnUs, Message::JsonKeyboardHint) => "Paste supported   ·   Esc Back",
            (Locale::EnUs, Message::JsonIndent) => "JSON indentation",
            (Locale::EnUs, Message::JsonIndentDescription) => {
                "Number of spaces used while formatting"
            }
            (Locale::EnUs, Message::YamlName) => "YAML Editor",
            (Locale::EnUs, Message::YamlDescription) => {
                "Validate, format, organize, and compare YAML data"
            }
            (Locale::EnUs, Message::YamlFormat) => "Format",
            (Locale::EnUs, Message::YamlSortKeys) => "Sort keys",
            (Locale::EnUs, Message::YamlImportClipboard) => "Import clipboard",
            (Locale::EnUs, Message::YamlCopy) => "Copy",
            (Locale::EnUs, Message::YamlClear) => "Clear",
            (Locale::EnUs, Message::YamlEmpty) => "Enter or paste YAML data",
            (Locale::EnUs, Message::YamlKeyboardHint) => "Paste supported   ·   Esc Back",
            (Locale::EnUs, Message::YamlIndent) => "YAML indentation",
            (Locale::EnUs, Message::YamlIndentDescription) => "Number of spaces used while editing",
            (Locale::EnUs, Message::MarkdownName) => "Markdown",
            (Locale::EnUs, Message::MarkdownDescription) => "Edit and preview Markdown documents",
            (Locale::EnUs, Message::MarkdownEdit) => "Edit",
            (Locale::EnUs, Message::MarkdownSplit) => "Split",
            (Locale::EnUs, Message::MarkdownPreview) => "Preview",
            (Locale::EnUs, Message::MarkdownSource) => "Markdown source",
            (Locale::EnUs, Message::MarkdownRenderedPreview) => "Live preview",
            (Locale::EnUs, Message::MarkdownImportClipboard) => "Import clipboard",
            (Locale::EnUs, Message::MarkdownCopy) => "Copy source",
            (Locale::EnUs, Message::MarkdownClear) => "Clear",
            (Locale::EnUs, Message::MarkdownCopied) => "Markdown source copied",
            (Locale::EnUs, Message::MarkdownKeyboardHint) => "Live preview   ·   Esc Back",
            (Locale::EnUs, Message::TranslateName) => "Translate",
            (Locale::EnUs, Message::TranslateDescription) => "Translate text with an LLM",
            (Locale::EnUs, Message::TranslateSourceLabel) => "Source",
            (Locale::EnUs, Message::TranslateInputPlaceholder) => {
                "Enter text or import it from the clipboard"
            }
            (Locale::EnUs, Message::TranslateAutoDirection) => "Auto-detect direction",
            (Locale::EnUs, Message::TranslateChineseToEnglish) => "Chinese → English",
            (Locale::EnUs, Message::TranslateEnglishToChinese) => "English → Chinese",
            (Locale::EnUs, Message::TranslateStart) => "Translate",
            (Locale::EnUs, Message::TranslateWorking) => "Translating…",
            (Locale::EnUs, Message::TranslateOutputLabel) => "Translation",
            (Locale::EnUs, Message::TranslateOutputEmpty) => "Your translation will appear here",
            (Locale::EnUs, Message::TranslateCopy) => "Copy translation",
            (Locale::EnUs, Message::TranslateCopied) => "Translation copied",
            (Locale::EnUs, Message::TranslateEmptyInput) => "Enter text to translate first",
            (Locale::EnUs, Message::TranslateTooLong) => "Text must be 32 KB or less",
            (Locale::EnUs, Message::TranslateApiKeyRequired) => "Save an API key in Settings first",
            (Locale::EnUs, Message::TranslateSaveFailed) => "Could not save translation settings",
            (Locale::EnUs, Message::TranslateSettingsDescription) => {
                "Choose a provider and model, then save and test your API key"
            }
            (Locale::EnUs, Message::TranslateProvider) => "Provider",
            (Locale::EnUs, Message::TranslateOpenAI) => "OpenAI",
            (Locale::EnUs, Message::TranslateDeepSeek) => "DeepSeek",
            (Locale::EnUs, Message::TranslateCustom) => "Custom",
            (Locale::EnUs, Message::TranslateEndpoint) => "Chat Completions endpoint",
            (Locale::EnUs, Message::TranslateEndpointPlaceholder) => "https://…/chat/completions",
            (Locale::EnUs, Message::TranslateModel) => "Model ID",
            (Locale::EnUs, Message::TranslateModelPlaceholder) => "For example, gpt-5-mini",
            (Locale::EnUs, Message::TranslateApiKey) => "API Key",
            (Locale::EnUs, Message::TranslateApiKeyPlaceholder) => "sk-…",
            (Locale::EnUs, Message::TranslateApiKeySaved) => "API Key saved in local settings",
            (Locale::EnUs, Message::TranslateSaveAndTest) => "Save and test",
            (Locale::EnUs, Message::TranslateTesting) => "Testing connection…",
            (Locale::EnUs, Message::TranslateConnected) => "Connected; settings saved",
            (Locale::EnUs, Message::TranslatePrivacyNote) => {
                "Text is sent to your selected provider. Jump1 does not save translations; your API Key is stored as plain text in a local settings file."
            }
            (Locale::EnUs, Message::SettingsName) => "Settings",
            (Locale::EnUs, Message::SettingsDescription) => {
                "Theme, language, panel size, and startup behavior"
            }
            (Locale::EnUs, Message::SettingsGeneral) => "General",
            (Locale::EnUs, Message::SettingsSystem) => "System",
            (Locale::EnUs, Message::SettingsPlugins) => "Plugins",
            (Locale::EnUs, Message::SettingsLauncher) => "Home",
            (Locale::EnUs, Message::SettingsLauncherDescription) => {
                "Application search, recents, and entry visibility"
            }
            (Locale::EnUs, Message::SettingsGeneralDescription) => {
                "Theme, display language, panel size, and startup behavior"
            }
            (Locale::EnUs, Message::SettingsPluginsDescription) => "Options owned by each plugin",
            (Locale::EnUs, Message::SettingsTheme) => "Theme",
            (Locale::EnUs, Message::SettingsAccentColor) => "Accent color",
            (Locale::EnUs, Message::SettingsLanguage) => "Language",
            (Locale::EnUs, Message::SettingsPanelSize) => "Initial panel size",
            (Locale::EnUs, Message::PanelSizeSmall) => "Small",
            (Locale::EnUs, Message::PanelSizeMedium) => "Medium",
            (Locale::EnUs, Message::PanelSizeLarge) => "Large",
            (Locale::EnUs, Message::PanelSizeCustom) => "Custom",
            (Locale::EnUs, Message::SettingsPanelSizeCustomDimensions) => "Custom dimensions",
            (Locale::EnUs, Message::SettingsPanelSizeDescription) => {
                "Size in pixels; type a value or use the stepper buttons"
            }
            (Locale::EnUs, Message::SettingsPanelWidth) => "W",
            (Locale::EnUs, Message::SettingsPanelHeight) => "H",
            (Locale::EnUs, Message::SettingsLaunchAtLogin) => "Launch at login",
            (Locale::EnUs, Message::SettingsLaunchAtLoginDescription) => {
                "Run in the background after login so global shortcuts are ready"
            }
            (Locale::EnUs, Message::LaunchAtLoginEnabled) => "Launch at login enabled",
            (Locale::EnUs, Message::LaunchAtLoginDisabled) => "Launch at login disabled",
            (Locale::EnUs, Message::ThemeSystem) => "System",
            (Locale::EnUs, Message::ThemeLight) => "Light",
            (Locale::EnUs, Message::ThemeDark) => "Dark",
            (Locale::EnUs, Message::LanguageChinese) => "简体中文",
            (Locale::EnUs, Message::LanguageEnglish) => "English",
            (Locale::EnUs, Message::SettingsKeyboardHint) => "Esc Back",
            (Locale::EnUs, Message::SettingsUpdatesTitle) => "Software Updates",
            (Locale::EnUs, Message::SettingsCurrentVersion) => "Current version",
            (Locale::EnUs, Message::SettingsCheckForUpdates) => "Check for updates",
            (Locale::EnUs, Message::SettingsCheckingUpdates) => "Checking…",
            (Locale::EnUs, Message::SettingsNeverChecked) => "Updates have not been checked",
            (Locale::EnUs, Message::SettingsCheckFailed) => "Update check failed",
            (Locale::EnUs, Message::SettingsNoReleases) => "No published releases on GitHub yet",
            (Locale::EnUs, Message::SettingsUpToDate) => "You are up to date",
            (Locale::EnUs, Message::SettingsUpdateAvailable) => "Update available",
            (Locale::EnUs, Message::SettingsDownloadUpdate) => "Download update",
            (Locale::EnUs, Message::SettingsDownloadingUpdate) => "Downloading update…",
            (Locale::EnUs, Message::SettingsUpdateDownloaded) => "Update downloaded",
            (Locale::EnUs, Message::SettingsInstallUpdate) => "Install and Relaunch",
            (Locale::EnUs, Message::SettingsInstallingUpdate) => "Installing; app will relaunch…",
            (Locale::EnUs, Message::SettingsDownloadFailed) => "Download failed",
            (Locale::EnUs, Message::SettingsInstallFailed) => "Installation failed",
            (Locale::EnUs, Message::SettingsReleaseNotes) => "Release notes",
            (Locale::EnUs, Message::SettingsOpenRelease) => "View on GitHub",
            (Locale::EnUs, Message::UpdateReadyTitle) => "Version {version} is ready",
            (Locale::EnUs, Message::UpdateLater) => "Later",
            (Locale::EnUs, Message::ClipboardHistoryLimit) => "History limit",
            (Locale::EnUs, Message::ClipboardHistoryLimitDescription) => {
                "History item limit; favorites are kept separately"
            }
            (Locale::EnUs, Message::RecentApplications) => "Recently Used",
            (Locale::EnUs, Message::LauncherRecentLimit) => "Recent items",
            (Locale::EnUs, Message::LauncherRecentLimitDescription) => {
                "Number of recent applications shown on the home page"
            }
            (Locale::EnUs, Message::LauncherEntrySort) => "Quick entry order",
            (Locale::EnUs, Message::LauncherEntrySortDescription) => {
                "Choose how home folders and plugin entries are ordered"
            }
            (Locale::EnUs, Message::LauncherSortByUsage) => "By usage",
            (Locale::EnUs, Message::LauncherSortDefault) => "Default order",
            (Locale::EnUs, Message::LauncherPluginVisibilityDescription) => {
                "Show in the home list; hidden plugins remain searchable"
            }
            (Locale::EnUs, Message::LauncherQuickActionVisibilityDescription) => {
                "Show or hide this action in the home quick actions"
            }
            (Locale::EnUs, Message::LauncherVisibilityShow) => "Show",
            (Locale::EnUs, Message::LauncherVisibilityHide) => "Hide",
            (Locale::EnUs, Message::ShortcutBindings) => "Shortcuts",
            (Locale::EnUs, Message::ShortcutBindingsDescription) => {
                "Record a shortcut, enter its target, and optionally copy selected text first"
            }
            (Locale::EnUs, Message::ShortcutKeyColumn) => "Shortcut",
            (Locale::EnUs, Message::ShortcutTargetColumn) => "Target text",
            (Locale::EnUs, Message::ShortcutAutoCopyColumn) => "Auto copy",
            (Locale::EnUs, Message::ShortcutBindingsEmpty) => "No shortcuts yet",
            (Locale::EnUs, Message::ShortcutBindingAdd) => "+ Add shortcut",
            (Locale::EnUs, Message::ShortcutRecording) => "Press shortcut…",
            (Locale::EnUs, Message::ShortcutRecord) => "Click to record",
            (Locale::EnUs, Message::ShortcutTargetPlaceholder) => {
                "For example: WeChat, Clipboard, Translate"
            }
            (Locale::EnUs, Message::ShortcutConflict) => "Conflict",
            (Locale::EnUs, Message::WebSearchTitle) => "Custom web search",
            (Locale::EnUs, Message::WebSearchDescription) => {
                "Type “prefix keyword” (e.g. gh gpui) in Launcher to search directly"
            }
            (Locale::EnUs, Message::WebSearchPrefixPlaceholder) => "Prefix",
            (Locale::EnUs, Message::WebSearchNamePlaceholder) => "Name",
            (Locale::EnUs, Message::WebSearchUrlPlaceholder) => {
                "URL template, e.g. https://github.com/search?q={query}"
            }
            (Locale::EnUs, Message::WebSearchAdd) => "Add",
            (Locale::EnUs, Message::WebSearchInvalidInput) => {
                "Enter a prefix without spaces, a name, and an http(s):// URL"
            }
            (Locale::EnUs, Message::WebSearchDuplicatePrefix) => "That prefix already exists",
            (Locale::EnUs, Message::CodecName) => "Codec & Hash",
            (Locale::EnUs, Message::CodecDescription) => {
                "Base64, URL encode/decode, JWT inspector, and MD5 / SHA-256"
            }
            (Locale::EnUs, Message::CodecInputLabel) => "Input",
            (Locale::EnUs, Message::CodecOutputLabel) => "Result",
            (Locale::EnUs, Message::CodecInputPlaceholder) => {
                "Enter text, Base64, URL, or a JWT (Bearer prefix supported)…"
            }
            (Locale::EnUs, Message::CodecOutputEmpty) => "Live output appears here",
            (Locale::EnUs, Message::CodecEncode) => "Encode",
            (Locale::EnUs, Message::CodecDecode) => "Decode",
            (Locale::EnUs, Message::CodecSwap) => "Swap",
            (Locale::EnUs, Message::CodecClear) => "Clear",
            (Locale::EnUs, Message::CodecCopy) => "Copy",
            (Locale::EnUs, Message::CodecCopied) => "Copied to clipboard",
            (Locale::EnUs, Message::CodecInvalidBase64) => "Not a valid Base64 string",
            (Locale::EnUs, Message::CodecInvalidUtf8) => "Decoded bytes are not valid UTF-8 text",
            (Locale::EnUs, Message::CodecInvalidUrl) => "Not a valid URL-encoded string",
            (Locale::EnUs, Message::CodecInvalidJwt) => {
                "Not a valid JWT (expected 3-part JSON token)"
            }
            (Locale::EnUs, Message::CodecJwtHeader) => "Header",
            (Locale::EnUs, Message::CodecJwtPayload) => "Payload",
            (Locale::EnUs, Message::CodecJwtSignature) => "Signature",
            (Locale::EnUs, Message::CodecJwtValid) => "Valid",
            (Locale::EnUs, Message::CodecJwtExpired) => "Expired",
            (Locale::EnUs, Message::RevealInFinder) => "Reveal in Finder",
        }
    }

    pub fn open_error(&self, error: &str) -> String {
        match self.locale {
            Locale::ZhCn => format!("打开失败：{error}"),
            Locale::EnUs => format!("Could not open: {error}"),
        }
    }

    pub fn launch_at_login_error(&self, error: &str) -> String {
        match self.locale {
            Locale::ZhCn => format!("无法更新登录项：{error}"),
            Locale::EnUs => format!("Could not update login item: {error}"),
        }
    }

    pub fn result_summary(&self, results: usize, apps: usize) -> String {
        match self.locale {
            Locale::ZhCn => format!("{results} 个结果 · {apps} 个已发现应用"),
            Locale::EnUs => format!("{results} results · {apps} apps discovered"),
        }
    }

    pub fn result_kind(&self, kind: ResultKind) -> &'static str {
        match (self.locale, kind) {
            (_, ResultKind::Git) => "Git",
            (_, ResultKind::Suggestion) => self.text(Message::Suggestions),
            (Locale::ZhCn, ResultKind::File) => "文件",
            (Locale::EnUs, ResultKind::File) => "File",
            (Locale::ZhCn, ResultKind::Folder) => "文件夹",
            (Locale::EnUs, ResultKind::Folder) => "Folder",
            (Locale::ZhCn, ResultKind::Project) => "项目",
            (Locale::EnUs, ResultKind::Project) => "Project",
            (Locale::ZhCn, ResultKind::Application) => "应用",
            (Locale::ZhCn, ResultKind::RecentApplication) => "最近使用",
            (Locale::ZhCn, ResultKind::Instant) => "即时结果",
            (Locale::ZhCn, ResultKind::Path) => "文件或文件夹",
            (Locale::ZhCn, ResultKind::Plugin) => "插件",
            (Locale::ZhCn, ResultKind::QuickAction) => "快捷操作",
            (Locale::ZhCn, ResultKind::Web) => "网络",
            (Locale::EnUs, ResultKind::Application) => "Application",
            (Locale::EnUs, ResultKind::RecentApplication) => "Recent",
            (Locale::EnUs, ResultKind::Instant) => "Instant",
            (Locale::EnUs, ResultKind::Path) => "File or folder",
            (Locale::EnUs, ResultKind::Plugin) => "Plugin",
            (Locale::EnUs, ResultKind::QuickAction) => "Quick action",
            (Locale::EnUs, ResultKind::Web) => "Web",
        }
    }

    pub fn result_title(&self, title: &ResultTitle) -> String {
        match (self.locale, title) {
            (_, ResultTitle::Menu(label)) => label.clone(),
            (locale, ResultTitle::Suggestion(action)) => {
                let (zh, en) = match action {
                    Suggestion::Json => ("用 JSON 编辑器格式化", "Format in JSON Editor"),
                    Suggestion::Minify => ("压缩并复制 JSON", "Minify and copy JSON"),
                    Suggestion::Yaml => ("用 YAML 编辑器格式化", "Format in YAML Editor"),
                    Suggestion::Markdown => ("导入 Markdown 编辑器", "Import into Markdown Editor"),
                    Suggestion::Translate => ("填入翻译工具", "Open in Translate"),
                    Suggestion::Codec => ("打开编解码工具", "Open in Codec"),
                    Suggestion::Timestamp => {
                        ("转换时间戳并复制本地时间", "Copy timestamp as local time")
                    }
                    Suggestion::Url => ("用浏览器打开网址", "Open URL in browser"),
                    Suggestion::Reveal => ("在文件管理器中显示", "Reveal in file manager"),
                    Suggestion::Image => ("查看剪贴板图片历史", "Browse clipboard image history"),
                };
                if locale == Locale::ZhCn { zh } else { en }.into()
            }
            (_, ResultTitle::Application(name)) => name.clone(),
            (_, ResultTitle::Instant(value)) => value.clone(),
            (Locale::ZhCn, ResultTitle::ClipboardPlugin) => "剪切板".into(),
            (Locale::ZhCn, ResultTitle::JsonPlugin) => "JSON 编辑器".into(),
            (Locale::ZhCn, ResultTitle::YamlPlugin) => "YAML 编辑器".into(),
            (Locale::ZhCn, ResultTitle::MarkdownPlugin) => "Markdown 编辑器".into(),
            (Locale::ZhCn, ResultTitle::TranslatePlugin) => "翻译".into(),
            (Locale::ZhCn, ResultTitle::CodecPlugin) => "编解码与哈希".into(),
            (Locale::ZhCn, ResultTitle::SettingsPlugin) => "设置".into(),
            (Locale::ZhCn, ResultTitle::OpenHome) => "个人".into(),
            (Locale::ZhCn, ResultTitle::OpenDownloads) => "下载".into(),
            (Locale::ZhCn, ResultTitle::OpenDocuments) => "文稿".into(),
            (Locale::ZhCn, ResultTitle::OpenPath(name)) => format!("打开 {name}"),
            (Locale::ZhCn, ResultTitle::RevealPath(name)) => {
                format!("在 Finder 中打开 {name}")
            }
            (Locale::ZhCn, ResultTitle::OpenUrl) => "打开网址".into(),
            (Locale::ZhCn, ResultTitle::SearchWeb(query)) => {
                format!("在浏览器搜索「{query}」")
            }
            (Locale::ZhCn, ResultTitle::SearchCustomWeb { engine, query }) => {
                format!("在 {engine} 搜索「{query}」")
            }
            (Locale::EnUs, ResultTitle::OpenHome) => "Home".into(),
            (Locale::EnUs, ResultTitle::ClipboardPlugin) => "Clipboard".into(),
            (Locale::EnUs, ResultTitle::JsonPlugin) => "JSON Editor".into(),
            (Locale::EnUs, ResultTitle::YamlPlugin) => "YAML Editor".into(),
            (Locale::EnUs, ResultTitle::MarkdownPlugin) => "Markdown Editor".into(),
            (Locale::EnUs, ResultTitle::TranslatePlugin) => "Translate".into(),
            (Locale::EnUs, ResultTitle::CodecPlugin) => "Codec & Hash".into(),
            (Locale::EnUs, ResultTitle::SettingsPlugin) => "Settings".into(),
            (Locale::EnUs, ResultTitle::OpenDownloads) => "Downloads".into(),
            (Locale::EnUs, ResultTitle::OpenDocuments) => "Documents".into(),
            (Locale::EnUs, ResultTitle::OpenPath(name)) => format!("Open {name}"),
            (Locale::EnUs, ResultTitle::RevealPath(name)) => {
                format!("Reveal {name} in Finder")
            }
            (Locale::EnUs, ResultTitle::OpenUrl) => "Open URL".into(),
            (Locale::EnUs, ResultTitle::SearchWeb(query)) => {
                format!("Search the web for “{query}”")
            }
            (Locale::EnUs, ResultTitle::SearchCustomWeb { engine, query }) => {
                format!("Search {engine} for “{query}”")
            }
        }
    }

    pub fn result_detail(&self, detail: &ResultDetail) -> String {
        match detail {
            ResultDetail::Literal(value) => value.clone(),
            ResultDetail::Suggestion => self.text(Message::Suggestions).into(),
            ResultDetail::ClipboardPlugin => self.text(Message::ClipboardDescription).into(),
            ResultDetail::JsonPlugin => self.text(Message::JsonDescription).into(),
            ResultDetail::YamlPlugin => self.text(Message::YamlDescription).into(),
            ResultDetail::MarkdownPlugin => self.text(Message::MarkdownDescription).into(),
            ResultDetail::TranslatePlugin => self.text(Message::TranslateDescription).into(),
            ResultDetail::CodecPlugin => self.text(Message::CodecDescription).into(),
            ResultDetail::SettingsPlugin => self.text(Message::SettingsDescription).into(),
        }
    }

    pub fn json_valid_summary(&self, lines: usize, bytes: usize) -> String {
        match self.locale {
            Locale::ZhCn => format!("JSON 格式正确 · {lines} 行 · {}", format_bytes(bytes)),
            Locale::EnUs => format!("Valid JSON · {lines} lines · {}", format_bytes(bytes)),
        }
    }

    pub fn json_error(&self, line: usize, column: usize, message: &str) -> String {
        match self.locale {
            Locale::ZhCn => format!("第 {line} 行，第 {column} 列：JSON 语法错误"),
            Locale::EnUs => format!("Line {line}, column {column}: {message}"),
        }
    }

    pub fn yaml_valid_summary(&self, lines: usize, bytes: usize) -> String {
        match self.locale {
            Locale::ZhCn => format!("YAML 格式正确 · {lines} 行 · {}", format_bytes(bytes)),
            Locale::EnUs => format!("Valid YAML · {lines} lines · {}", format_bytes(bytes)),
        }
    }

    pub fn yaml_error(&self, line: usize, column: usize, message: &str) -> String {
        match self.locale {
            Locale::ZhCn => format!("第 {line} 行，第 {column} 列：YAML 语法错误"),
            Locale::EnUs => format!("Line {line}, column {column}: {message}"),
        }
    }

    pub fn clipboard_summary(&self, visible: usize, total: usize) -> String {
        match self.locale {
            Locale::ZhCn => format!("{visible} 条结果 · 共保存 {total} 条"),
            Locale::EnUs => format!("{visible} results · {total} saved"),
        }
    }

    pub fn clipboard_format_label(&self, format: ClipboardFormat) -> &'static str {
        if self.locale == Locale::EnUs {
            return format.label();
        }
        match format {
            ClipboardFormat::PlainText => "文本",
            ClipboardFormat::Json => "JSON",
            ClipboardFormat::Yaml => "YAML",
            ClipboardFormat::Http => "HTTP 请求",
            ClipboardFormat::Bash => "命令",
            ClipboardFormat::Sql => "SQL",
            ClipboardFormat::Html => "HTML",
            ClipboardFormat::Xml => "XML",
            ClipboardFormat::Markdown => "Markdown",
            ClipboardFormat::Email => "邮件",
            ClipboardFormat::Jwt => "JWT",
            ClipboardFormat::Pdf => "PDF",
            ClipboardFormat::Word => "Word 文档",
            ClipboardFormat::Spreadsheet => "表格",
            ClipboardFormat::Presentation => "幻灯片",
            ClipboardFormat::Image => "图片",
            ClipboardFormat::Audio => "音频",
            ClipboardFormat::Video => "视频",
            ClipboardFormat::Archive => "压缩包",
            ClipboardFormat::Code => "代码",
            ClipboardFormat::Folder => "文件夹",
            ClipboardFormat::File => "文件",
        }
    }

    pub fn clipboard_image_suffix(&self) -> &'static str {
        match self.locale {
            Locale::ZhCn => "图片",
            Locale::EnUs => "image",
        }
    }

    pub fn clipboard_entry_detail(&self, bytes: usize, captured_at: u64, use_count: u64) -> String {
        let date = chrono::DateTime::from_timestamp(captured_at as i64, 0)
            .map(|date| {
                date.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(|| "-".into());
        match self.locale {
            Locale::ZhCn => format!("{} · {date} · 使用 {use_count} 次", format_bytes(bytes)),
            Locale::EnUs => format!("{} · {date} · used {use_count} times", format_bytes(bytes)),
        }
    }
}

#[derive(Clone, Copy)]
pub enum Message {
    GitOlder,
    GitWorkspace,
    GitInvalidName,
    GitNeedMessage,
    GitBlocked,
    GitStale,
    GitNeedStage,
    GitFilter,
    GitCommitted,
    GitConfirmTitle,
    GitAllStaged,
    GitCancel,
    GitConfirm,
    GitDiscardPrompt,
    GitDiscard,
    GitFiles,
    GitHistory,
    GitRefresh,
    GitStaged,
    GitUnstaged,
    GitStage,
    GitUnstage,
    GitReview,
    GitCopyHash,
    GitTruncated,
    GitCopyRemote,
    GitLoading,
    GitFailed,
    GitMissing,
    GitNotRepo,
    GitClean,
    GitNoStash,
    GitEmpty,
    GitBranchHint,
    GitHashHint,
    GitChangesHint,
    GitWorktreeHint,
    PasteEntry,
    PlainEntry,
    FavoriteEntry,
    PreviewEntry,
    ProjectEditor,
    ProjectEditorHelp,
    FileManager,
    Terminal,
    RemoteRepo,
    StarProject,
    UnstarProject,
    CopyName,
    CopyPath,
    CopyLink,
    RunDefault,
    SearchActions,
    ActionHint,
    SaveProjectError,
    Suggestions,
    SuggestionsDescription,
    SuggestionUnavailable,
    FileSearching,
    FilePartial,
    EditorMissing,
    FileHint,
    SearchPlaceholder,
    EmptyResults,
    OpenSuccess,
    KeyboardHint,
    ClipboardName,
    ClipboardDescription,
    ClipboardSearchPlaceholder,
    ClipboardEmpty,
    ClipboardCopied,
    ClipboardKeyboardHint,
    ClipboardPreviewKeyboardHint,
    ClipboardPreviewMoreFiles,
    ClipboardSortRecent,
    ClipboardSortFrequent,
    ClipboardFilterAll,
    ClipboardFilterFavorites,
    ClipboardFavoritesEmpty,
    ClipboardClear,
    ClipboardCleared,
    ClipboardHistoryUnlimited,
    JsonName,
    JsonDescription,
    JsonFormat,
    JsonMinify,
    JsonSortKeys,
    JsonImportClipboard,
    JsonCopy,
    JsonClear,
    CompareOpen,
    CompareClose,
    CompareLeft,
    CompareRight,
    CompareEmpty,
    CompareEqual,
    CompareFormattingDifferent,
    CompareDifferent,
    CompareInvalid,
    JsonEmpty,
    JsonKeyboardHint,
    JsonIndent,
    JsonIndentDescription,
    YamlName,
    YamlDescription,
    YamlFormat,
    YamlSortKeys,
    YamlImportClipboard,
    YamlCopy,
    YamlClear,
    YamlEmpty,
    YamlKeyboardHint,
    YamlIndent,
    YamlIndentDescription,
    MarkdownName,
    MarkdownDescription,
    MarkdownEdit,
    MarkdownSplit,
    MarkdownPreview,
    MarkdownSource,
    MarkdownRenderedPreview,
    MarkdownImportClipboard,
    MarkdownCopy,
    MarkdownClear,
    MarkdownCopied,
    MarkdownKeyboardHint,
    TranslateName,
    TranslateDescription,
    TranslateSourceLabel,
    TranslateInputPlaceholder,
    TranslateAutoDirection,
    TranslateChineseToEnglish,
    TranslateEnglishToChinese,
    TranslateStart,
    TranslateWorking,
    TranslateOutputLabel,
    TranslateOutputEmpty,
    TranslateCopy,
    TranslateCopied,
    TranslateEmptyInput,
    TranslateTooLong,
    TranslateApiKeyRequired,
    TranslateSaveFailed,
    TranslateSettingsDescription,
    TranslateProvider,
    TranslateOpenAI,
    TranslateDeepSeek,
    TranslateCustom,
    TranslateEndpoint,
    TranslateEndpointPlaceholder,
    TranslateModel,
    TranslateModelPlaceholder,
    TranslateApiKey,
    TranslateApiKeyPlaceholder,
    TranslateApiKeySaved,
    TranslateSaveAndTest,
    TranslateTesting,
    TranslateConnected,
    TranslatePrivacyNote,
    SettingsName,
    SettingsDescription,
    SettingsGeneral,
    SettingsSystem,
    SettingsPlugins,
    SettingsLauncher,
    SettingsLauncherDescription,
    SettingsGeneralDescription,
    SettingsPluginsDescription,
    SettingsTheme,
    SettingsAccentColor,
    SettingsLanguage,
    SettingsPanelSize,
    PanelSizeSmall,
    PanelSizeMedium,
    PanelSizeLarge,
    PanelSizeCustom,
    SettingsPanelSizeCustomDimensions,
    SettingsPanelSizeDescription,
    SettingsPanelWidth,
    SettingsPanelHeight,
    SettingsLaunchAtLogin,
    SettingsLaunchAtLoginDescription,
    LaunchAtLoginEnabled,
    LaunchAtLoginDisabled,
    ThemeSystem,
    ThemeLight,
    ThemeDark,
    LanguageChinese,
    LanguageEnglish,
    SettingsKeyboardHint,
    SettingsUpdatesTitle,
    SettingsCurrentVersion,
    SettingsCheckForUpdates,
    SettingsCheckingUpdates,
    SettingsNeverChecked,
    SettingsCheckFailed,
    SettingsNoReleases,
    SettingsUpToDate,
    SettingsUpdateAvailable,
    SettingsDownloadUpdate,
    SettingsDownloadingUpdate,
    SettingsUpdateDownloaded,
    SettingsInstallUpdate,
    SettingsInstallingUpdate,
    SettingsDownloadFailed,
    SettingsInstallFailed,
    SettingsReleaseNotes,
    SettingsOpenRelease,
    UpdateReadyTitle,
    UpdateLater,
    ClipboardHistoryLimit,
    ClipboardHistoryLimitDescription,
    RecentApplications,
    LauncherRecentLimit,
    LauncherRecentLimitDescription,
    LauncherEntrySort,
    LauncherEntrySortDescription,
    LauncherSortByUsage,
    LauncherSortDefault,
    LauncherPluginVisibilityDescription,
    LauncherQuickActionVisibilityDescription,
    LauncherVisibilityShow,
    LauncherVisibilityHide,
    ShortcutBindings,
    ShortcutBindingsDescription,
    ShortcutKeyColumn,
    ShortcutTargetColumn,
    ShortcutAutoCopyColumn,
    ShortcutBindingsEmpty,
    ShortcutBindingAdd,
    ShortcutRecording,
    ShortcutRecord,
    ShortcutTargetPlaceholder,
    ShortcutConflict,
    WebSearchTitle,
    WebSearchDescription,
    WebSearchPrefixPlaceholder,
    WebSearchNamePlaceholder,
    WebSearchUrlPlaceholder,
    WebSearchAdd,
    WebSearchInvalidInput,
    WebSearchDuplicatePrefix,
    CodecName,
    CodecDescription,
    CodecInputLabel,
    CodecOutputLabel,
    CodecInputPlaceholder,
    CodecOutputEmpty,
    CodecEncode,
    CodecDecode,
    CodecSwap,
    CodecClear,
    CodecCopy,
    CodecCopied,
    CodecInvalidBase64,
    CodecInvalidUtf8,
    CodecInvalidUrl,
    CodecInvalidJwt,
    CodecJwtHeader,
    CodecJwtPayload,
    CodecJwtSignature,
    CodecJwtValid,
    CodecJwtExpired,
    RevealInFinder,
}

fn format_bytes(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    }
}
