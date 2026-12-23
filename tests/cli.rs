use std::process::Command;

#[test]
fn help_describes_file_or_directory_argument_without_initializing_terminal() {
    let output = Command::new(env!("CARGO_BIN_EXE_lazyide"))
        .arg("--help")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("File or directory to open"));
    assert!(stdout.contains("default: a blank Untitled buffer"));
    assert!(stdout.contains("`lazyide .`"));
    assert!(stdout.contains("-n, --new"));
    assert!(stdout.contains("[FILE2]"));
    assert!(stdout.contains("-vsplit"));
    assert!(!stdout.contains('\u{1b}'));
    assert!(output.stderr.is_empty());
}

#[test]
fn missing_startup_file_fails_before_touching_terminal_or_creating_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("missing.md");
    let output = Command::new(env!("CARGO_BIN_EXE_lazyide"))
        .arg(&file)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cannot open"));
    assert!(!output.stderr.contains(&0x1b));
    assert!(output.stdout.is_empty());
    assert!(!file.exists());
}

#[test]
fn more_than_two_files_are_rejected_before_terminal_initialization() {
    let output = Command::new(env!("CARGO_BIN_EXE_lazyide"))
        .args(["one.txt", "two.txt", "three.txt"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.starts_with("lazyide: "), "{stderr}");
    assert!(stderr.contains("at most two files"));
    assert!(!stderr.contains("Custom {"), "{stderr}");
    assert!(!output.stderr.contains(&0x1b));
    assert!(output.stdout.is_empty());
}

#[test]
fn invalid_vertical_split_arguments_fail_before_terminal_setup() {
    for args in [
        vec!["-vsplit"],
        vec!["one.txt", "-vsplit"],
        vec!["-vsplit", "one.txt", "two.txt"],
        vec!["one.txt", "-vsplit", "two.txt"],
        vec!["one.txt", "two.txt", "-vsplit", "-vsplit"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_lazyide"))
            .args(args)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("-vsplit"));
        assert!(!output.stderr.contains(&0x1b));
        assert!(output.stdout.is_empty());
    }
}

#[test]
fn missing_second_file_is_reported_before_starting_either_layout() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first.txt");
    let missing = dir.path().join("missing.txt");
    std::fs::write(&first, "unchanged\n").unwrap();
    for split in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lazyide"));
        command.arg(&first).arg(&missing);
        if split {
            command.arg("-vsplit");
        }
        let output = command.output().unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("Cannot open"));
        assert!(!output.stderr.contains(&0x1b));
        assert!(output.stdout.is_empty());
    }
    assert!(!missing.exists());
    assert_eq!(std::fs::read_to_string(first).unwrap(), "unchanged\n");
}

#[test]
fn two_directories_are_not_interpreted_as_two_file_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lazyide"))
        .arg(dir.path())
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("must both be files"));
    assert!(!output.stderr.contains(&0x1b));
    assert!(output.stdout.is_empty());
}

#[cfg(unix)]
#[test]
fn non_utf8_argument_is_reported_as_a_missing_path_not_an_argument_panic() {
    use std::os::unix::ffi::OsStringExt;
    let dir = tempfile::tempdir().unwrap();
    let file = dir
        .path()
        .join(std::ffi::OsString::from_vec(b"missing-\xff.md".to_vec()));
    let output = Command::new(env!("CARGO_BIN_EXE_lazyide"))
        .arg(file)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Cannot open"));
    assert!(!stderr.contains("panicked"));
    assert!(!output.stderr.contains(&0x1b));
}
