//! Command-line argument parsing compatible with KDiff3 / git difftool / git
//! mergetool invocations.

use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cli {
    /// Input files after `--base` remapping: [A, B] or [A, B, C].
    pub files: Vec<PathBuf>,
    pub merge: bool,
    pub base: Option<PathBuf>,
    pub output: Option<PathBuf>,
    pub auto: bool,
    pub qall: bool,
    pub l1: Option<String>,
    pub l2: Option<String>,
    pub l3: Option<String>,
    /// `-L/--fname` aliases in order.
    pub labels: Vec<String>,
    /// `--config <file>` alternate JSON settings for this invocation.
    pub config: Option<PathBuf>,
    /// `--cs Key=Value` overrides in command-line order.
    pub cs: Vec<String>,
    /// `--confighelp`: print configuration keys/values and exit.
    pub confighelp: bool,
    pub help: bool,
    pub version: bool,
}

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const HELP: &str = "\
rdiff — 原生 2/3 文件 diff 与三路 merge 工具（KDiff3 风格）

用法:
  rdiff [选项] <文件1> <文件2> [文件3]
  rdiff                   打开空窗口（通过 打开…/拖放/粘贴 建立比较）

模式:
  2 个文件                双栏 diff
  3 个文件                三路 diff
  1 个文件                打开并等待第二个输入（GUI）
  -m, --merge             合并输入
  -o, --output <文件>     输出文件（隐含合并），--out 为兼容别名
  -b, --base <文件>       显式指定 base 作为输入 A，位置参数依次为 B、C
  --auto                  无未解决冲突时不打开窗口，直接写输出并退出 0（需 -o）
  --qall                  不自动解决冲突（关闭合并开始时的自动解决）
  --L1/--L2/--L3 <别名>   替换输入 A/B/C 的显示名称
  -L, --fname <别名>      依次替换输入显示名称（可重复）
  --cs <键=值>            临时覆盖配置（可重复，如 --cs WhiteSpace3FileMergeDefault=C）
  --config <文件>         本次运行改用指定 JSON 设置文件
  --confighelp            列出配置键、当前值与说明后退出
  -h, --help              显示帮助
  -V, --version           显示版本

示例（git 集成）:
  git config --global mergetool.rdiff.cmd '\"C:/路径/rdiff.exe\" --auto --L1 \"$MERGED (Base)\" --L2 \"$MERGED (Local)\" --L3 \"$MERGED (Remote)\" -o \"$MERGED\" \"$BASE\" \"$LOCAL\" \"$REMOTE\"'
  git config --global mergetool.rdiff.trustExitCode true
  git config --global difftool.rdiff.cmd '\"C:/路径/rdiff.exe\" --L1 \"$MERGED (A)\" --L2 \"$MERGED (B)\" \"$LOCAL\" \"$REMOTE\"'

退出码: 0 成功；1 取消/未保存/错误；2 命令行用法错误
";

impl Cli {
    pub fn merge_mode(&self) -> bool {
        self.merge || self.output.is_some()
    }

    /// Display aliases per input slot (A, B, C): explicit `--L1/2/3` first,
    /// then remaining `-L/--fname` values in order.
    pub fn aliases(&self) -> [Option<String>; 3] {
        let mut labels = self.labels.iter();
        let explicit = [&self.l1, &self.l2, &self.l3];
        let mut out: [Option<String>; 3] = [None, None, None];
        for (slot, explicit_label) in explicit.iter().enumerate() {
            out[slot] = (*explicit_label).clone().or_else(|| labels.next().cloned());
        }
        out
    }
}

fn need_value(
    args: &[String],
    index: &mut usize,
    inline: Option<&str>,
    option: &str,
) -> Result<String, String> {
    if let Some(value) = inline {
        return Ok(value.to_owned());
    }
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("选项 {option} 缺少参数"))
}

/// Find `--config <file>` / `--config=<file>` without validating the rest of
/// the command line (used to load configurable ignorable options).
pub fn scan_config_path(args: &[String]) -> Result<Option<PathBuf>, String> {
    let mut config = None;
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        if arg == "--" {
            break;
        }
        if arg == "--config" {
            index += 1;
            let value = args
                .get(index)
                .ok_or_else(|| "选项 --config 缺少参数".to_owned())?;
            config = Some(PathBuf::from(value));
        } else if let Some(value) = arg.strip_prefix("--config=") {
            config = Some(PathBuf::from(value));
        }
        index += 1;
    }
    Ok(config)
}

#[cfg(test)]
pub fn parse(args: &[String]) -> Result<Cli, String> {
    parse_with_ignorable(args, &[])
}

/// Parse with a list of unknown options that are accepted and ignored
/// (`ignorable_cmdline_options`).
pub fn parse_with_ignorable(args: &[String], ignorable: &[String]) -> Result<Cli, String> {
    let mut cli = Cli::default();
    let mut positionals: Vec<PathBuf> = Vec::new();
    let mut index = 0usize;
    while index < args.len() {
        let arg = args[index].as_str();
        let (name, inline) = if arg.starts_with("--") {
            match arg.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (arg, None),
            }
        } else {
            (arg, None)
        };
        match name {
            "-m" | "--merge" => cli.merge = true,
            "-o" | "--output" | "--out" => {
                let value = need_value(args, &mut index, inline, name)?;
                cli.output = Some(PathBuf::from(value));
            }
            "-b" | "--base" => {
                let value = need_value(args, &mut index, inline, name)?;
                cli.base = Some(PathBuf::from(value));
            }
            "--auto" => cli.auto = true,
            "--qall" => cli.qall = true,
            "--L1" => {
                let value = need_value(args, &mut index, inline, name)?;
                cli.l1 = Some(value);
            }
            "--L2" => {
                let value = need_value(args, &mut index, inline, name)?;
                cli.l2 = Some(value);
            }
            "--L3" => {
                let value = need_value(args, &mut index, inline, name)?;
                cli.l3 = Some(value);
            }
            "-L" | "--fname" => {
                let value = need_value(args, &mut index, inline, name)?;
                cli.labels.push(value);
            }
            "--config" => {
                let value = need_value(args, &mut index, inline, name)?;
                cli.config = Some(PathBuf::from(value));
            }
            "--cs" => {
                let value = need_value(args, &mut index, inline, name)?;
                cli.cs.push(value);
            }
            "--confighelp" => cli.confighelp = true,
            "-h" | "--help" => cli.help = true,
            "-V" | "--version" => cli.version = true,
            "--" => {
                positionals.extend(args[index + 1..].iter().map(PathBuf::from));
                break;
            }
            other if other.starts_with('-') && other != "-" => {
                if !ignorable.iter().any(|item| item == other || item == arg) {
                    return Err(format!("未知选项: {other}"));
                }
            }
            _ => positionals.push(PathBuf::from(arg)),
        }
        index += 1;
    }

    if cli.help || cli.version || cli.confighelp {
        return Ok(cli);
    }

    if let Some(base) = cli.base.take() {
        if positionals.len() > 2 {
            return Err(format!(
                "使用 --base 时最多再指定两个输入文件（实际 {} 个）",
                positionals.len()
            ));
        }
        let mut files = vec![base];
        files.extend(positionals);
        cli.files = files;
    } else {
        if positionals.len() > 3 {
            return Err("最多只能指定三个输入文件".to_owned());
        }
        cli.files = positionals;
    }

    if cli.merge_mode() && cli.files.is_empty() {
        return Err("合并模式需要输入文件".to_owned());
    }
    Ok(cli)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn parses_git_difftool_invocation() {
        // git's built-in kdiff3 difftool command:
        // kdiff3 --L1 "$MERGED (A)" --L2 "$MERGED (B)" "$LOCAL" "$REMOTE"
        let cli = parse(&args(&[
            "--L1",
            "file (A)",
            "--L2",
            "file (B)",
            "local.txt",
            "remote.txt",
        ]))
        .unwrap();
        assert_eq!(
            cli.files,
            vec![PathBuf::from("local.txt"), PathBuf::from("remote.txt")]
        );
        assert!(!cli.merge_mode());
        assert_eq!(
            cli.aliases(),
            [
                Some("file (A)".to_owned()),
                Some("file (B)".to_owned()),
                None
            ]
        );
    }

    #[test]
    fn parses_git_mergetool_invocation_with_base() {
        // git's built-in kdiff3 mergetool command:
        // kdiff3 --auto --L1 ... --L2 ... --L3 ... -o "$MERGED" "$BASE" "$LOCAL" "$REMOTE"
        let cli = parse(&args(&[
            "--auto",
            "--L1",
            "f (Base)",
            "--L2",
            "f (Local)",
            "--L3",
            "f (Remote)",
            "-o",
            "merged.txt",
            "base.txt",
            "local.txt",
            "remote.txt",
        ]))
        .unwrap();
        assert!(cli.auto);
        assert!(cli.merge_mode());
        assert_eq!(cli.output, Some(PathBuf::from("merged.txt")));
        assert_eq!(
            cli.files,
            vec![
                PathBuf::from("base.txt"),
                PathBuf::from("local.txt"),
                PathBuf::from("remote.txt")
            ]
        );
        assert_eq!(cli.aliases()[2], Some("f (Remote)".to_owned()));
    }

    #[test]
    fn parses_base_less_two_file_merge() {
        // git mergetool without a common ancestor:
        // kdiff3 --auto --L1 ... --L2 ... -o "$MERGED" "$LOCAL" "$REMOTE"
        let cli = parse(&args(&[
            "--auto",
            "--L1",
            "f (Local)",
            "--L2",
            "f (Remote)",
            "-o",
            "merged.txt",
            "local.txt",
            "remote.txt",
        ]))
        .unwrap();
        assert!(cli.merge_mode());
        assert_eq!(cli.files.len(), 2);
        assert_eq!(cli.aliases()[0], Some("f (Local)".to_owned()));
    }

    #[test]
    fn parses_options_after_positionals() {
        let cli = parse(&args(&[
            "local.txt",
            "remote.txt",
            "--L1",
            "A",
            "--L2",
            "B",
        ]))
        .unwrap();
        assert_eq!(cli.files.len(), 2);
        assert_eq!(cli.aliases()[0], Some("A".to_owned()));
    }

    #[test]
    fn base_option_fills_a_side() {
        let cli = parse(&args(&["-b", "base.txt", "local.txt", "remote.txt", "-m"])).unwrap();
        assert!(cli.merge_mode());
        assert_eq!(
            cli.files,
            vec![
                PathBuf::from("base.txt"),
                PathBuf::from("local.txt"),
                PathBuf::from("remote.txt")
            ]
        );

        let two = parse(&args(&["--base=base.txt", "local.txt", "-m"])).unwrap();
        assert_eq!(
            two.files,
            vec![PathBuf::from("base.txt"), PathBuf::from("local.txt")]
        );

        assert!(parse(&args(&["-b", "b", "1", "2", "3"])).is_err());
    }

    #[test]
    fn output_implies_merge_and_out_alias() {
        let cli = parse(&args(&["a.txt", "b.txt", "--out=out.txt"])).unwrap();
        assert!(cli.merge_mode());
        assert_eq!(cli.output, Some(PathBuf::from("out.txt")));
    }

    #[test]
    fn fname_labels_are_used_in_order() {
        let cli = parse(&args(&[
            "-L", "one", "--L2", "two", "--fname", "three", "a", "b", "c",
        ]))
        .unwrap();
        assert_eq!(
            cli.aliases(),
            [
                Some("one".to_owned()),
                Some("two".to_owned()),
                Some("three".to_owned())
            ]
        );
    }

    #[test]
    fn rejects_unknown_option_and_bad_counts() {
        assert!(parse(&args(&["--nope", "a", "b"])).is_err());
        assert!(parse(&args(&["a", "b", "c", "d"])).is_err());
        assert!(parse(&args(&["-o"])).is_err());
        assert!(parse(&args(&["-m"])).is_err());
    }

    #[test]
    fn allows_empty_and_single_file_for_gui() {
        let empty = parse(&args(&[])).unwrap();
        assert!(empty.files.is_empty());

        let single = parse(&args(&["only-one.txt"])).unwrap();
        assert_eq!(single.files, vec![PathBuf::from("only-one.txt")]);

        let single_merge = parse(&args(&["-m", "only-one.txt"])).unwrap();
        assert!(single_merge.merge_mode());
        assert_eq!(single_merge.files.len(), 1);
    }

    #[test]
    fn help_and_version_skip_validation() {
        let help = parse(&args(&["--help"])).unwrap();
        assert!(help.help);
        let version = parse(&args(&["-V"])).unwrap();
        assert!(version.version);
    }

    #[test]
    fn parses_config_cs_and_confighelp() {
        let cli = parse(&args(&[
            "--config",
            "alt.json",
            "--cs",
            "IgnoreCase=true",
            "--cs=WhiteSpace3FileMergeDefault=C",
            "--confighelp",
        ]))
        .unwrap();
        assert_eq!(cli.config, Some(PathBuf::from("alt.json")));
        assert_eq!(
            cli.cs,
            vec![
                "IgnoreCase=true".to_owned(),
                "WhiteSpace3FileMergeDefault=C".to_owned()
            ]
        );
        assert!(cli.confighelp);
        assert_eq!(
            scan_config_path(&args(&["a", "--config=cfg.json", "b"])).unwrap(),
            Some(PathBuf::from("cfg.json"))
        );
        assert_eq!(scan_config_path(&args(&["a", "b"])).unwrap(), None);
        assert!(parse(&args(&["--cs"])).is_err());
        assert!(parse(&args(&["--config"])).is_err());
    }

    #[test]
    fn ignorable_options_are_skipped_only_when_listed() {
        let ignorable = vec!["-u".to_owned(), "-query".to_owned()];
        let cli =
            parse_with_ignorable(&args(&["-u", "-query", "a.txt", "b.txt"]), &ignorable).unwrap();
        assert_eq!(
            cli.files,
            vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")]
        );
        assert!(parse_with_ignorable(&args(&["-html", "a", "b"]), &ignorable).is_err());
        assert!(parse_with_ignorable(&args(&["--nope", "a", "b"]), &ignorable).is_err());
    }
}
