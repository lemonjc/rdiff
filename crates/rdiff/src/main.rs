//! rdiff — native file diff and three-way merge tool (KDiff3-style).

rust_i18n::i18n!("locales", fallback = "zh-CN");

mod cli;
mod config;
mod editor;
mod engine;
mod export;
mod row_metrics;
mod search;
mod session;
mod settings;
mod shortcuts;
mod stats;
mod ui;
mod view_model;

use settings::Settings;

fn main() {
    std::process::exit(run());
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
