//! rdiff — native file diff and three-way merge tool (KDiff3-style).

mod cli;
mod editor;
mod engine;
mod export;
mod row_metrics;
mod search;
mod session;
mod settings;
mod stats;
mod ui;
mod view_model;

use settings::Settings;

fn main() {
    std::process::exit(run());
}

fn run() -> i32 {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match cli::parse(&args) {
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
    if cli.auto && cli.output.is_none() {
        eprintln!("rdiff: --auto 需要配合 -o/--output 使用，已忽略 --auto");
    }

    let mut settings = Settings::load();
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
