//! Diff baseline: a snapshot commit of the working tree, so the diff view can
//! show only what changed after the mark (for example, one agent run).
//!
//! The snapshot is built through a temporary index, so marking never touches
//! the working tree, the real index or the stash list. It holds every tracked
//! and untracked file; ignored files are left out. The ref is per worktree
//! (`refs/worktree/...`): two worktrees of one repository each keep their own
//! baseline, and `git gc` keeps the commit alive.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) const BASELINE_REF: &str = "refs/worktree/lazyide/baseline";

fn git(root: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("-C")
        .arg(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

/// Run a git command; trimmed stdout on success, the first stderr line on
/// failure.
fn run(cmd: &mut Command) -> Result<String, String> {
    let output = cmd.output().map_err(|e| format!("git: {e}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).trim().to_string());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(stderr
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("git command failed")
        .trim()
        .to_string())
}

/// Removes the temporary index (and git's lock file for it) on every exit.
struct TempIndex(PathBuf);

impl Drop for TempIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let mut lock = self.0.clone().into_os_string();
        lock.push(".lock");
        let _ = std::fs::remove_file(lock);
    }
}

pub(crate) fn baseline_exists(root: &Path) -> bool {
    git(root)
        .args(["rev-parse", "--verify", "-q"])
        .arg(format!("{BASELINE_REF}^{{commit}}"))
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// Snapshot the working tree into a commit and point the baseline ref at it.
/// Returns the short commit id.
pub(crate) fn mark_baseline(root: &Path) -> Result<String, String> {
    let temp_name = format!("lazyide-baseline-{}.index", std::process::id());
    // GIT_INDEX_FILE is interpreted after `git -C root` changes directory.
    // Make it absolute so a relative project root is not applied twice.
    let path_root = if root.is_absolute() {
        root.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("current directory: {e}"))?
            .join(root)
    };
    let paths = run(git(root)
        .args(["rev-parse", "--git-path", "index", "--git-path"])
        .arg(&temp_name))
    .map_err(|_| "not a git repository".to_string())?;
    let mut paths = paths.lines().map(|p| {
        let p = PathBuf::from(p);
        if p.is_absolute() {
            p
        } else {
            path_root.join(p)
        }
    });
    let (Some(real_index), Some(temp_path)) = (paths.next(), paths.next()) else {
        return Err("could not locate the git index".to_string());
    };

    let temp = TempIndex(temp_path);
    // Start from the real index so unchanged files keep their cached stat
    // data and are not hashed again. A new repository has no index yet.
    if real_index.exists() {
        std::fs::copy(&real_index, &temp.0).map_err(|e| format!("copy index: {e}"))?;
    }
    run(git(root).env("GIT_INDEX_FILE", &temp.0).args(["add", "-A"]))?;
    let tree = run(git(root).env("GIT_INDEX_FILE", &temp.0).arg("write-tree"))?;

    let mut commit = git(root);
    commit
        // A fixed identity: `commit-tree` fails when user.name is not set.
        .env("GIT_AUTHOR_NAME", "lazyide")
        .env("GIT_AUTHOR_EMAIL", "lazyide@localhost")
        .env("GIT_COMMITTER_NAME", "lazyide")
        .env("GIT_COMMITTER_EMAIL", "lazyide@localhost")
        .args([
            "commit-tree",
            "--no-gpg-sign",
            &tree,
            "-m",
            "lazyide baseline",
        ]);
    // An unborn repository has no HEAD: the snapshot is then a root commit.
    if let Ok(head) = run(git(root).args(["rev-parse", "--verify", "-q", "HEAD^{commit}"])) {
        commit.args(["-p", &head]);
    }
    let sha = run(&mut commit)?;
    run(git(root).args(["update-ref", BASELINE_REF, &sha]))?;
    Ok(sha.chars().take(8).collect())
}

/// Delete the baseline ref. `Ok(false)` when there was none.
pub(crate) fn clear_baseline(root: &Path) -> Result<bool, String> {
    if !baseline_exists(root) {
        return Ok(false);
    }
    run(git(root).args(["update-ref", "-d", BASELINE_REF]))?;
    Ok(true)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;

    /// A repository with one commit holding `tracked.txt`. `None` when git
    /// is not available.
    pub(crate) fn init_repo(root: &Path) -> Option<()> {
        let git = |args: &[&str]| {
            Command::new("git")
                .arg("-C")
                .arg(root)
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(args)
                .output()
                .is_ok_and(|o| o.status.success())
        };
        fs::write(root.join("tracked.txt"), "a\nb\nc\n").expect("write");
        (git(&["init", "-q"]) && git(&["add", "."]) && git(&["commit", "-qm", "init"]))
            .then_some(())
    }

    fn out(root: &Path, args: &[&str]) -> String {
        let o = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .output()
            .expect("git");
        String::from_utf8_lossy(&o.stdout).to_string()
    }

    #[test]
    fn mark_leaves_worktree_index_and_stash_alone() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        if init_repo(root).is_none() {
            return;
        }
        fs::write(root.join("tracked.txt"), "a\nB\nc\n").expect("write");
        fs::write(root.join("staged.txt"), "s\n").expect("write");
        fs::write(root.join("untracked.txt"), "u\n").expect("write");
        fs::write(root.join(".gitignore"), "ignored.txt\n").expect("write");
        fs::write(root.join("ignored.txt"), "i\n").expect("write");
        out(root, &["add", "staged.txt"]);
        let status_before = out(root, &["status", "--porcelain"]);
        let staged_before = out(root, &["diff", "--cached", "--name-only"]);
        assert!(!baseline_exists(root));

        let sha = mark_baseline(root).expect("mark");

        assert_eq!(sha.len(), 8);
        assert!(baseline_exists(root));
        assert_eq!(out(root, &["status", "--porcelain"]), status_before);
        assert_eq!(
            out(root, &["diff", "--cached", "--name-only"]),
            staged_before
        );
        assert_eq!(out(root, &["stash", "list"]), "");
        assert_eq!(
            fs::read_to_string(root.join("tracked.txt")).expect("read"),
            "a\nB\nc\n"
        );
        // Tracked, staged and untracked files are in the snapshot, with their
        // working-tree content; the ignored file is not.
        let files = out(root, &["ls-tree", "-r", "--name-only", BASELINE_REF]);
        assert_eq!(
            files.lines().collect::<Vec<_>>(),
            [".gitignore", "staged.txt", "tracked.txt", "untracked.txt"]
        );
        let blob = out(root, &["show", &format!("{BASELINE_REF}:tracked.txt")]);
        assert_eq!(blob, "a\nB\nc\n");
        // No temporary index is left in the git directory.
        let leftovers: Vec<_> = fs::read_dir(root.join(".git"))
            .expect("read .git")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().starts_with("lazyide-"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn mark_again_replaces_and_clear_removes() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        if init_repo(root).is_none() {
            return;
        }
        let first = mark_baseline(root).expect("mark");
        fs::write(root.join("tracked.txt"), "changed\n").expect("write");
        let second = mark_baseline(root).expect("mark again");
        assert_ne!(first, second);
        assert_eq!(
            out(root, &["show", &format!("{BASELINE_REF}:tracked.txt")]),
            "changed\n"
        );
        assert_eq!(clear_baseline(root), Ok(true));
        assert!(!baseline_exists(root));
        assert_eq!(clear_baseline(root), Ok(false));
    }

    #[test]
    fn mark_works_before_the_first_commit_and_without_identity() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        if !Command::new("git")
            .arg("-C")
            .arg(root)
            .args(["init", "-q"])
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return;
        }
        fs::write(root.join("new.txt"), "n\n").expect("write");
        mark_baseline(root).expect("mark in an unborn repository");
        assert_eq!(
            out(root, &["ls-tree", "-r", "--name-only", BASELINE_REF]).trim(),
            "new.txt"
        );
    }

    #[test]
    fn mark_works_with_a_relative_project_root() {
        let cwd = std::env::current_dir().expect("current directory");
        let tmp = tempfile::Builder::new()
            .prefix("lazyide-baseline-relative-")
            .tempdir_in(&cwd)
            .expect("tempdir in current directory");
        let root = PathBuf::from(tmp.path().file_name().expect("tempdir name"));
        assert!(root.is_relative());
        if init_repo(&root).is_none() {
            return;
        }

        mark_baseline(&root).expect("mark through a relative root");

        assert!(baseline_exists(&root));
        assert_eq!(
            out(&root, &["show", &format!("{BASELINE_REF}:tracked.txt")]),
            "a\nb\nc\n"
        );
    }

    #[test]
    fn mark_outside_a_repository_is_an_error() {
        let tmp = tempfile::tempdir().expect("tempdir");
        // GIT_CEILING_DIRECTORIES is not set here, so only assert when the
        // temp dir really is outside any repository.
        if out(tmp.path(), &["rev-parse", "--git-dir"])
            .trim()
            .is_empty()
        {
            assert_eq!(
                mark_baseline(tmp.path()),
                Err("not a git repository".to_string())
            );
            assert!(!baseline_exists(tmp.path()));
        }
    }
}
