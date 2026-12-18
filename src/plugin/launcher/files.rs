//! On-demand filename search. No persistent index or file contents.
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use crate::plugin::protocol::{CommandAction, ResultDetail, ResultKind, ResultTitle, SearchResult};

const MAX_RESULTS: usize = 50;
const MAX_ENTRIES: usize = 120_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Files,
    Folders,
    Projects,
    Repositories,
}

pub struct Request {
    mode: Mode,
    root: PathBuf,
    needle: String,
    preferred: Vec<PathBuf>,
    scoped: bool,
    cancelled: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct Search {
    pending: Option<Arc<AtomicBool>>,
    pub results: Vec<SearchResult>,
    pub partial: bool,
}

impl Drop for Search {
    fn drop(&mut self) {
        if let Some(flag) = &self.pending {
            flag.store(true, Ordering::Relaxed);
        }
    }
}

impl Search {
    pub fn start(&mut self, query: &str, home: PathBuf) -> Option<Request> {
        let (prefix, term) = query
            .trim_start()
            .split_once(char::is_whitespace)
            .unwrap_or((query.trim(), ""));
        if !prefix.eq_ignore_ascii_case("git") && !query.trim_start().contains(char::is_whitespace)
        {
            return None;
        }
        let mode = match prefix.to_ascii_lowercase().as_str() {
            "f" => Mode::Files,
            "d" => Mode::Folders,
            "p" => Mode::Projects,
            "git" => Mode::Repositories,
            _ => return None,
        };
        let term = term.trim();
        let (root, needle) = match term.rfind(std::path::is_separator) {
            Some(index) => {
                let (dir, name) = term.split_at(index + 1);
                let dir = dir
                    .strip_prefix("~/")
                    .or_else(|| dir.strip_prefix("~\\"))
                    .unwrap_or(dir);
                (home.join(dir), name)
            }
            None => (home, term),
        };
        let cancelled = Arc::new(AtomicBool::new(false));
        self.pending = Some(cancelled.clone());
        Some(Request {
            mode,
            root,
            needle: needle.to_lowercase(),
            preferred: vec![],
            scoped: term.contains(std::path::is_separator),
            cancelled,
        })
    }

    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    pub fn finish(&mut self, request: &Request, results: Search) {
        if self
            .pending
            .as_ref()
            .is_some_and(|flag| Arc::ptr_eq(flag, &request.cancelled))
        {
            *self = results;
        }
    }
}

const MARKERS: &[(&str, &str)] = &[
    ("Cargo.toml", "Rust"),
    ("go.mod", "Go"),
    ("pom.xml", "Java"),
    ("build.gradle.kts", "Gradle"),
    ("build.gradle", "Gradle"),
    ("pyproject.toml", "Python"),
    ("requirements.txt", "Python"),
    ("package.json", "Node.js"),
    ("Package.swift", "Swift"),
    (".git", "Git"),
];

fn excluded(name: &str) -> bool {
    name.starts_with('.')
        || name.ends_with(".app")
        || matches!(
            name,
            "Library"
                | "AppData"
                | "node_modules"
                | "target"
                | "__pycache__"
                | "venv"
                | "vendor"
                | "dist"
                | "build"
        )
}

impl Request {
    pub fn prioritize(&mut self, projects: &super::projects::Projects) {
        if matches!(self.mode, Mode::Projects | Mode::Repositories) {
            self.preferred = projects
                .preferred()
                .filter(|p| !self.scoped || p.starts_with(&self.root))
                .cloned()
                .collect();
        }
    }
    pub fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    pub fn run(&self) -> Option<Search> {
        let mut queue = VecDeque::from([self.root.clone()]);
        let mut preferred = self
            .preferred
            .iter()
            .filter(|p| p.is_absolute() && p.is_dir());
        let mut hits = Vec::new();
        let mut visited = 0;
        let mut partial = false;
        'walk: loop {
            // Saved projects outside the scope of the home scan contribute only their own marker.
            let saved = preferred.next();
            let Some(dir) = saved.cloned().or_else(|| queue.pop_front()) else {
                break;
            };
            if self.cancelled() {
                return None;
            }
            let Ok(entries) = fs::read_dir(&dir) else {
                partial = true;
                continue;
            };
            let mut marker = None;
            for entry in entries {
                if self.cancelled() {
                    return None;
                }
                visited += 1;
                if visited > MAX_ENTRIES {
                    partial = true;
                    break 'walk;
                }
                let Ok(entry) = entry else {
                    partial = true;
                    continue;
                };
                let name = entry.file_name();
                let name = name.to_string_lossy();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_symlink() {
                    continue;
                }
                if (self.mode == Mode::Projects
                    || (self.mode == Mode::Repositories && name == ".git"))
                    && (kind.is_file() || name == ".git")
                    && let Some(i) = MARKERS.iter().position(|(file, _)| *file == name)
                {
                    marker = Some(marker.map_or(i, |old: usize| old.min(i)));
                }
                if name.starts_with('.') {
                    continue;
                }
                if saved.is_none() && kind.is_dir() && !excluded(&name) {
                    queue.push_back(entry.path());
                }
                if (self.mode == Mode::Files && kind.is_file())
                    || (self.mode == Mode::Folders && kind.is_dir())
                {
                    self.consider(&mut hits, &name, || entry.path(), None);
                }
            }
            if (saved.is_some() || !self.preferred.contains(&dir))
                && let Some(index) = marker
                && let Some(name) = dir.file_name()
            {
                self.consider(
                    &mut hits,
                    &name.to_string_lossy(),
                    || dir.clone(),
                    Some(MARKERS[index].1),
                );
            }
        }
        hits.sort_unstable();
        partial |= hits.len() > MAX_RESULTS;
        let results = hits
            .into_iter()
            .take(MAX_RESULTS)
            .map(|(_, _, _, path, project)| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                SearchResult {
                    title: ResultTitle::Instant(match project {
                        Some(lang) => format!("{name} · {lang}"),
                        None => name.into_owned(),
                    }),
                    detail: ResultDetail::Literal(path.display().to_string()),
                    kind: match self.mode {
                        Mode::Projects | Mode::Repositories => ResultKind::Project,
                        Mode::Files => ResultKind::File,
                        Mode::Folders => ResultKind::Folder,
                    },
                    icon_path: None,
                    action: if self.mode == Mode::Repositories {
                        CommandAction::GitWorkspace(path)
                    } else if project.is_some() {
                        CommandAction::Project(path)
                    } else {
                        CommandAction::Path(path)
                    },
                }
            })
            .collect();
        Some(Search {
            results,
            partial,
            pending: None,
        })
    }

    fn consider(
        &self,
        hits: &mut Vec<Hit>,
        name: &str,
        path: impl FnOnce() -> PathBuf,
        project: Option<&'static str>,
    ) {
        let lower = name.to_lowercase();
        if let Some(pos) = lower.find(&self.needle) {
            let rank = if lower == self.needle {
                0
            } else if pos == 0 {
                1
            } else {
                2
            };
            let path = path();
            let preference = self
                .preferred
                .iter()
                .position(|p| p == &path)
                .unwrap_or(usize::MAX);
            hits.push((rank, preference, lower, path, project));
            if hits.len() >= MAX_RESULTS * 2 {
                hits.sort_unstable();
                hits.truncate(MAX_RESULTS + 1);
            }
        }
    }
}

type Hit = (u8, usize, String, PathBuf, Option<&'static str>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_files_folders_projects_and_scoped_names() {
        let home = std::env::temp_dir().join(format!(
            "jump1-search-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        let repo = home.join("Dev Folder/Jump1");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("node_modules/demo")).unwrap();
        for path in [
            "Cargo.toml",
            "node_modules/demo/package.json",
            "需求.pdf",
            "旧需求.pdf",
            ".secret.pdf",
        ] {
            fs::write(repo.join(path), []).unwrap();
        }
        let run = |query| {
            let mut search = Search::default();
            let request = search.start(query, home.clone()).unwrap();
            let result = request.run().unwrap();
            search.finish(&request, result);
            assert!(!search.pending());
            search
        };
        let files = run("f 需求.PDF");
        assert_eq!(files.results.len(), 2);
        assert!(
            matches!(&files.results[0].action, CommandAction::Path(p) if *p == repo.join("需求.pdf"))
        );
        assert_eq!(run("d jump").results.len(), 1);
        assert!(run("f jump").results.is_empty());
        let projects = run("p ~/Dev Folder/");
        assert_eq!(projects.results.len(), 1);
        assert!(
            matches!(&projects.results[0].title, ResultTitle::Instant(title) if title == "Jump1 · Rust")
        );
        assert_eq!(run("p JUMP").results.len(), 1);
        fs::create_dir_all(home.join("no-git")).unwrap();
        fs::write(home.join("no-git/Cargo.toml"), []).unwrap();
        assert_eq!(run("git").results.len(), 1);
        assert!(
            matches!(&run("git jump").results[0].action,CommandAction::GitWorkspace(p) if p==&repo)
        );
        assert!(run("f ~/missing/demo").partial);
        for i in 0..120 {
            fs::write(repo.join(format!("item-{i}")), []).unwrap();
        }
        let many = run("f item");
        assert_eq!(many.results.len(), MAX_RESULTS);
        assert!(many.partial);
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn superseded_queries_cannot_replace_current_results() {
        let mut launcher = super::super::LauncherPlugin::load(None);
        launcher.set_query("f old".into());
        let first = launcher.begin_search().unwrap();
        launcher.set_query("d new".into());
        let _new = launcher.begin_search().unwrap();
        assert!(first.run().is_none());
        launcher
            .files
            .as_mut()
            .unwrap()
            .finish(&first, Search::default());
        assert!(launcher.files.as_ref().unwrap().pending());
        launcher.clear_query();
        assert!(launcher.files.is_none());
        launcher.set_query("f".into());
        assert!(launcher.begin_search().is_none());
        launcher.web_searches().borrow_mut()[0].prefix = "f".into();
        launcher.set_query("f web".into());
        assert!(launcher.begin_search().is_none());
        assert_eq!(launcher.results()[0].kind, ResultKind::Web);
    }
}
