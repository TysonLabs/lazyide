//! These tests use the real file watcher of the operating system.
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use super::App;

const TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(800);
const STEP: Duration = Duration::from_millis(20);

fn poll(app: &mut App) {
    app.poll_fs_changes().unwrap();
    app.poll_git_results();
    std::thread::sleep(STEP);
}

fn wait_for(app: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    let start = Instant::now();
    while !done(app) {
        assert!(start.elapsed() < TIMEOUT, "timed out waiting for {what}");
        poll(app);
    }
}

/// Poll like the event loop until no refresh ran for `QUIET`.
fn wait_until_quiet(app: &mut App) {
    let start = Instant::now();
    while app.last_fs_refresh.elapsed() < QUIET || app.git_refresh_in_flight {
        assert!(
            start.elapsed() < TIMEOUT,
            "the watcher keeps refreshing with no change on disk"
        );
        poll(app);
    }
}

fn setup() -> (TempDir, App, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    fs::write(&file, "one\n").unwrap();
    fs::create_dir(dir.path().join("sub")).unwrap();
    fs::write(dir.path().join("sub/b.txt"), "b\n").unwrap();
    let mut app = App::new(dir.path().to_path_buf()).unwrap();
    assert!(app.fs_watcher.is_some(), "{}", app.status);
    app.open_file(file.clone()).unwrap();
    wait_until_quiet(&mut app);
    (dir, app, file)
}

fn in_tree(app: &App, name: &str) -> bool {
    app.tree.iter().any(|item| item.name == name)
}

#[test]
fn external_changes_reach_the_tree_and_the_open_file() {
    let (dir, mut app, file) = setup();

    fs::write(&file, "two\n").unwrap();
    wait_for(&mut app, "an external edit", |app| {
        app.active_tab().unwrap().editor.lines()[0] == "two"
    });

    let created = dir.path().join("new.txt");
    fs::write(&created, "n\n").unwrap();
    wait_for(&mut app, "a new file", |app| in_tree(app, "new.txt"));

    fs::rename(&created, dir.path().join("moved.txt")).unwrap();
    wait_for(&mut app, "a rename", |app| {
        in_tree(app, "moved.txt") && !in_tree(app, "new.txt")
    });

    fs::remove_file(&file).unwrap();
    wait_for(&mut app, "a removal", |app| {
        app.tabs.is_empty() && !in_tree(app, "a.txt")
    });
}

#[test]
fn atomic_replace_reloads_the_open_file() {
    let (dir, mut app, file) = setup();
    let temp = dir.path().join("a.txt.tmp");
    fs::write(&temp, "replaced\n").unwrap();
    fs::rename(&temp, &file).unwrap();
    wait_for(&mut app, "an atomic replace", |app| {
        app.active_tab()
            .is_some_and(|tab| tab.editor.lines()[0] == "replaced")
    });
}

#[test]
fn a_refresh_does_not_trigger_another_refresh() {
    let (_dir, mut app, _file) = setup();
    app.fs_refresh_pending = true;
    poll(&mut app);
    assert!(app.last_fs_refresh.elapsed() < QUIET, "no refresh ran");
    let first = app.last_fs_refresh;
    while first.elapsed() < QUIET * 2 {
        poll(&mut app);
    }
    assert_eq!(app.last_fs_refresh, first, "a refresh triggered itself");
}
