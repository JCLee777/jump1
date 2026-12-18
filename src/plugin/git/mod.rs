//! Repository view and explicit, local-only index and commit operations.
use crate::{
    i18n::{I18n, Message},
    platform,
    plugin::protocol::GitList,
};
use std::{
    io::{ErrorKind, Read},
    path::Path,
    process::Stdio,
};

pub(crate) mod browser;
mod view;
mod window;
pub(crate) use window::open;

enum Failure {
    Message(Message),
    Git(String),
}
impl std::fmt::Debug for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.display(&I18n::new(crate::i18n::Locale::EnUs)))
    }
}
type Result<T> = std::result::Result<T, Failure>;

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == ErrorKind::NotFound {
            Self::Message(Message::GitMissing)
        } else {
            Self::Git(e.to_string())
        }
    }
}

impl Failure {
    fn display(&self, i18n: &I18n) -> String {
        match self {
            Self::Message(m) => i18n.text(*m).into(),
            Self::Git(e) => format!("Git · {e}"),
        }
    }
}

fn run(root: &Path, args: &[&str]) -> Result<Vec<u8>> {
    if !root.join(".git").exists() {
        return Err(Failure::Message(Message::GitNotRepo));
    }
    let output = platform::repository_command(root, args).output()?;
    if !output.status.success() {
        let error = if output.stderr.is_empty() {
            output.stdout
        } else {
            output.stderr
        };
        return Err(Failure::Git(
            String::from_utf8_lossy(&error)
                .trim()
                .chars()
                .take(1200)
                .collect(),
        ));
    }
    Ok(output.stdout)
}

fn text(root: &Path, args: &[&str]) -> Result<String> {
    String::from_utf8(run(root, args)?).map_err(|_| Failure::Message(Message::GitInvalidName))
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    File {
        name: String,
        staged: bool,
        status: char,
    },
    Commit {
        hash: String,
        title: String,
        detail: String,
    },
}

impl Entry {
    fn preview(&self, root: &Path) -> Result<String> {
        if !root.join(".git").exists() {
            return Err(Failure::Message(Message::GitNotRepo));
        }
        let mut args = match self {
            Self::Commit { hash, .. } => vec![
                "show",
                "--format=fuller",
                "--stat",
                "--patch",
                "--diff-merges=first-parent",
                hash.as_str(),
            ],
            Self::File { staged: true, .. } => vec!["diff", "--cached"],
            Self::File { .. } => vec!["diff"],
        };
        args.extend([
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-renames",
        ]);
        let untracked = matches!(self, Self::File { status: '?', .. });
        if let Self::File { name, .. } = self {
            if untracked {
                let kind = root.join(name).symlink_metadata()?.file_type();
                if !kind.is_file() && !kind.is_symlink() {
                    return Err(Failure::Message(Message::GitFailed));
                }
                args.extend(["--no-index", "--", "/dev/null", name]);
            } else {
                args.extend(["--", name]);
            }
        }
        preview_output(root, &args, untracked)
    }
}

// Drain excess output without allocating a full large patch in memory.
const MAX_PATCH: usize = 256 * 1024;
fn preview_output(root: &Path, args: &[&str], allow_difference: bool) -> Result<String> {
    let mut child = platform::repository_command(root, args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut stdout = child.stdout.take().unwrap();
    let mut bytes = vec![];
    let read = stdout
        .by_ref()
        .take((MAX_PATCH + 1) as u64)
        .read_to_end(&mut bytes);
    if bytes.len() > MAX_PATCH || read.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    read?;
    if bytes.len() <= MAX_PATCH
        && !status.success()
        && !(allow_difference && status.code() == Some(1))
    {
        return Err(Failure::Message(Message::GitFailed));
    }
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

#[derive(Debug, Default)]
struct Snapshot {
    branch: String,
    files: Vec<Entry>,
    commits: Vec<Entry>,
    blocked: bool,
}

impl Snapshot {
    fn read(root: &Path) -> Result<Self> {
        let mut state = Self::default();
        let status = text(
            root,
            &[
                "status",
                "--porcelain=v1",
                "--no-renames",
                "-z",
                "--untracked-files=all",
            ],
        )?;
        for record in status.split_terminator('\0') {
            let (xy, name) = record
                .split_at_checked(3)
                .ok_or(Failure::Message(Message::GitFailed))?;
            if xy.contains('U') || matches!(xy, "AA " | "DD ") {
                state.blocked = true;
            }
            for (index, status) in xy.chars().take(2).enumerate() {
                if status == ' ' || (status == '?' && index == 0) {
                    continue;
                }
                state.files.push(Entry::File {
                    name: name.to_owned(),
                    staged: index == 0,
                    status,
                });
            }
        }
        state
            .files
            .sort_by_key(|entry| matches!(entry, Entry::File { staged: false, .. }));
        state.branch = text(root, &["symbolic-ref", "--short", "HEAD"])
            .unwrap_or_default()
            .trim()
            .into();
        if state.branch.is_empty() {
            state.branch = text(root, &["rev-parse", "--short", "HEAD"])?.trim().into();
            state.blocked = true;
        }
        let git_dir = text(root, &["rev-parse", "--absolute-git-dir"])?;
        state.blocked |= [
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
        ]
        .iter()
        .any(|name| Path::new(git_dir.trim_end()).join(name).exists());
        let log = platform::git_items(root, GitList::Commits)?;
        state.commits = Self::parse_log(&log);
        Ok(state)
    }

    fn older(root: &Path, hash: &str, offset: usize) -> Result<Vec<Entry>> {
        let log = run(
            root,
            &[
                "log",
                "--no-show-signature",
                "--no-decorate",
                "--format=%H%x00%as%x00%an%x00%s",
                "-50",
                &format!("--skip={offset}"),
                hash,
                "--",
            ],
        )?;
        Ok(Self::parse_log(&log))
    }

    fn parse_log(log: &[u8]) -> Vec<Entry> {
        let mut commits = Vec::new();
        for line in String::from_utf8_lossy(log).lines() {
            let mut fields = line.splitn(4, '\0');
            if let (Some(hash), Some(date), Some(author), Some(subject)) =
                (fields.next(), fields.next(), fields.next(), fields.next())
            {
                commits.push(Entry::Commit {
                    hash: hash.into(),
                    title: subject.into(),
                    detail: format!("{} · {date} · {author}", hash.get(..8).unwrap_or(hash)),
                });
            }
        }
        commits
    }

    fn staged(&self) -> usize {
        self.files
            .iter()
            .filter(|e| matches!(e, Entry::File { staged: true, .. }))
            .count()
    }
}

fn stage(root: &Path, file: &Entry) -> Result<()> {
    let Entry::File { name, staged, .. } = file else {
        return Err(Failure::Message(Message::GitFailed));
    };
    let current = Snapshot::read(root)?;
    if current.blocked {
        return Err(Failure::Message(Message::GitBlocked));
    }
    if !current.files.contains(file) {
        return Err(Failure::Message(Message::GitStale));
    }
    if name.ends_with('/') {
        return Err(Failure::Message(Message::GitBlocked));
    }
    if !staged {
        run(root, &["add", "--", name])?;
    } else if current.commits.is_empty() {
        run(root, &["rm", "--cached", "--", name])?;
    } else {
        run(root, &["restore", "--staged", "--", name])?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
struct Review {
    branch: String,
    head: Option<String>,
    index: Vec<u8>,
    summary: String,
    patch: String,
    message: String,
}

impl Review {
    fn prepare(root: &Path, message: &str) -> Result<Self> {
        if message.trim().is_empty() {
            return Err(Failure::Message(Message::GitNeedMessage));
        }
        let state = Snapshot::read(root)?;
        if state.blocked {
            return Err(Failure::Message(Message::GitBlocked));
        }
        if state.staged() == 0 {
            return Err(Failure::Message(Message::GitNeedStage));
        }
        let head = state.commits.first().and_then(|e| match e {
            Entry::Commit { hash, .. } => Some(hash.clone()),
            _ => None,
        });
        let index = run(root, &["ls-files", "--stage", "-z"])?;
        let summary = text(
            root,
            &[
                "diff",
                "--cached",
                "--no-ext-diff",
                "--no-textconv",
                "--no-renames",
                "--name-status",
                "--no-color",
                "--ignore-submodules=none",
            ],
        )?;
        if summary.is_empty() {
            return Err(Failure::Message(Message::GitNeedStage));
        }
        let patch = preview_output(
            root,
            &[
                "diff",
                "--cached",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
                "--no-renames",
                "--ignore-submodules=none",
            ],
            false,
        )?;
        Ok(Self {
            patch,
            branch: state.branch,
            head,
            index,
            summary,
            message: message.trim().into(),
        })
    }

    fn commit(&self, root: &Path) -> Result<String> {
        let current = Self::prepare(root, &self.message)?;
        if current.branch != self.branch
            || current.head != self.head
            || current.index != self.index
            || current.summary != self.summary
        {
            return Err(Failure::Message(Message::GitStale));
        }
        run(root, &["commit", "-m", &self.message])?;
        Ok(text(root, &["rev-parse", "--short", "HEAD"])?.trim().into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, process::Command};

    #[test]
    fn review_and_commit_in_isolated_repository() {
        let root = std::env::temp_dir().join(format!(
            "jump1-review-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args(["init", "-q", "-b", "main"])
                .status()
                .unwrap()
                .success()
        );
        for (key, value) in [
            ("user.name", "Jump1 Test"),
            ("user.email", "test@example.invalid"),
            ("commit.gpgsign", "false"),
            ("core.hooksPath", "disabled"),
        ] {
            run(&root, &["config", "--local", key, value]).unwrap();
        }
        let file = "-中文 [1].txt";
        fs::write(root.join(file), "first\n").unwrap();
        let pick = |staged: bool| {
            Snapshot::read(&root).unwrap().files.into_iter().find(|entry| matches!(entry,Entry::File{name,staged:s,..} if *s==staged && name==file)).unwrap()
        };
        assert!(pick(false).preview(&root).unwrap().contains("+first"));
        assert!(Review::prepare(&root, "initial").is_err());
        stage(&root, &pick(false)).unwrap();
        stage(&root, &pick(true)).unwrap();
        assert!(root.join(file).exists());
        stage(&root, &pick(false)).unwrap();
        assert!(Review::prepare(&root, "  ").is_err());
        let first = Review::prepare(&root, "initial").unwrap();
        assert!(first.summary.contains(file));
        first.commit(&root).unwrap();
        let state = Snapshot::read(&root).unwrap();
        assert!(state.files.is_empty());
        assert!(state.commits[0].preview(&root).unwrap().contains("+first"));
        fs::write(root.join(file), "second\n").unwrap();
        stage(&root, &pick(false)).unwrap();
        fs::write(root.join(file), "third\n").unwrap();
        assert!(pick(true).preview(&root).unwrap().contains("+second"));
        assert!(pick(false).preview(&root).unwrap().contains("+third"));
        let old = Review::prepare(&root, "stale").unwrap();
        fs::write(root.join("other"), "external").unwrap();
        run(&root, &["add", "other"]).unwrap();
        assert!(matches!(
            old.commit(&root),
            Err(Failure::Message(Message::GitStale))
        ));
        let review = Review::prepare(&root, "第二次提交\n\nbody").unwrap();
        assert!(review.patch.contains("+second"));
        assert!(!review.patch.contains("+third"));
        assert!(review.summary.contains("other"));
        review.commit(&root).unwrap();
        assert_eq!(Snapshot::older(&root, "HEAD", 1).unwrap(), state.commits);
        assert_eq!(
            text(&root, &["show", &format!("HEAD:{file}")]).unwrap(),
            "second\n"
        );
        assert_eq!(fs::read_to_string(root.join(file)).unwrap(), "third\n");
        stage(&root, &pick(false)).unwrap();
        stage(&root, &pick(true)).unwrap();
        assert_eq!(Snapshot::read(&root).unwrap().staged(), 0);
        run(&root, &["switch", "--detach"]).unwrap();
        assert!(Snapshot::read(&root).unwrap().blocked);
        assert!(stage(&root, &pick(false)).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
