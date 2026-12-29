//! rdiff — native file diff and three-way merge tool (KDiff3-style).

mod cli;
mod engine;
mod settings;
mod ui;
mod view_model;

use engine::Prepared;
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
    if cli.files.is_empty() {
        eprintln!("rdiff: 请指定输入文件（例如 rdiff a.txt b.txt），或使用 --help");
        return 2;
    }

    let settings = Settings::load();
    let mut prepared = match engine::prepare(&cli) {
        Ok(prepared) => prepared,
        Err(err) => {
            eprintln!("rdiff: {err}");
            return 1;
        }
    };

    // Optional regex auto-merge on merge start (disabled by --qall).
    let regex_on_start = settings.regex_auto_merge.trim();
    if !cli.qall
        && settings.regex_on_merge_start
        && !regex_on_start.is_empty()
        && let Prepared::Text(session) = &mut prepared
        && let Some(doc) = session.doc.as_mut()
        && let Err(err) = doc.apply_regex_auto_merge(regex_on_start)
    {
        eprintln!("rdiff: 正则自动合并失败: {err}");
    }

    if cli.auto && cli.output.is_some() {
        match engine::try_auto_save(&prepared, &cli) {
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

    ui::run(prepared, settings)
}
