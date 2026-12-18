//! Searchable local Git lists.
use crate::{
    i18n::{I18n, Message},
    platform,
    plugin::protocol::{
        CommandAction, GitList, ResultDetail, ResultKind, ResultTitle, SearchResult,
    },
};
use std::path::Path;

pub struct Browser {
    pub list: GitList,
    pub items: Result<Vec<Item>, Message>,
    pub copied: bool,
}

pub struct Item {
    title: String,
    detail: String,
    action: CommandAction,
}

impl Browser {
    pub fn rows(&self, filter: &str) -> Vec<SearchResult> {
        let Ok(items) = &self.items else {
            return vec![];
        };
        items.iter().filter(|item| {
            filter.is_empty() || item.title.to_lowercase().contains(filter)
                || item.detail.to_lowercase().contains(filter)
                || matches!(&item.action, CommandAction::CopyText(hash) if hash.contains(filter))
        })
            .take(100).map(|item| SearchResult {
                title: ResultTitle::Menu(item.title.clone()),
                detail: ResultDetail::Literal(item.detail.clone()),
                kind: ResultKind::Git,
                icon_path: None, action: item.action.clone(),
            }).collect()
    }

    pub fn empty(&self) -> Message {
        match &self.items {
            Err(message) => *message,
            Ok(rows) if rows.is_empty() => match self.list {
                GitList::Changes => Message::GitClean,
                GitList::Stashes => Message::GitNoStash,
                _ => Message::GitEmpty,
            },
            _ => Message::EmptyResults,
        }
    }

    pub fn hint(&self, i18n: &I18n) -> &'static str {
        i18n.text(match self.list {
            GitList::Changes => Message::GitChangesHint,
            GitList::Worktrees => Message::GitWorktreeHint,
            GitList::Branches => Message::GitBranchHint,
            GitList::Commits | GitList::Stashes => Message::GitHashHint,
        })
    }
}

pub fn load(root: &Path, list: GitList) -> Result<Vec<Item>, Message> {
    if !root.join(".git").exists() {
        return Err(Message::GitNotRepo);
    }
    let data = platform::git_items(root, list).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            Message::GitMissing
        } else {
            Message::GitFailed
        }
    })?;
    let text = String::from_utf8_lossy(&data);
    Ok(match list {
        GitList::Changes => changes(root, &text),
        GitList::Worktrees => text
            .split("\0\0")
            .filter_map(|record| {
                let mut fields = record.split('\0');
                let path = fields.next()?.strip_prefix("worktree ")?;
                let mut label = String::new();
                for field in fields {
                    if let Some(hash) = field.strip_prefix("HEAD ") {
                        label = hash.chars().take(10).collect();
                    }
                    if let Some(branch) = field.strip_prefix("branch refs/heads/") {
                        label = branch.into();
                    }
                    if field == "bare" || field.starts_with("prunable") {
                        return None;
                    }
                }
                Some(Item {
                    title: label,
                    detail: path.into(),
                    action: CommandAction::Project(path.into()),
                })
            })
            .collect(),
        GitList::Branches | GitList::Commits | GitList::Stashes => text
            .lines()
            .filter_map(|line| {
                let mut parts = line.splitn(4, '\0');
                let (first, second, third, subject) =
                    (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
                if list == GitList::Branches {
                    Some(Item {
                        title: format!("{first} {second}"),
                        detail: format!("{third} · {subject}"),
                        action: CommandAction::CopyText(second.into()),
                    })
                } else {
                    Some(Item {
                        title: subject.into(),
                        detail: format!("{} · {second} · {third}", first.get(..10)?),
                        action: CommandAction::CopyText(first.into()),
                    })
                }
            })
            .collect(),
    })
}

fn changes(root: &Path, text: &str) -> Vec<Item> {
    let mut fields = text.split_terminator('\0');
    let mut items = vec![];
    while let Some(record) = fields.next() {
        let Some((xy, name)) = record.split_at_checked(3) else {
            continue;
        };
        let status = xy
            .chars()
            .take(2)
            .map(|c| if c == ' ' { '·' } else { c })
            .collect::<String>();
        let label = if xy.contains(['R', 'C']) {
            format!("{} → {name}", fields.next().unwrap_or_default())
        } else {
            name.to_string()
        };
        let path = root.join(name);
        let location = if xy.contains('D') && !path.exists() {
            path.ancestors()
                .skip(1)
                .find(|p| p.is_dir())
                .unwrap_or(root)
                .to_owned()
        } else {
            path
        };
        items.push(Item {
            title: format!("{status}   {label}"),
            detail: location.display().to_string(),
            action: CommandAction::RevealPath(location),
        });
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use GitList::*;
    use std::{fs, process::Command};

    #[test]
    fn browse_local_repository_without_changing_it() {
        let root = std::env::temp_dir().join(format!(
            "jump1-git-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        fs::create_dir(&root).unwrap();
        assert!(matches!(load(&root, Changes), Err(Message::GitNotRepo)));
        let git = |args: &[&str]| {
            let output = Command::new("git")
                .current_dir(&root)
                .args([
                    "-c",
                    "user.name=Jump1 Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=disabled",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            output.stdout
        };
        git(&["init", "-q", "-b", "main"]);
        for list in [Commits, Branches, Changes, Stashes] {
            assert!(load(&root, list).ok().unwrap().is_empty());
        }
        fs::write(root.join("old name"), "old").unwrap();
        fs::write(root.join("deleted"), "file").unwrap();
        git(&["add", "."]);
        git(&["commit", "-qm", "中文 subject"]);
        git(&["branch", "feature/demo"]);
        fs::write(root.join("old name"), "stashed").unwrap();
        git(&["stash", "push", "-qm", "temp"]);
        git(&["mv", "old name", "新 名称"]);
        fs::remove_file(root.join("deleted")).unwrap();
        fs::write(root.join("untracked file"), "new").unwrap();
        let before = git(&["status", "--porcelain"]);
        let changes = load(&root, Changes).ok().unwrap();
        assert_eq!(changes.len(), 3);
        assert!(changes.iter().any(|i| i.title.contains("old name → 新 名称") && matches!(&i.action,CommandAction::RevealPath(p) if p == &root.join("新 名称"))));
        assert!(changes.iter().any(|i| i.title.contains("deleted")
            && matches!(&i.action,CommandAction::RevealPath(p) if p == &root)));
        let branches = load(&root, Branches).ok().unwrap();
        assert_eq!(branches.len(), 2);
        assert!(matches!(&branches[0].action,CommandAction::CopyText(s) if s == "main"));
        let log = load(&root, Commits).ok().unwrap();
        assert_eq!(log[0].title, "中文 subject");
        let hash = String::from_utf8(git(&["rev-parse", "HEAD"])).unwrap();
        assert!(matches!(&log[0].action,CommandAction::CopyText(s) if s == hash.trim()));
        assert!(load(&root, Stashes).ok().unwrap()[0].title.contains("temp"));
        assert_eq!(load(&root, Worktrees).ok().unwrap()[0].title, "main");
        assert_eq!(before, git(&["status", "--porcelain"]));
        fs::remove_dir_all(root).unwrap();
    }
}
