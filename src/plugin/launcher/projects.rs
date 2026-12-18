//! Launcher project preferences, contextual actions and selected repository metadata.
use crate::{
    i18n::{I18n, Message},
    platform,
    plugin::{
        PluginId,
        protocol::{CommandAction, ResultDetail, ResultKind, ResultTitle, SearchResult},
        settings::SettingDefinition,
        storage::PluginStorage,
    },
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const CONFIG: &str = "projects.json";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Preferences {
    favorites: Vec<PathBuf>,
    recent: Vec<PathBuf>,
    editor: String,
}

pub struct Projects {
    prefs: Preferences,
    storage: Option<PluginStorage>,
    tools: Vec<String>,
    pub git: Option<(PathBuf, GitInfo)>,
}

impl Projects {
    pub fn load(storage: Option<&PluginStorage>) -> Self {
        let prefs = storage
            .and_then(|s| s.read(CONFIG))
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default();
        Self {
            prefs,
            storage: storage.cloned(),
            tools: platform::installed_project_tools(),
            git: None,
        }
    }

    fn save(&self) -> bool {
        self.storage.as_ref().is_some_and(|s| {
            serde_json::to_vec(&self.prefs).is_ok_and(|data| s.write_atomic(CONFIG, &data))
        })
    }

    pub fn preferred(&self) -> impl Iterator<Item = &PathBuf> {
        self.prefs
            .favorites
            .iter()
            .chain(self.prefs.recent.iter().filter(|path| !self.favorite(path)))
    }

    pub fn favorite(&self, path: &Path) -> bool {
        self.prefs.favorites.iter().any(|p| p == path)
    }
    pub fn recent(&self, path: &Path) -> bool {
        self.prefs.recent.iter().any(|p| p == path)
    }

    pub fn toggle(&mut self, path: PathBuf) -> bool {
        let old = self.prefs.favorites.clone();
        if self.favorite(&path) {
            self.prefs.favorites.retain(|p| p != &path);
        } else {
            self.prefs.favorites.insert(0, path);
        }
        if self.save() {
            true
        } else {
            self.prefs.favorites = old;
            false
        }
    }

    pub fn record(&mut self, path: &Path) {
        self.prefs.recent.retain(|p| p != path);
        self.prefs.recent.insert(0, path.to_owned());
        self.prefs.recent.truncate(20);
        self.save();
    }

    pub fn editor(&self) -> &str {
        if self.prefs.editor == "system" {
            return "system";
        }
        self.tools
            .iter()
            .find(|t| **t == self.prefs.editor)
            .or_else(|| self.tools.iter().find(|t| t.as_str() != "OpenCode"))
            .map_or("system", String::as_str)
    }

    pub fn set_editor(&mut self, value: &str) -> bool {
        if value != "system" && !self.tools.iter().any(|t| t == value) {
            return false;
        }
        let previous = std::mem::replace(&mut self.prefs.editor, value.into());
        if self.save() {
            true
        } else {
            self.prefs.editor = previous;
            false
        }
    }

    pub fn setting(&self, i18n: &I18n) -> SettingDefinition {
        let mut options = vec![("system".into(), i18n.text(Message::FileManager).into())];
        options.extend(self.tools.iter().map(|t| (t.clone(), t.clone())));
        SettingDefinition {
            plugin: PluginId::Launcher,
            key: "project_editor",
            title: i18n.text(Message::ProjectEditor).into(),
            description: i18n.text(Message::ProjectEditorHelp).into(),
            options,
            selected: self.editor().into(),
        }
    }

    pub fn actions(&self, target: &SearchResult, i18n: &I18n) -> Vec<SearchResult> {
        use CommandAction::*;
        let mut rows = vec![];
        let title = i18n.result_title(&target.title);
        let mut add = |label: String, action| {
            rows.push(SearchResult {
                title: ResultTitle::Menu(label),
                detail: ResultDetail::Literal(title.clone()),
                kind: ResultKind::QuickAction,
                icon_path: None,
                action,
            })
        };
        let project = matches!(target.action, Project(_) | GitWorkspace(_));
        let label = if matches!(target.action, GitWorkspace(_)) {
            i18n.text(Message::GitWorkspace).into()
        } else if project && self.editor() != "system" {
            i18n.open_with(self.editor())
        } else {
            i18n.text(Message::RunDefault).to_owned()
        };
        add(label, target.action.clone());
        match &target.action {
            GitWorkspace(path) | Project(path) | Path(path) | RevealPath(path) => {
                if project {
                    add(
                        i18n.text(if self.favorite(path) {
                            Message::UnstarProject
                        } else {
                            Message::StarProject
                        })
                        .into(),
                        ToggleProject(path.clone()),
                    );
                    use crate::plugin::protocol::GitList::*;
                    if matches!(target.action, GitWorkspace(_)) {
                        let label = if self.editor() == "system" {
                            i18n.text(Message::FileManager).into()
                        } else {
                            i18n.open_with(self.editor())
                        };
                        add(label, Project(path.clone()));
                    } else {
                        add(
                            i18n.text(Message::GitWorkspace).into(),
                            GitWorkspace(path.clone()),
                        );
                    }
                    for list in [Changes, Branches, Commits, Worktrees, Stashes] {
                        add(i18n.git_list(list).into(), BrowseGit(list));
                    }
                }
                for tool in &self.tools {
                    if project && tool == self.editor() {
                        continue;
                    }
                    if tool == "OpenCode"
                        && !matches!(
                            target.kind,
                            ResultKind::Project | ResultKind::Folder | ResultKind::QuickAction
                        )
                    {
                        continue;
                    }
                    add(
                        i18n.open_with(tool),
                        OpenWith {
                            path: path.clone(),
                            tool: tool.clone(),
                            project,
                        },
                    );
                }
                add(
                    i18n.text(Message::Terminal).into(),
                    OpenWith {
                        path: path.clone(),
                        tool: "terminal".into(),
                        project,
                    },
                );
                if !matches!(target.action, RevealPath(_))
                    && (!project || self.editor() != "system")
                {
                    add(
                        i18n.text(Message::FileManager).into(),
                        RevealPath(path.clone()),
                    );
                }
                add(
                    i18n.text(Message::CopyPath).into(),
                    CopyText(path.display().to_string()),
                );
                if let Some(name) = path.file_name() {
                    add(
                        i18n.text(Message::CopyName).into(),
                        CopyText(name.to_string_lossy().into_owned()),
                    );
                }
                if project
                    && let Some((repo, git)) = &self.git
                    && repo == path
                    && let Some(url) = &git.remote
                {
                    add(i18n.text(Message::RemoteRepo).into(), Url(url.clone()));
                    add(
                        i18n.text(Message::GitCopyRemote).into(),
                        CopyText(url.clone()),
                    );
                }
            }
            Application(app) if app.path.is_absolute() => {
                add(
                    i18n.text(Message::FileManager).into(),
                    RevealPath(app.path.clone()),
                );
                add(
                    i18n.text(Message::CopyPath).into(),
                    CopyText(app.path.display().to_string()),
                );
            }
            Url(url) => add(i18n.text(Message::CopyLink).into(), CopyText(url.clone())),
            _ => {}
        }
        rows
    }
}

#[derive(Default, Debug)]
pub struct GitInfo {
    pub branch: String,
    pub ahead: usize,
    pub behind: usize,
    pub changed: usize,
    pub remote: Option<String>,
}

impl GitInfo {
    pub fn read(path: &Path) -> Option<Self> {
        let (status, remote) = platform::project_git_status(path)?;
        Some(Self::parse(&status, remote.as_deref()))
    }

    fn parse(status: &str, remote: Option<&str>) -> Self {
        let mut info = Self::default();
        let mut oid = "";
        for line in status.lines() {
            if let Some(name) = line.strip_prefix("# branch.head ") {
                info.branch = name.to_owned();
            } else if let Some(hash) = line.strip_prefix("# branch.oid ") {
                oid = hash;
            } else if let Some(counts) = line.strip_prefix("# branch.ab ") {
                if let Some((a, b)) = counts.split_once(" -") {
                    info.ahead = a.parse().unwrap_or(0);
                    info.behind = b.parse().unwrap_or(0);
                }
            } else if line.starts_with(['1', '2', 'u', '?']) {
                info.changed += 1;
            }
        }
        if info.branch == "(detached)" {
            info.branch = oid.chars().take(8).collect();
        }
        info.remote = remote.and_then(remote_url);
        info
    }
}

fn remote_url(remote: &str) -> Option<String> {
    let raw = remote.trim().trim_end_matches('/').trim_end_matches(".git");
    let mut url = if let Some(scp) = raw.strip_prefix("git@") {
        let (host, path) = scp.split_once(':')?;
        reqwest::Url::parse(&format!("https://{host}/{path}")).ok()?
    } else {
        reqwest::Url::parse(raw).ok()?
    };
    if !matches!(url.scheme(), "ssh" | "http" | "https") || !url.has_host() {
        return None;
    }
    url.set_username("").ok()?;
    url.set_password(None).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    if url.scheme() == "ssh" {
        url.set_port(None).ok()?;
        return Some(format!("https://{}{}", url.host()?, url.path()));
    }
    Some(url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn git_status_handles_unicode_detached_and_tracking() {
        let info = GitInfo::parse(
            "# branch.head 功能/搜索\n# branch.ab +12 -4\n1 .M filename\n2 R. rename\n? new\nu AA conflict\n",
            Some("git@example.org:team/demo.git"),
        );
        assert_eq!(info.branch, "功能/搜索");
        assert_eq!((info.ahead, info.behind, info.changed), (12, 4, 4));
        assert_eq!(
            info.remote.as_deref(),
            Some("https://example.org/team/demo")
        );
        assert_eq!(
            GitInfo::parse("# branch.oid abcdef123456\n# branch.head (detached)", None).branch,
            "abcdef12"
        );
        assert_eq!(
            remote_url("ssh://git@example.org:2222/team/demo.git").unwrap(),
            "https://example.org/team/demo"
        );
        assert_eq!(
            remote_url("https://user@example.org/team/demo?token=example").unwrap(),
            "https://example.org/team/demo"
        );
        for url in ["file:///tmp/repo", "javascript:noop", "../repo"] {
            assert!(remote_url(url).is_none());
        }
    }

    fn temp(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "jump1-{name}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn local_repository_status() {
        let root = temp("git");
        assert!(GitInfo::read(&root).is_none());
        if let Ok(status) = Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(&root)
            .status()
        {
            assert!(status.success());
            fs::write(root.join("项目 test.txt"), "test").unwrap();
            let git = GitInfo::read(&root).unwrap();
            assert_eq!((git.branch.as_str(), git.changed), ("main", 1));
        }
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn favorites_recents_editor_and_scoped_search_survive_reload() {
        let root = temp("projects");
        let storage = PluginStorage::for_test(root.join("config"));
        let mut projects = Projects::load(Some(&storage));
        projects.tools = vec!["Zed".into(), "WebStorm".into()];
        assert_eq!(projects.editor(), "Zed");
        assert!(projects.set_editor("WebStorm"));
        assert!(!projects.set_editor("missing"));
        let a = root.join("alpha");
        let b = root.join("beta");
        let c = root.join("中文 project");
        for path in [&a, &b, &c] {
            fs::create_dir(path).unwrap();
            fs::write(path.join("Cargo.toml"), []).unwrap();
        }
        projects.record(&b);
        projects.record(&c);
        projects.record(&b);
        assert!(projects.toggle(c.clone()));
        let mut projects = Projects::load(Some(&storage));
        projects.tools = vec!["Zed".into(), "WebStorm".into()];
        assert_eq!(projects.editor(), "WebStorm");
        assert_eq!(projects.preferred().collect::<Vec<_>>(), vec![&c, &b]);
        let run = |query| {
            let mut search = super::super::files::Search::default();
            let mut request = search.start(query, root.clone()).unwrap();
            request.prioritize(&projects);
            request.run().unwrap()
        };
        let results = run("p ");
        assert_eq!(results.results.len(), 3);
        for (row, path) in results.results.iter().zip([&c, &b, &a]) {
            assert!(matches!(&row.action,CommandAction::Project(p) if p==path));
        }
        assert_eq!(run("p ~/alpha/").results.len(), 1);
        let rows = projects.actions(&results.results[0], &I18n::new(crate::i18n::Locale::ZhCn));
        assert!(matches!(&rows[1].action,CommandAction::ToggleProject(p) if p==&c));
        assert!(rows.iter().any(
            |r| matches!(&r.action,CommandAction::OpenWith {tool,project:true,..} if tool=="Zed")
        ));
        assert!(projects.toggle(c.clone()));
        assert!(!Projects::load(Some(&storage)).favorite(&c));
        projects.tools.clear();
        assert_eq!(projects.editor(), "system");
        fs::remove_dir_all(root).unwrap();
    }
}
