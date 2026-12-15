//! Unified-diff parsing into side-by-side rows for the diff view, plus small
//! helpers for jumping between changed regions in the editor.

use std::path::Path;
use std::process::{Command, Stdio};

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::tab::GitLineStatus;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DiffLineKind {
    Context,
    Added,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffLine {
    pub(crate) kind: DiffLineKind,
    /// 1-based line number in the old (HEAD) side, if present.
    pub(crate) old_no: Option<usize>,
    /// 1-based line number in the new (working tree) side, if present.
    pub(crate) new_no: Option<usize>,
    pub(crate) text: String,
}

/// One rendered row of the side-by-side view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DiffRow {
    Header(String),
    Pair {
        left: Option<DiffLine>,
        right: Option<DiffLine>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiffHunk {
    /// Index into `FileDiff::rows` of this hunk's header row.
    pub(crate) start_row: usize,
    /// 1-based first line of the hunk in the new file.
    pub(crate) new_start: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct FileDiff {
    pub(crate) rows: Vec<DiffRow>,
    pub(crate) hunks: Vec<DiffHunk>,
    pub(crate) added: usize,
    pub(crate) removed: usize,
}

impl FileDiff {
    pub(crate) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// Parse `git diff` output for a single file into side-by-side rows.
/// Within a hunk, runs of removed and added lines are paired row by row;
/// context lines appear on both sides.
pub(crate) fn parse_unified_diff(diff: &str) -> FileDiff {
    let mut out = FileDiff::default();
    let mut old_no = 0usize;
    let mut new_no = 0usize;
    let mut in_hunk = false;
    let mut removed: Vec<DiffLine> = Vec::new();
    let mut added: Vec<DiffLine> = Vec::new();

    fn flush(out: &mut FileDiff, removed: &mut Vec<DiffLine>, added: &mut Vec<DiffLine>) {
        let n = removed.len().max(added.len());
        let mut r = removed.drain(..);
        let mut a = added.drain(..);
        for _ in 0..n {
            out.rows.push(DiffRow::Pair {
                left: r.next(),
                right: a.next(),
            });
        }
    }

    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("@@") {
            flush(&mut out, &mut removed, &mut added);
            // @@ -a,b +c,d @@ optional context
            let mut old_start = 0usize;
            let mut new_start = 0usize;
            for tok in rest.split_whitespace().take(2) {
                if let Some(o) = tok.strip_prefix('-') {
                    old_start = o
                        .split(',')
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                } else if let Some(nw) = tok.strip_prefix('+') {
                    new_start = nw
                        .split(',')
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                }
            }
            old_no = old_start;
            new_no = new_start;
            in_hunk = true;
            out.hunks.push(DiffHunk {
                start_row: out.rows.len(),
                new_start,
            });
            out.rows.push(DiffRow::Header(line.to_string()));
            continue;
        }
        if !in_hunk || line.starts_with('\\') {
            continue;
        }
        if let Some(text) = line.strip_prefix('-') {
            removed.push(DiffLine {
                kind: DiffLineKind::Removed,
                old_no: Some(old_no),
                new_no: None,
                text: text.to_string(),
            });
            old_no += 1;
            out.removed += 1;
            continue;
        }
        if let Some(text) = line.strip_prefix('+') {
            added.push(DiffLine {
                kind: DiffLineKind::Added,
                old_no: None,
                new_no: Some(new_no),
                text: text.to_string(),
            });
            new_no += 1;
            out.added += 1;
            continue;
        }
        // Context line: leading space, or an empty line from a blank source line.
        flush(&mut out, &mut removed, &mut added);
        let text = line.strip_prefix(' ').unwrap_or(line).to_string();
        let ctx = DiffLine {
            kind: DiffLineKind::Context,
            old_no: Some(old_no),
            new_no: Some(new_no),
            text,
        };
        out.rows.push(DiffRow::Pair {
            left: Some(ctx.clone()),
            right: Some(ctx),
        });
        old_no += 1;
        new_no += 1;
    }
    flush(&mut out, &mut removed, &mut added);
    out
}

/// A diff where every line of `content` is new (untracked files, or files
/// created after the baseline). `note` goes into the hunk header.
pub(crate) fn all_added_diff(content: &str, note: &str) -> FileDiff {
    let lines: Vec<&str> = content.lines().collect();
    let mut out = FileDiff {
        rows: Vec::with_capacity(lines.len() + 1),
        hunks: Vec::new(),
        added: lines.len(),
        removed: 0,
    };
    out.hunks.push(DiffHunk {
        start_row: 0,
        new_start: 1,
    });
    out.rows.push(DiffRow::Header(format!(
        "@@ -0,0 +1,{} @@ ({note})",
        lines.len()
    )));
    for (i, text) in lines.iter().enumerate() {
        out.rows.push(DiffRow::Pair {
            left: None,
            right: Some(DiffLine {
                kind: DiffLineKind::Added,
                old_no: None,
                new_no: Some(i + 1),
                text: (*text).to_string(),
            }),
        });
    }
    out
}

/// A diff where every line of `content` is gone (a file deleted after the
/// baseline).
fn all_removed_diff(content: &str) -> FileDiff {
    let lines: Vec<&str> = content.lines().collect();
    let mut out = FileDiff {
        rows: Vec::with_capacity(lines.len() + 1),
        hunks: vec![DiffHunk {
            start_row: 0,
            new_start: 1,
        }],
        added: 0,
        removed: lines.len(),
    };
    out.rows.push(DiffRow::Header(format!(
        "@@ -1,{} +0,0 @@ (deleted since baseline)",
        lines.len()
    )));
    for (i, text) in lines.iter().enumerate() {
        out.rows.push(DiffRow::Pair {
            left: Some(DiffLine {
                kind: DiffLineKind::Removed,
                old_no: Some(i + 1),
                new_no: None,
                text: (*text).to_string(),
            }),
            right: None,
        });
    }
    out
}

/// Result of asking git for a file's diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DiffOutcome {
    Diff(FileDiff),
    /// Git reports a change but has no text hunks to show.
    Binary,
    /// Clean, or git unavailable.
    Clean,
    /// A git-ignored file that is not in the baseline snapshot: there is
    /// nothing to compare it with.
    Ignored,
}

/// What the diff view compares the working tree with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DiffBase {
    #[default]
    Head,
    /// The snapshot commit marked with `baseline::mark_baseline`.
    Baseline,
}

impl DiffBase {
    pub(crate) fn label(self) -> &'static str {
        match self {
            DiffBase::Head => "HEAD",
            DiffBase::Baseline => "baseline",
        }
    }

    pub(crate) fn other(self) -> DiffBase {
        match self {
            DiffBase::Head => DiffBase::Baseline,
            DiffBase::Baseline => DiffBase::Head,
        }
    }
}

/// Whole-file content as an all-added diff (or binary / empty).
fn new_file_outcome(file_path: &Path, note: &str) -> DiffOutcome {
    match std::fs::read_to_string(file_path) {
        Ok(content) if content.contains('\0') => DiffOutcome::Binary,
        Ok(content) if !content.is_empty() => DiffOutcome::Diff(all_added_diff(&content, note)),
        Ok(_) => DiffOutcome::Clean,
        // Created and removed again: nothing on disk differs from the base.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => DiffOutcome::Clean,
        Err(_) => DiffOutcome::Binary,
    }
}

pub(crate) fn git_diff_for_file(root: &Path, file_path: &Path, base: DiffBase) -> DiffOutcome {
    match base {
        DiffBase::Head => git_diff_vs_head(root, file_path),
        DiffBase::Baseline => git_diff_vs_baseline(root, file_path),
    }
}

/// Diff of `file_path` against the baseline snapshot. The file is compared
/// with its blob in the snapshot, not through `git diff <commit>`: that form
/// reads the index and shows a file that is still untracked as deleted.
/// A file the snapshot does not hold was created after the mark (all-added),
/// unless git ignores it.
fn git_diff_vs_baseline(root: &Path, file_path: &Path) -> DiffOutcome {
    let rel = file_path.strip_prefix(root).unwrap_or(file_path);
    // `<rev>:./<path>` is relative to the directory git runs in (`root`).
    let blob = format!(
        "{}:./{}",
        crate::baseline::BASELINE_REF,
        rel.to_string_lossy().replace('\\', "/")
    );
    let git = || {
        let mut cmd = Command::new("git");
        cmd.env("LC_ALL", "C")
            .arg("-C")
            .arg(root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        cmd
    };
    let in_baseline = git()
        .args(["rev-parse", "--verify", "-q"])
        .arg(&blob)
        .status()
        .is_ok_and(|s| s.success());
    if !in_baseline {
        // check-ignore: 0 = ignored, 1 = not ignored, anything else = error
        // (for example a path outside the repository).
        let ignored = git()
            .args(["check-ignore", "-q", "--"])
            .arg(rel)
            .status()
            .ok()
            .and_then(|s| s.code());
        return match ignored {
            Some(0) => DiffOutcome::Ignored,
            Some(1) => new_file_outcome(file_path, "new since baseline"),
            _ => DiffOutcome::Clean,
        };
    }
    // Deleted after the mark: `git diff <blob> -- <path>` needs the file, so
    // show the snapshot content as removed.
    if !file_path.exists() {
        let Ok(show) = git().arg("show").arg(&blob).output() else {
            return DiffOutcome::Clean;
        };
        if !show.status.success() {
            return DiffOutcome::Clean;
        }
        if show.stdout.contains(&0) {
            return DiffOutcome::Binary;
        }
        let content = String::from_utf8_lossy(&show.stdout);
        return if content.is_empty() {
            DiffOutcome::Clean
        } else {
            DiffOutcome::Diff(all_removed_diff(&content))
        };
    }
    let output = git()
        .args(["diff", "--no-color", "--no-ext-diff"])
        .arg(&blob)
        .arg("--")
        .arg(rel)
        .output();
    if let Ok(output) = &output
        && output.status.success()
        && !output.stdout.is_empty()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        let diff = parse_unified_diff(&text);
        if !diff.is_empty() {
            return DiffOutcome::Diff(diff);
        }
        if text.contains("Binary files") {
            return DiffOutcome::Binary;
        }
    }
    DiffOutcome::Clean
}

/// Diff of `file_path` against HEAD. Untracked (or staged-new in an unborn
/// repository) files come back as all-added.
fn git_diff_vs_head(root: &Path, file_path: &Path) -> DiffOutcome {
    let rel = file_path.strip_prefix(root).unwrap_or(file_path);
    let output = Command::new("git")
        .env("LC_ALL", "C")
        .arg("-C")
        .arg(root)
        .args(["diff", "--no-color", "--no-ext-diff", "HEAD", "--"])
        .arg(rel)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();
    if let Ok(output) = &output
        && output.status.success()
        && !output.stdout.is_empty()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        let diff = parse_unified_diff(&text);
        if !diff.is_empty() {
            return DiffOutcome::Diff(diff);
        }
        if text.contains("Binary files") {
            return DiffOutcome::Binary;
        }
    }
    let Ok(status) = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain", "--"])
        .arg(rel)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
    else {
        return DiffOutcome::Clean;
    };
    let s = String::from_utf8_lossy(&status.stdout);
    let code = s.trim_start();
    if code.starts_with("??") || code.starts_with('A') {
        return new_file_outcome(file_path, "untracked");
    }
    DiffOutcome::Clean
}

/// Row index of the next (or previous) start of a changed run relative to
/// `from`, using the editor's per-line git status.
pub(crate) fn next_change_row(
    status: &[GitLineStatus],
    from: usize,
    forward: bool,
) -> Option<usize> {
    let is_start = |i: usize| {
        status[i] != GitLineStatus::None && (i == 0 || status[i - 1] == GitLineStatus::None)
    };
    if forward {
        ((from + 1)..status.len()).find(|&i| is_start(i))
    } else {
        (0..from.min(status.len())).rev().find(|&i| is_start(i))
    }
}

/// Truncate `s` to at most `width` display columns, marking the cut with `…`.
pub(crate) fn fit_width(s: &str, width: usize) -> String {
    if s.width() <= width {
        return s.to_string();
    }
    if width == 0 {
        return String::new();
    }
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
        let cw = ch.width().unwrap_or(0);
        if used + cw > width - 1 {
            break;
        }
        out.push(ch);
        used += cw;
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
diff --git a/f.rs b/f.rs
index 1..2 100644
--- a/f.rs
+++ b/f.rs
@@ -1,4 +1,4 @@ fn head() {
 fn a() {}
-fn b() {}
-fn c() {}
+fn b2() {}
 fn d() {}
+fn e() {}
@@ -10,2 +10,1 @@
 x
-y
\\ No newline at end of file
";

    #[test]
    fn parse_pairs_removed_and_added_runs() {
        let d = parse_unified_diff(SAMPLE);
        assert_eq!(d.hunks.len(), 2);
        assert_eq!(d.added, 2);
        assert_eq!(d.removed, 3);
        assert_eq!(d.hunks[0].start_row, 0);
        assert_eq!(d.hunks[0].new_start, 1);
        // header, ctx a, pair(b,b2), pair(c,-), ctx d, pair(-,e)
        assert!(matches!(&d.rows[0], DiffRow::Header(h) if h.starts_with("@@ -1,4 +1,4 @@")));
        match &d.rows[2] {
            DiffRow::Pair {
                left: Some(l),
                right: Some(r),
            } => {
                assert_eq!(
                    (l.kind, l.old_no, l.text.as_str()),
                    (DiffLineKind::Removed, Some(2), "fn b() {}")
                );
                assert_eq!(
                    (r.kind, r.new_no, r.text.as_str()),
                    (DiffLineKind::Added, Some(2), "fn b2() {}")
                );
            }
            other => panic!("unexpected row: {other:?}"),
        }
        match &d.rows[3] {
            DiffRow::Pair {
                left: Some(l),
                right: None,
            } => assert_eq!(l.old_no, Some(3)),
            other => panic!("unexpected row: {other:?}"),
        }
        match &d.rows[4] {
            DiffRow::Pair {
                left: Some(l),
                right: Some(r),
            } => {
                assert_eq!(l.kind, DiffLineKind::Context);
                assert_eq!((l.old_no, r.new_no), (Some(4), Some(3)));
            }
            other => panic!("unexpected row: {other:?}"),
        }
        match &d.rows[5] {
            DiffRow::Pair {
                left: None,
                right: Some(r),
            } => assert_eq!(r.new_no, Some(4)),
            other => panic!("unexpected row: {other:?}"),
        }
        // second hunk: header, ctx, removed; the "\ No newline" marker is skipped
        assert_eq!(d.hunks[1].start_row, 6);
        assert_eq!(d.rows.len(), 9);
    }

    #[test]
    fn all_added_diff_numbers_every_line() {
        let d = all_added_diff("a\nb\n", "untracked");
        assert_eq!(d.added, 2);
        assert_eq!(d.hunks.len(), 1);
        assert_eq!(d.rows.len(), 3);
        match &d.rows[2] {
            DiffRow::Pair {
                left: None,
                right: Some(r),
            } => assert_eq!((r.new_no, r.text.as_str()), (Some(2), "b")),
            other => panic!("unexpected row: {other:?}"),
        }
    }

    #[test]
    fn all_added_diff_of_empty_content_has_no_lines() {
        let d = all_added_diff("", "untracked");
        assert_eq!(d.added, 0);
        assert_eq!(d.rows.len(), 1); // header only; callers treat empty files as clean
    }

    /// The baseline diff shows only what changed after the mark: edits that
    /// were already there (tracked or untracked) are not shown, and a file
    /// created later is all new.
    #[test]
    fn baseline_diff_shows_only_changes_after_the_mark() {
        use crate::baseline::{mark_baseline, tests::init_repo};
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        if init_repo(root).is_none() {
            return;
        }
        let write = |name: &str, text: &str| {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            std::fs::write(&path, text).expect("write");
            path
        };
        // Uncommitted work that exists before the agent starts.
        let tracked = write("tracked.txt", "a\nMINE\nc\n");
        let untracked = write("sub/untracked.txt", "u1\nu2\n");
        let untouched = write("untouched.txt", "same\n");
        write(".gitignore", "*.log\n");
        let ignored = write("build.log", "noise\n");
        mark_baseline(root).expect("mark");

        let base = DiffBase::Baseline;
        // Nothing changed since the mark: pre-existing edits and pre-existing
        // untracked files are clean, though both differ from HEAD.
        assert_eq!(git_diff_for_file(root, &tracked, base), DiffOutcome::Clean);
        assert_eq!(
            git_diff_for_file(root, &untracked, base),
            DiffOutcome::Clean
        );
        assert!(matches!(
            git_diff_for_file(root, &tracked, DiffBase::Head),
            DiffOutcome::Diff(_)
        ));
        assert!(matches!(
            git_diff_for_file(root, &untracked, DiffBase::Head),
            DiffOutcome::Diff(_)
        ));

        // The agent's changes.
        write("tracked.txt", "a\nMINE\nc\nAGENT\n");
        write("sub/untracked.txt", "u1\nAGENT\n");
        let created = write("created.txt", "one\ntwo\n");
        // Glob characters in a name (route files such as `[id].tsx`) are
        // plain path characters here.
        let bracket = write("app/[id].tsx", "x\n");

        let DiffOutcome::Diff(d) = git_diff_for_file(root, &tracked, base) else {
            panic!("tracked file should differ from the baseline");
        };
        assert_eq!((d.added, d.removed), (1, 0), "only the agent's line");
        let DiffOutcome::Diff(head) = git_diff_for_file(root, &tracked, DiffBase::Head) else {
            panic!("tracked file should differ from HEAD");
        };
        assert_eq!((head.added, head.removed), (2, 1), "both edits vs HEAD");

        let DiffOutcome::Diff(d) = git_diff_for_file(root, &untracked, base) else {
            panic!("untracked file should differ from the baseline");
        };
        assert_eq!(
            (d.added, d.removed),
            (1, 1),
            "a modification, not a new file"
        );

        let DiffOutcome::Diff(d) = git_diff_for_file(root, &created, base) else {
            panic!("a file created after the mark is all new");
        };
        assert_eq!((d.added, d.removed), (2, 0));
        assert!(matches!(&d.rows[0], DiffRow::Header(h) if h.contains("new since baseline")));

        assert_eq!(
            git_diff_for_file(root, &untouched, base),
            DiffOutcome::Clean
        );

        let DiffOutcome::Diff(d) = git_diff_for_file(root, &bracket, base) else {
            panic!("a new file with brackets in its name is all new");
        };
        assert_eq!((d.added, d.removed), (1, 0));
        mark_baseline(root).expect("mark again");
        assert_eq!(git_diff_for_file(root, &bracket, base), DiffOutcome::Clean);
        assert_eq!(git_diff_for_file(root, &created, base), DiffOutcome::Clean);
        write("app/[id].tsx", "x\ny\n");
        let DiffOutcome::Diff(d) = git_diff_for_file(root, &bracket, base) else {
            panic!("a changed file with brackets in its name should differ");
        };
        assert_eq!((d.added, d.removed), (1, 0));
        assert_eq!(
            git_diff_for_file(root, &ignored, base),
            DiffOutcome::Ignored
        );
    }

    #[test]
    fn file_created_then_removed_after_baseline_is_clean() {
        use crate::baseline::{mark_baseline, tests::init_repo};
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        if init_repo(root).is_none() {
            return;
        }
        mark_baseline(root).expect("mark");
        let created = root.join("created-then-removed.txt");
        std::fs::write(&created, "temporary\n").expect("write");
        std::fs::remove_file(&created).expect("remove");

        assert_eq!(
            git_diff_for_file(root, &created, DiffBase::Baseline),
            DiffOutcome::Clean
        );
    }

    /// Same as the HEAD diff does for a deleted tracked file: the deletion is
    /// shown, not reported as "no changes".
    #[test]
    fn file_deleted_after_baseline_shows_every_line_removed() {
        use crate::baseline::{mark_baseline, tests::init_repo};
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path();
        if init_repo(root).is_none() {
            return;
        }
        let untracked = root.join("notes.txt");
        std::fs::write(&untracked, "one\ntwo\n").expect("write");
        mark_baseline(root).expect("mark");
        std::fs::remove_file(&untracked).expect("remove");
        std::fs::remove_file(root.join("tracked.txt")).expect("remove");

        for (name, lines) in [("notes.txt", 2), ("tracked.txt", 3)] {
            let DiffOutcome::Diff(d) =
                git_diff_for_file(root, &root.join(name), DiffBase::Baseline)
            else {
                panic!("{name}: a deletion after the mark should be shown");
            };
            assert_eq!((d.added, d.removed), (0, lines), "{name}");
            assert_eq!(d.hunks.len(), 1);
            assert!(matches!(
                &d.rows[1],
                DiffRow::Pair { left: Some(l), right: None } if l.kind == DiffLineKind::Removed
            ));
        }
    }

    #[test]
    fn next_change_row_finds_run_starts_both_ways() {
        use GitLineStatus::{Added as A, Modified as M, None as N};
        let s = [N, A, A, N, N, M, N];
        assert_eq!(next_change_row(&s, 0, true), Some(1));
        assert_eq!(next_change_row(&s, 1, true), Some(5));
        assert_eq!(next_change_row(&s, 5, true), None);
        assert_eq!(next_change_row(&s, 6, false), Some(5));
        assert_eq!(next_change_row(&s, 5, false), Some(1));
        assert_eq!(next_change_row(&s, 1, false), None);
        assert_eq!(next_change_row(&[], 0, true), None);
        assert_eq!(next_change_row(&s, 99, false), Some(5));
    }

    #[test]
    fn fit_width_truncates_with_ellipsis() {
        assert_eq!(fit_width("hello", 10), "hello");
        assert_eq!(fit_width("hello world", 6), "hello…");
        assert_eq!(fit_width("日本語", 4), "日…");
        assert_eq!(fit_width("abc", 0), "");
    }
}
