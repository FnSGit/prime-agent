//! The session working directory's git label: the branch name, or `@<short>` for a detached
//! HEAD, read from `<cwd>/.git/HEAD`. Reading is plain filesystem access; the session's poll runs
//! it on a blocking worker so the paint path only ever reads the cached label.

use std::path::{Path, PathBuf};

/// The git label of a working directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GitLabel {
    /// An attached branch (`refs/heads/<name>`).
    Branch(String),
    /// A detached HEAD: `@` and the first seven characters of the commit id.
    Detached(String),
}

impl GitLabel {
    /// The label text the tray shows after its git marker.
    pub(crate) fn text(&self) -> &str {
        match self {
            Self::Branch(name) | Self::Detached(name) => name,
        }
    }
}

/// Read the git label for `cwd`: walks up to the nearest `.git`, resolves a `gitdir:` pointer
/// (worktree / submodule), and parses `HEAD`. `None` outside a repository or when `HEAD` is
/// unreadable.
pub(crate) fn read_git_label(cwd: &Path) -> Option<GitLabel> {
    if !cwd.is_dir() {
        return None;
    }
    let git_dir = find_git_dir(cwd)?;
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    parse_head(&head)
}

fn parse_head(head: &str) -> Option<GitLabel> {
    let head = head.trim();
    if let Some(reference) = head.strip_prefix("ref:") {
        let reference = reference.trim();
        let name = reference.strip_prefix("refs/heads/").unwrap_or(reference);
        return (!name.is_empty()).then(|| GitLabel::Branch(name.to_string()));
    }
    (head.len() >= 4 && head.chars().all(|c| c.is_ascii_hexdigit())).then(|| {
        let short: String = head.chars().take(7).collect();
        GitLabel::Detached(format!("@{short}"))
    })
}

fn find_git_dir(start: &Path) -> Option<PathBuf> {
    let mut dir = start;
    loop {
        let dot_git = dir.join(".git");
        if dot_git.is_dir() {
            return Some(dot_git);
        }
        if dot_git.is_file() {
            return gitdir_pointer(&dot_git, dir);
        }
        dir = dir.parent()?;
    }
}

/// A worktree or submodule `.git` file holds `gitdir: <path>`; a relative target resolves
/// against the directory that holds the file.
fn gitdir_pointer(file: &Path, dir: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(file).ok()?;
    let target = text.lines().next()?.trim().strip_prefix("gitdir:")?.trim();
    if target.is_empty() {
        return None;
    }
    let path = PathBuf::from(target);
    Some(if path.is_absolute() {
        path
    } else {
        dir.join(path)
    })
}

#[cfg(test)]
mod tests {
    use super::{read_git_label, GitLabel};

    fn repo_with_head(dir: &std::path::Path, head: &str) {
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::write(dir.join(".git").join("HEAD"), head).unwrap();
    }

    #[test]
    fn reads_the_branch_from_head() {
        let repo = tempfile::tempdir().unwrap();
        repo_with_head(repo.path(), "ref: refs/heads/blunt/dev\n");
        assert_eq!(
            read_git_label(repo.path()),
            Some(GitLabel::Branch("blunt/dev".to_string()))
        );
    }

    #[test]
    fn reads_a_detached_head_as_a_short_commit() {
        let repo = tempfile::tempdir().unwrap();
        repo_with_head(repo.path(), "0123456789abcdef0123456789abcdef01234567\n");
        assert_eq!(
            read_git_label(repo.path()),
            Some(GitLabel::Detached("@0123456".to_string()))
        );
    }

    #[test]
    fn walks_up_from_a_subdirectory() {
        let repo = tempfile::tempdir().unwrap();
        repo_with_head(repo.path(), "ref: refs/heads/main\n");
        let subdir = repo.path().join("crates").join("pa-tui");
        std::fs::create_dir_all(&subdir).unwrap();
        assert_eq!(
            read_git_label(&subdir),
            Some(GitLabel::Branch("main".to_string()))
        );
    }

    #[test]
    fn resolves_a_gitdir_pointer_for_worktrees() {
        let worktree = tempfile::tempdir().unwrap();
        let gitdir = tempfile::tempdir().unwrap();
        std::fs::write(
            gitdir.path().join("HEAD"),
            "ref: refs/heads/feature/worktree\n",
        )
        .unwrap();
        std::fs::write(
            worktree.path().join(".git"),
            format!("gitdir: {}\n", gitdir.path().display()),
        )
        .unwrap();
        assert_eq!(
            read_git_label(worktree.path()),
            Some(GitLabel::Branch("feature/worktree".to_string()))
        );
    }

    #[test]
    fn resolves_a_relative_gitdir_pointer() {
        let repo = tempfile::tempdir().unwrap();
        let gitdir = repo.path().join(".git").join("worktrees").join("wt");
        std::fs::create_dir_all(&gitdir).unwrap();
        std::fs::write(gitdir.join("HEAD"), "ref: refs/heads/wt\n").unwrap();
        let worktree = repo.path().join("wt");
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(worktree.join(".git"), "gitdir: ../.git/worktrees/wt\n").unwrap();
        assert_eq!(
            read_git_label(&worktree),
            Some(GitLabel::Branch("wt".to_string()))
        );
    }

    #[test]
    fn outside_a_repository_there_is_no_label() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read_git_label(dir.path()), None);
        // A cwd that no longer exists reads no label either.
        assert_eq!(read_git_label(&dir.path().join("missing")), None);
    }

    #[test]
    fn a_malformed_head_has_no_label() {
        let repo = tempfile::tempdir().unwrap();
        repo_with_head(repo.path(), "ref: \n");
        assert_eq!(read_git_label(repo.path()), None);
        repo_with_head(repo.path(), "not-a-commit\n");
        assert_eq!(read_git_label(repo.path()), None);
        repo_with_head(repo.path(), "\n");
        assert_eq!(read_git_label(repo.path()), None);
    }
}
