use std::ffi::OsString;
use std::io::{self, Stdout};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyboardEnhancementFlags, PopKeyboardEnhancementFlags, PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};

mod app;
mod baseline;
mod diff;
mod keybinds;
mod lsp_client;
mod minimap;
mod notebook;
mod persistence;
#[cfg(test)]
mod startup_tests;
mod syntax;
mod tab;
mod theme;
mod tree_item;
mod types;
mod ui;
mod util;
use app::App;
use keybinds::KeyAction;
use lsp_client::resolve_rust_analyzer_bin;
use ui::draw;

pub fn run() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("lazyide {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    if args.iter().any(|a| a == "--setup") {
        return run_setup();
    }

    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("Usage: lazyide [OPTIONS] [PATH] [FILE2] [-vsplit]");
        println!("       lazyide -n [DIR]");
        println!();
        println!("Arguments:");
        println!("  [PATH]    File or directory to open (default: a blank Untitled buffer)");
        println!("            Use `lazyide .` to open the current directory");
        println!("  [FILE2]   Optional second file, opened in another tab (maximum: 2 files)");
        println!();
        println!("Options:");
        println!(
            "  -n, --new Open the directory with a new Untitled buffer (not saved until Ctrl+S)"
        );
        println!("  -vsplit   Open two files side by side (place after both filenames)");
        println!("  --setup   Check for and install optional tools (rust-analyzer, ripgrep)");
        println!("  --help    Show this help message");
        return Ok(());
    }

    // Resolve and open before changing the terminal, so invalid/unreadable
    // startup files fail without leaving raw mode or the alternate screen on.
    let startup = parse_startup_args(&args).and_then(|(args, vsplit, new_buffer)| {
        let cwd = std::env::current_dir()?;
        if new_buffer {
            return startup_new_buffer(args.first().map(Path::new), &cwd);
        }
        if args.is_empty() {
            return Ok(startup_blank(cwd));
        }
        let paths: Vec<_> = args.iter().map(Path::new).collect();
        startup_app(&paths, vsplit, &cwd)
    });
    let mut app = match startup {
        Ok(app) => app,
        Err(err) => {
            // A plain message, not the Debug form main() would print.
            eprintln!("lazyide: {err}");
            std::process::exit(2);
        }
    };

    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    )?;

    let enhanced_keys =
        ratatui::crossterm::terminal::supports_keyboard_enhancement().unwrap_or(false);
    if enhanced_keys {
        let _ = execute!(
            stdout,
            PushKeyboardEnhancementFlags(KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES)
        );
    }

    let original_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            DisableMouseCapture,
            DisableBracketedPaste
        );
        original_hook(info);
    }));

    let backend = CrosstermBackend::new(stdout);
    let terminal = Terminal::new(backend)?;

    app.enhanced_keys = enhanced_keys;
    let result = run_app(terminal, app);

    disable_raw_mode()?;
    let mut stdout = io::stdout();
    if enhanced_keys {
        let _ = execute!(stdout, PopKeyboardEnhancementFlags);
    }
    execute!(
        stdout,
        LeaveAlternateScreen,
        DisableMouseCapture,
        DisableBracketedPaste
    )?;

    result
}

/// Returns the path arguments, whether `-vsplit` was given, and whether
/// `-n`/`--new` asked for a new Untitled buffer. `-n` comes first and takes
/// at most one directory.
fn parse_startup_args(args: &[OsString]) -> io::Result<(&[OsString], bool, bool)> {
    let is_new = |arg: &OsString| arg == "-n" || arg == "--new";
    if args.first().is_some_and(is_new) {
        let rest = &args[1..];
        if rest.len() > 1 || rest.iter().any(|arg| is_new(arg) || arg == "-vsplit") {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "-n takes at most one directory: lazyide -n [DIR]",
            ));
        }
        return Ok((rest, false, true));
    }
    if args.iter().any(is_new) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Place -n first: lazyide -n [DIR]",
        ));
    }
    let vsplit = args.last().is_some_and(|arg| arg == "-vsplit");
    let paths = if vsplit {
        &args[..args.len() - 1]
    } else {
        args
    };
    if paths.iter().any(|arg| arg == "-vsplit") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Place -vsplit after both filenames",
        ));
    }
    if paths.len() > 2 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected one directory or at most two files",
        ));
    }
    if vsplit && paths.len() != 2 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "-vsplit requires exactly two files",
        ));
    }
    Ok((paths, vsplit, false))
}

/// Bare `lazyide`: a focused Untitled buffer without the Files pane. `cwd` is
/// only the base for relative save names; it is not read until the user shows
/// the Files pane.
fn startup_blank(cwd: PathBuf) -> App {
    let mut app = App::without_workspace(cwd);
    app.files_view_open = false;
    app.open_untitled_buffer();
    let files_key = app.keybinds.display_for(KeyAction::ToggleFiles);
    app.set_status(format!(
        "{files_key} shows files; `lazyide .` opens this folder"
    ));
    app
}

/// `lazyide -n [DIR]`: the directory (default: cwd) with the Files pane, plus
/// a focused Untitled buffer kept in memory until its first save.
fn startup_new_buffer(dir: Option<&Path>, cwd: &Path) -> io::Result<App> {
    let (root, file) = resolve_startup_path(dir, cwd)?;
    if file.is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "-n opens a directory, not a file: lazyide -n [DIR]",
        ));
    }
    let mut app = App::new(root)?;
    app.open_untitled_buffer();
    Ok(app)
}

/// Keep paths absolute without resolving symlinks, so the file and tree use
/// the same spelling and a symlink opens in its requested parent directory.
fn resolve_startup_path(path: Option<&Path>, cwd: &Path) -> io::Result<(PathBuf, Option<PathBuf>)> {
    let path = path.map_or_else(|| cwd.to_path_buf(), |path| cwd.join(path));
    let metadata = std::fs::metadata(&path).map_err(|err| {
        io::Error::new(err.kind(), format!("Cannot open {}: {err}", path.display()))
    })?;
    // Drop `.` components, so `lazyide .` does not show its root as `/dir/.`.
    let path: PathBuf = path.components().collect();
    if metadata.is_dir() {
        return Ok((path, None));
    }
    if metadata.is_file() {
        let root = path
            .parent()
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "File has no parent directory")
            })?
            .to_path_buf();
        return Ok((root, Some(path)));
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        format!(
            "Path is not a regular file or directory: {}",
            path.display()
        ),
    ))
}

fn startup_app(paths: &[&Path], vsplit: bool, cwd: &Path) -> io::Result<App> {
    if paths.len() > 2 || (vsplit && paths.len() != 2) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Expected one directory or at most two files; -vsplit requires two files",
        ));
    }
    let (root, first) = resolve_startup_path(paths.first().copied(), cwd)?;
    let mut files: Vec<_> = first.into_iter().collect();
    if paths.len() == 2 {
        let (_, second) = resolve_startup_path(Some(paths[1]), cwd)?;
        let second = second.filter(|_| !files.is_empty()).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Two paths must both be files, not directories",
            )
        })?;
        if files[0].canonicalize()? == second.canonicalize()? {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Two-file startup requires two different files",
            ));
        }
        files.push(second);
    }
    let mut app = App::new(root)?;
    for file in files {
        // Reuse normal tabs, syntax, notebook projection, and recovery handling.
        let before = app.tabs.len();
        app.open_file(file)?;
        if paths.len() == 2 && app.tabs.len() != before + 1 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                app.status.clone(),
            ));
        }
    }
    if vsplit {
        app.split_pane(app::SplitDirection::Vertical);
        app.move_tab_to_other_pane();
    }
    Ok(app)
}

fn run_app(mut terminal: Terminal<CrosstermBackend<Stdout>>, mut app: App) -> io::Result<()> {
    loop {
        app.poll_lsp();
        app.poll_git_results();
        app.poll_notebook_runs();
        app.poll_wrap_rebuild();
        if let Err(err) = app.poll_fs_changes() {
            app.set_status(format!("Filesystem update error: {err}"));
        }
        if let Err(err) = app.poll_autosave() {
            app.set_status(format!("Autosave error: {err}"));
        }
        app.update_status_for_cursor();
        terminal.draw(|f| draw(&mut app, f))?;
        if app.quit {
            return Ok(());
        }
        if event::poll(Duration::from_millis(100))? {
            // Drain all pending events before the next draw to avoid
            // queuing hundreds of redraws during rapid mouse scrolling.
            loop {
                let ev = event::read()?;
                match ev {
                    Event::Key(key) => {
                        if let Err(err) = app.handle_key(key) {
                            app.set_status(format!("Action failed: {err}"));
                        }
                    }
                    Event::Mouse(mouse) => {
                        if let Err(err) = app.handle_mouse(mouse) {
                            app.set_status(format!("Action failed: {err}"));
                        }
                    }
                    Event::Paste(text) => {
                        app.handle_paste(text);
                    }
                    _ => {}
                }
                if app.quit {
                    return Ok(());
                }
                // If no more events are pending, break and redraw.
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
    }
}

fn run_setup() -> io::Result<()> {
    println!("lazyide setup\n");

    let has_ra = resolve_rust_analyzer_bin().is_some();
    let has_rg = Command::new("rg").arg("--version").output().is_ok();

    // Alpine (musl): rustup/cargo binaries are usually absent, apk packages both tools.
    let alpine = Path::new("/etc/alpine-release").exists();
    let (ra_cmd, ra_args): (&str, &[&str]) = if alpine {
        ("apk", &["add", "rust-analyzer"])
    } else {
        ("rustup", &["component", "add", "rust-analyzer"])
    };
    let (rg_cmd, rg_args): (&str, &[&str]) = if cfg!(target_os = "macos") {
        ("brew", &["install", "ripgrep"])
    } else if alpine {
        ("apk", &["add", "ripgrep"])
    } else {
        ("cargo", &["install", "ripgrep"])
    };
    let ra_hint = format!("{ra_cmd} {}", ra_args.join(" "));
    let rg_hint = format!("{rg_cmd} {}", rg_args.join(" "));

    if has_ra {
        println!("  [ok] rust-analyzer found");
    } else {
        println!("  [missing] rust-analyzer not found");
        println!("    -> {ra_hint}");
    }
    if has_rg {
        println!("  [ok] ripgrep (rg) found");
    } else {
        println!("  [missing] ripgrep (rg) not found");
        println!("    -> {rg_hint}");
    }

    if has_ra && has_rg {
        println!("\nAll tools installed. You are good to go!");
        return Ok(());
    }

    println!("\nInstall missing tools? [y/N] ");
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    if !input.trim().eq_ignore_ascii_case("y") {
        return Ok(());
    }

    if !has_ra {
        println!("\nInstalling rust-analyzer...");
        let status = Command::new(ra_cmd).args(ra_args).status();
        match status {
            Ok(s) if s.success() => println!("  [ok] rust-analyzer installed"),
            _ => println!("  [failed] install manually: {ra_hint}"),
        }
    }

    if !has_rg {
        println!("\nInstalling ripgrep...");
        let status = Command::new(rg_cmd).args(rg_args).status();
        match status {
            Ok(s) if s.success() => println!("  [ok] ripgrep installed"),
            _ => println!("  [failed] install manually: {rg_hint}"),
        }
    }

    println!("\nSetup complete!");
    Ok(())
}
