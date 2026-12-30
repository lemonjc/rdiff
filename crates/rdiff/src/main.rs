//! rdiff — native file diff and three-way merge tool (KDiff3-style).

#![cfg_attr(windows, windows_subsystem = "windows")]

rust_i18n::i18n!("locales", fallback = "zh-CN");

mod cli;
mod config;
mod editor;
mod engine;
mod export;
mod git_integration;
mod row_metrics;
mod search;
mod session;
mod settings;
mod shortcuts;
mod stats;
mod syntax;
mod ui;
mod view_filter;
mod view_model;

use settings::Settings;

fn main() {
    #[cfg(windows)]
    attach_parent_console_if_needed();
    std::process::exit(run());
}

/// Windows GUI-subsystem binaries have no console attached by default. When a
/// CLI caller invokes us from a terminal without redirected stdio, attach to
/// the parent console so `--help`, `--confighelp`, `--auto` errors, etc. remain
/// visible. Redirected/piped handles are already valid, and attaching would
/// replace them, so leave those invocations untouched.
#[cfg(windows)]
fn attach_parent_console_if_needed() {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dw_process_id: u32) -> i32;
        fn GetFileType(h_file: *mut c_void) -> u32;
        fn GetStdHandle(n_std_handle: u32) -> *mut c_void;
    }

    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const STD_ERROR_HANDLE: u32 = -12i32 as u32;
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    const FILE_TYPE_UNKNOWN: u32 = 0;
    let invalid_handle = -1isize as *mut c_void;

    let is_invalid = |handle: *mut c_void| unsafe {
        handle.is_null() || handle == invalid_handle || GetFileType(handle) == FILE_TYPE_UNKNOWN
    };

    // SAFETY: GetStdHandle/GetFileType/AttachConsole are infallible Win32
    // queries/actions with no pointer ownership; only called when neither
    // remote stdio handle is valid.
    unsafe {
        let stdout = GetStdHandle(STD_OUTPUT_HANDLE);
        let stderr = GetStdHandle(STD_ERROR_HANDLE);
        if is_invalid(stdout) && is_invalid(stderr) {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // `--config` determines the ignorable-option list, so resolve it before
    // the strict parse of the remaining arguments.
    let config_path = match cli::scan_config_path(&args) {
        Ok(path) => path,
        Err(err) => {
            eprintln!("rdiff: {err}");
            eprintln!("使用 --help 查看用法");
            return 2;
        }
    };
    let mut settings = match &config_path {
        Some(path) => match Settings::load_from_path(path) {
            Ok(settings) => settings,
            Err(err) => {
                eprintln!("rdiff: {err}");
                return 2;
            }
        },
        None => Settings::load(),
    };
    let ignorable = settings.ignorable_options();
    let cli = match cli::parse_with_ignorable(&args, &ignorable) {
        Ok(cli) => cli,
        Err(err) => {
            eprintln!("rdiff: {err}");
            eprintln!("使用 --help 查看用法");
            return 2;
        }
    };
    if cli.help {
        print!("{}", cli::HELP);
        return 0;
    }
    if cli.version {
        println!("rdiff {}", cli::VERSION);
        return 0;
    }
    for assignment in &cli.cs {
        if let Err(err) = config::apply_assignment(&mut settings, assignment) {
            eprintln!("rdiff: {err}");
            return 2;
        }
    }
    settings.normalize();
    if cli.confighelp {
        print!("{}", config::config_help(&settings));
        return 0;
    }
    if cli.auto && cli.output.is_none() {
        eprintln!("rdiff: --auto 需要配合 -o/--output 使用，已忽略 --auto");
    }
    let session = match engine::open_session(&cli, &settings) {
        Ok(session) => session,
        Err(err) => {
            eprintln!("rdiff: {err}");
            return 1;
        }
    };
    if !cli.files.is_empty() {
        settings.remember_inputs(&cli.files);
        if let Some(output) = &cli.output {
            settings.remember_output(output);
        }
        settings.save();
    }

    if cli.auto && cli.output.is_some() {
        match engine::try_auto_save(&session, &cli, &settings) {
            Ok(Some(code)) => return code,
            Ok(None) => {
                // Conflicts remain: open the GUI for manual resolution.
            }
            Err(err) => {
                eprintln!("rdiff: {err}");
                return 1;
            }
        }
    }

    ui::run(session, settings)
}
