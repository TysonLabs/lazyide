use std::fs;
use std::path::Path;

use crate::{
    keybinds::KeyAction,
    resolve_startup_path,
    syntax::SyntaxLang,
    types::{CommandAction, Focus},
};

// Keep the single-file/directory regression cases alongside multi-file tests.
fn startup_app(path: Option<&Path>, cwd: &Path) -> std::io::Result<crate::app::App> {
    crate::startup_app(path.as_slice(), false, cwd)
}

#[test]
fn explicit_directories_open_projects() {
    let dir = tempfile::tempdir().unwrap();
    let child = dir.path().join("project");
    fs::create_dir(&child).unwrap();
    for (argument, expected) in [
        (Some(Path::new(".")), dir.path()),
        (Some(Path::new("project")), child.as_path()),
        (Some(child.as_path()), child.as_path()),
    ] {
        let (root, file) = resolve_startup_path(argument, dir.path()).unwrap();
        assert_eq!(root, expected);
        assert!(file.is_none());
        let app = startup_app(argument, dir.path()).unwrap();
        // Compare the spelling: Path equality ignores a trailing `/.`.
        assert_eq!(app.root.as_os_str(), expected.as_os_str());
        assert!(app.tabs.is_empty());
        assert_eq!(app.focus, Focus::Tree);
        assert!(app.files_view_open);
    }
}

#[test]
fn blank_start_does_not_read_the_directory_until_files_are_shown() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "x\n").unwrap();
    let mut app = crate::startup_blank(dir.path().to_path_buf());
    assert_eq!(app.tabs.len(), 1);
    assert!(app.active_tab().unwrap().untitled);
    assert_eq!(app.focus, Focus::Editor);
    assert!(!app.files_view_open);
    assert!(app.tree.is_empty());
    assert!(app.fs_watcher.is_none());
    assert!(app.status.contains("lazyide ."), "{}", app.status);
    // The event loop polls continuously; polling alone must not load it.
    app.poll_fs_changes().unwrap();
    assert!(app.tree.is_empty());

    app.toggle_files_view().unwrap();
    assert!(app.files_view_open);
    assert!(app.fs_watcher.is_some());
    assert!(app.tree.iter().any(|item| item.name == "a.txt"));
    assert_eq!(app.focus, Focus::Editor);

    // Later toggles keep the loaded workspace instead of reading it again.
    app.fs_watcher = None;
    app.toggle_files_view().unwrap();
    assert!(!app.files_view_open);
    app.toggle_files_view().unwrap();
    assert!(app.files_view_open);
    assert!(app.fs_watcher.is_none());
}

#[test]
fn blank_start_tree_actions_do_not_bypass_the_deferred_load() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.txt"), "x\n").unwrap();
    let mut app = crate::startup_blank(dir.path().to_path_buf());

    app.run_key_action(KeyAction::RefreshTree).unwrap();
    app.run_command_action(CommandAction::RefreshTree).unwrap();
    app.run_key_action(KeyAction::TreeExpandAll).unwrap();
    app.run_key_action(KeyAction::TreeCollapseAll).unwrap();
    app.run_key_action(KeyAction::TreeExpandRecursive).unwrap();
    app.run_key_action(KeyAction::TreeCollapseRecursive)
        .unwrap();
    app.run_key_action(KeyAction::NewFile).unwrap();

    assert!(app.tree.is_empty());
    assert!(!app.workspace_loaded);
    assert!(app.fs_watcher.is_none());
    assert!(!dir.path().join("new_file_1.txt").exists());
    assert!(app.status.contains("Show files first"), "{}", app.status);
}

#[test]
fn blank_start_saves_relative_names_without_overwriting() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("taken.txt"), "keep\n").unwrap();
    let mut app = crate::startup_blank(dir.path().to_path_buf());
    app.handle_paste("note".into());
    assert!(app.save_untitled_as("taken.txt".into(), false).is_err());
    assert!(app.active_tab().unwrap().untitled);
    app.save_untitled_as("note.txt".into(), false).unwrap();
    app.poll_fs_changes().unwrap();
    let read = |name| fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(read("taken.txt"), "keep\n");
    assert_eq!(read("note.txt"), "note\n");
    assert!(app.fs_watcher.is_none());
}

#[test]
fn failed_workspace_load_keeps_files_hidden_and_can_be_retried() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("gone");
    let mut app = crate::startup_blank(root.clone());
    assert!(app.toggle_files_view().is_err());
    assert!(!app.files_view_open);
    fs::create_dir(&root).unwrap();
    app.toggle_files_view().unwrap();
    assert!(app.files_view_open);
    assert!(app.fs_watcher.is_some());
}

#[test]
fn new_buffer_opens_the_directory_with_a_focused_untitled_tab() {
    let dir = tempfile::tempdir().unwrap();
    let child = dir.path().join("project");
    fs::create_dir(&child).unwrap();
    for (argument, expected) in [
        (None, dir.path()),
        (Some(Path::new("project")), child.as_path()),
    ] {
        let app = crate::startup_new_buffer(argument, dir.path()).unwrap();
        assert_eq!(app.root, expected);
        assert!(app.files_view_open);
        assert_eq!(app.tabs.len(), 1);
        assert!(app.active_tab().unwrap().untitled);
        assert_eq!(app.focus, Focus::Editor);
        assert!(app.open_path().is_none());
    }
    let file = dir.path().join("notes.md");
    fs::write(&file, "x\n").unwrap();
    let err = crate::startup_new_buffer(Some(&file), dir.path())
        .err()
        .unwrap();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    assert!(crate::startup_new_buffer(Some(Path::new("missing")), dir.path()).is_err());
}

#[test]
fn relative_and_absolute_files_resolve_to_their_parent_directory() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("src")).unwrap();
    let file = dir.path().join("src/main.c");
    fs::write(&file, "int main(void) { return 0; }\n").unwrap();
    for argument in [Path::new("src/main.c"), file.as_path()] {
        let (root, opened) = resolve_startup_path(Some(argument), dir.path()).unwrap();
        assert_eq!(root, file.parent().unwrap());
        assert_eq!(opened.as_deref(), Some(file.as_path()));
        assert!(root.is_absolute());
    }
}

#[test]
fn startup_file_opens_a_regular_active_tab_and_focuses_the_editor() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("README.md");
    fs::write(&file, "# Hello\nStartup file editing\n").unwrap();
    let app = startup_app(Some(Path::new("README.md")), dir.path()).unwrap();
    assert_eq!(app.root, dir.path());
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.active_tab, 0);
    assert_eq!(app.focus, Focus::Editor);
    let tab = app.active_tab().unwrap();
    assert_eq!(tab.path, file);
    assert_eq!(tab.editor.lines()[0], "# Hello");
    assert_eq!(tab.syntax_lang(), SyntaxLang::Markdown);
    assert!(!tab.is_preview);
    assert!(!tab.dirty);
    assert!(app.tree.iter().any(|item| item.path == file));
}

#[test]
fn startup_paths_preserve_spaces_unicode_and_relative_components() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("notes")).unwrap();
    let file = dir.path().join("项目 notes.md");
    fs::write(&file, "# café 🚀\n").unwrap();
    for name in ["项目 notes.md", "./项目 notes.md", "notes/../项目 notes.md"] {
        let app = startup_app(Some(Path::new(name)), dir.path()).unwrap();
        let tab = app.active_tab().unwrap();
        assert!(tab.path.is_absolute());
        assert_eq!(
            tab.path.canonicalize().unwrap(),
            file.canonicalize().unwrap()
        );
        assert_eq!(tab.editor.lines()[0], "# café 🚀");
        assert_eq!(
            app.root.canonicalize().unwrap(),
            dir.path().canonicalize().unwrap()
        );
    }
}

#[test]
fn missing_paths_are_errors_and_do_not_create_files() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing.txt");
    let err = resolve_startup_path(Some(&missing), dir.path()).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert!(err.to_string().contains("Cannot open"));
    assert!(startup_app(Some(&missing), dir.path()).is_err());
    assert!(!missing.exists());
}

#[test]
fn startup_notebook_uses_the_existing_notebook_projection() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("example.ipynb");
    fs::write(&file, include_str!("notebook/testdata/v44_no_ids.ipynb")).unwrap();
    let app = startup_app(Some(&file), dir.path()).unwrap();
    let tab = app.active_tab().unwrap();
    assert!(tab.is_notebook());
    assert!(
        tab.editor
            .lines()
            .iter()
            .any(|line| line.starts_with("# %%"))
    );
    assert_eq!(app.focus, Focus::Editor);
}

#[test]
fn startup_binary_keeps_existing_rejection_and_does_not_open_an_editable_tab() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("binary.dat");
    fs::write(&file, b"binary\0data").unwrap();
    let app = startup_app(Some(&file), dir.path()).unwrap();
    assert!(app.tabs.is_empty());
    assert_eq!(app.focus, Focus::Tree);
    assert!(app.status.contains("Cannot open binary file"));
    assert_eq!(fs::read(file).unwrap(), b"binary\0data");
}

#[test]
fn startup_arguments_accept_two_files_and_trailing_vertical_split() {
    for (args, count, split) in [
        (vec![], 0, false),
        (vec!["project"], 1, false),
        (vec!["one.txt", "two.txt"], 2, false),
        (vec!["one.txt", "two.txt", "-vsplit"], 2, true),
        (vec!["notes with spaces.md", "项目.txt", "-vsplit"], 2, true),
    ] {
        let args: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
        let (paths, vsplit, new_buffer) = crate::parse_startup_args(&args).unwrap();
        assert_eq!(paths.len(), count);
        assert_eq!(vsplit, split);
        assert!(!new_buffer);
    }
    for (args, count) in [
        (vec!["-n"], 0),
        (vec!["--new"], 0),
        (vec!["-n", "project"], 1),
    ] {
        let args: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
        let (paths, vsplit, new_buffer) = crate::parse_startup_args(&args).unwrap();
        assert_eq!(paths.len(), count);
        assert!(!vsplit);
        assert!(new_buffer);
    }
    for args in [
        vec!["one", "two", "three"],
        vec!["one", "two", "three", "-vsplit"],
        vec!["-vsplit"],
        vec!["one", "-vsplit"],
        vec!["-vsplit", "one", "two"],
        vec!["one", "-vsplit", "two"],
        vec!["one", "two", "-vsplit", "-vsplit"],
        vec!["-n", "one", "two"],
        vec!["-n", "-n"],
        vec!["-n", "one", "-vsplit"],
        vec!["project", "-n"],
    ] {
        let args: Vec<std::ffi::OsString> = args.into_iter().map(Into::into).collect();
        assert_eq!(
            crate::parse_startup_args(&args).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
    }
}

fn two_file_fixture() -> (tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first notes.md");
    let second = dir.path().join("second 项目.txt");
    fs::write(&first, "# First file\n").unwrap();
    fs::write(&second, "Second file\n").unwrap();
    (dir, first, second)
}

#[test]
fn two_startup_files_open_as_tabs_in_argument_order() {
    let (dir, first, second) = two_file_fixture();
    let app = crate::startup_app(
        &[Path::new("first notes.md"), second.as_path()],
        false,
        dir.path(),
    )
    .unwrap();
    assert_eq!(app.root, dir.path());
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.tabs[0].path, first);
    assert_eq!(app.tabs[1].path, second);
    assert_eq!(app.tabs[0].editor.lines()[0], "# First file");
    assert_eq!(app.tabs[1].editor.lines()[0], "Second file");
    assert_eq!(app.active_tab, 1);
    assert_eq!(app.focus, Focus::Editor);
    assert!(!app.is_split());
    assert!(app.tabs.iter().all(|tab| !tab.dirty && !tab.is_preview));
}

#[test]
fn vertical_startup_puts_first_file_left_and_second_file_right() {
    let (dir, first, second) = two_file_fixture();
    let mut app = crate::startup_app(&[&first, &second], true, dir.path()).unwrap();
    assert_eq!(app.split, Some(crate::app::SplitDirection::Vertical));
    assert!(!app.focused_pane_first);
    assert_eq!(app.tabs.len(), 1);
    assert_eq!(app.tabs[0].path, second);
    let other = app.other_pane.as_ref().unwrap();
    assert_eq!(other.tabs.len(), 1);
    assert_eq!(other.tabs[0].path, first);
    assert_eq!(app.focus, Focus::Editor);
    app.focus_other_pane();
    assert!(app.focused_pane_first);
    assert_eq!(app.open_path(), Some(&first));
    assert_eq!(app.all_tabs().count(), 2);
    assert!(app.all_tabs().all(|tab| !tab.dirty && !tab.is_preview));
}

#[test]
fn files_in_different_directories_use_first_files_parent_as_root() {
    let (dir, first, _) = two_file_fixture();
    let other = tempfile::tempdir().unwrap();
    let second = other.path().join("external.txt");
    fs::write(&second, "External file\n").unwrap();
    for split in [false, true] {
        let app = crate::startup_app(&[&first, &second], split, dir.path()).unwrap();
        assert_eq!(app.root, dir.path());
        assert_eq!(app.all_tabs().count(), 2);
        assert!(app.all_tabs().any(|tab| tab.path == second));
    }
}

#[test]
fn two_file_startup_rejects_directory_mixes_missing_files_and_duplicates() {
    let (dir, first, second) = two_file_fixture();
    let missing = dir.path().join("missing.txt");
    for split in [false, true] {
        for paths in [[dir.path(), first.as_path()], [first.as_path(), dir.path()]] {
            let err = crate::startup_app(&paths, split, dir.path()).err().unwrap();
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
            assert!(err.to_string().contains("must both be files"));
        }
        let err = crate::startup_app(&[&first, &missing], split, dir.path())
            .err()
            .unwrap();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        for same in [first.clone(), dir.path().join("./first notes.md")] {
            let err = crate::startup_app(&[&first, &same], split, dir.path())
                .err()
                .unwrap();
            assert!(err.to_string().contains("two different files"));
        }
    }
    assert!(!missing.exists());
    assert_eq!(fs::read_to_string(&first).unwrap(), "# First file\n");
    assert_eq!(fs::read_to_string(&second).unwrap(), "Second file\n");
    assert!(crate::startup_app(&[&first, &second, &first], false, dir.path()).is_err());
    assert!(crate::startup_app(&[&first], true, dir.path()).is_err());
    assert!(crate::startup_app(&[], true, dir.path()).is_err());
}

#[test]
fn two_file_startup_fails_instead_of_creating_partial_split_for_binary_file() {
    let (dir, first, binary) = two_file_fixture();
    fs::write(&binary, b"binary\0data").unwrap();
    for split in [false, true] {
        for paths in [
            [first.as_path(), binary.as_path()],
            [binary.as_path(), first.as_path()],
        ] {
            let err = crate::startup_app(&paths, split, dir.path()).err().unwrap();
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
            assert!(err.to_string().contains("Cannot open binary file"));
        }
    }
    assert_eq!(fs::read(binary).unwrap(), b"binary\0data");
}

#[test]
fn two_file_startup_keeps_notebook_projection_in_tabs_and_split() {
    let (dir, _, text) = two_file_fixture();
    let notebook = dir.path().join("example.ipynb");
    fs::write(
        &notebook,
        include_str!("notebook/testdata/v44_no_ids.ipynb"),
    )
    .unwrap();
    for split in [false, true] {
        let app = crate::startup_app(&[&notebook, &text], split, dir.path()).unwrap();
        assert_eq!(app.all_tabs().count(), 2);
        assert_eq!(app.all_tabs().filter(|tab| tab.is_notebook()).count(), 1);
    }
}

#[cfg(unix)]
#[test]
fn startup_symlink_keeps_the_requested_parent_and_file_name() {
    use std::os::unix::fs::symlink;
    let dir = tempfile::tempdir().unwrap();
    let external = tempfile::tempdir().unwrap();
    let target = external.path().join("original.txt");
    fs::write(&target, "linked content\n").unwrap();
    let link = dir.path().join("linked.txt");
    symlink(&target, &link).unwrap();
    let app = startup_app(Some(&link), dir.path()).unwrap();
    assert_eq!(app.root, dir.path());
    assert_eq!(app.active_tab().unwrap().path, link);
    assert_eq!(
        app.active_tab().unwrap().editor.lines()[0],
        "linked content"
    );
}

// macOS (APFS) refuses non-UTF-8 file names, so the fixture cannot exist.
#[cfg(all(unix, not(target_os = "macos")))]
#[test]
fn startup_non_utf8_filename_opens_without_lossy_conversion() {
    use std::os::unix::ffi::OsStringExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir
        .path()
        .join(std::ffi::OsString::from_vec(b"notes-\xff.txt".to_vec()));
    fs::write(&file, "non-UTF-8 filename\n").unwrap();
    let app = startup_app(Some(&file), dir.path()).unwrap();
    assert_eq!(app.active_tab().unwrap().path, file);
}

#[cfg(unix)]
#[test]
fn startup_rejects_special_files_without_trying_to_read_them() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("socket");
    let _listener = std::os::unix::net::UnixListener::bind(&file).unwrap();
    let err = resolve_startup_path(Some(&file), dir.path()).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    assert!(err.to_string().contains("not a regular file or directory"));
}
