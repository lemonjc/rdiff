//! rdiff — native file diff and three-way merge tool (KDiff3-style).

mod cli;
mod engine;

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

    let prepared = match engine::prepare(&cli) {
        Ok(prepared) => prepared,
        Err(err) => {
            eprintln!("rdiff: {err}");
            return 1;
        }
    };

    if cli.auto && cli.output.is_some() {
        match engine::try_auto_save(&prepared, &cli) {
            Ok(Some(code)) => return code,
            Ok(None) => {
                // Conflicts remain: fall through to the GUI (M3).
            }
            Err(err) => {
                eprintln!("rdiff: {err}");
                return 1;
            }
        }
    }

    // GUI lands in M2/M3; until then report clearly instead of hanging.
    eprintln!("rdiff: 图形界面尚未实现（M2/M3）");
    1
}
