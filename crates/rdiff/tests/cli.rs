//! End-to-end CLI tests for the headless paths.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn rdiff_bin() -> &'static str {
    env!("CARGO_BIN_EXE_rdiff")
}

fn run(args: &[&str]) -> Output {
    Command::new(rdiff_bin())
        .args(args)
        .env(
            "RDIFF_CONFIG_PATH",
            std::env::temp_dir().join(format!("rdiff-cli-settings-{}.json", std::process::id())),
        )
        .output()
        .expect("run rdiff binary")
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "rdiff-cli-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn path_str(path: &Path) -> &str {
    path.to_str().expect("utf-8 temp path")
}

#[test]
fn version_and_help() {
    let version = run(&["--version"]);
    assert!(version.status.success());
    let stdout = String::from_utf8_lossy(&version.stdout);
    assert!(stdout.starts_with("rdiff "));

    let help = run(&["--help"]);
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    assert!(text.contains("用法"));
    assert!(text.contains("--auto"));
}

#[test]
fn usage_errors_exit_two() {
    let unknown = run(&["--does-not-exist", "a.txt", "b.txt"]);
    assert_eq!(unknown.status.code(), Some(2));
    let too_many = run(&["a.txt", "b.txt", "c.txt", "d.txt"]);
    assert_eq!(too_many.status.code(), Some(2));
}

#[test]
fn auto_merge_three_files_with_git_mergetool_shape() {
    let dir = TempDir::new("merge3");
    let base = dir.write("base.txt", "alpha\nbase line\nomega\n");
    let local = dir.write("local.txt", "alpha\nlocal line\nomega\n");
    let remote = dir.write("remote.txt", "alpha\nbase line\nremote omega\n");
    let out = dir.path("merged.txt");

    let output = run(&[
        "--auto",
        "--L1",
        "merged.txt (Base)",
        "--L2",
        "merged.txt (Local)",
        "--L3",
        "merged.txt (Remote)",
        "-o",
        path_str(&out),
        path_str(&base),
        path_str(&local),
        path_str(&remote),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        "alpha\nlocal line\nremote omega\n"
    );
}

#[test]
fn auto_merge_two_file_shape_and_base_option() {
    let dir = TempDir::new("merge2");
    let base = dir.write("base.txt", "same\nbase line\n");
    let local = dir.write("local.txt", "same\nlocal line\n");
    let remote = dir.write("remote.txt", "same\nbase line\n");
    let out = dir.path("merged.txt");

    // Base-less two-file merge shape (git mergetool without common ancestor):
    // identical files are not a conflict and are written directly.
    let identical_a = dir.write("a.txt", "identical\n");
    let identical_b = dir.write("b.txt", "identical\n");
    let output = run(&[
        "--auto",
        "--L1",
        "merged.txt (Local)",
        "--L2",
        "merged.txt (Remote)",
        "-o",
        path_str(&out),
        path_str(&identical_a),
        path_str(&identical_b),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "identical\n");

    // --base form: A=base, positional B, positional C.
    let out_base = dir.path("merged-base.txt");
    let output = run(&[
        "--auto",
        "-b",
        path_str(&base),
        "-o",
        path_str(&out_base),
        path_str(&local),
        path_str(&remote),
    ]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        std::fs::read_to_string(&out_base).unwrap(),
        "same\nlocal line\n"
    );
}

#[test]
fn auto_merge_ignored_without_output() {
    // --auto without -o warns; with missing inputs it exits 1 before any GUI.
    let dir = TempDir::new("no-output");
    let a = dir.path("missing-a.txt");
    let b = dir.path("missing-b.txt");
    let output = run(&["--auto", path_str(&a), path_str(&b)]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--auto"));
    assert!(stderr.contains("无法读取"));
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn config_overrides_apply_with_precedence_and_validation() {
    let dir = TempDir::new("config");
    let base = dir.write("base.txt", "x = 1;\n");
    let local = dir.write("local.txt", "x  =  1;\n");
    let remote = dir.write("remote.txt", "x   =   1;\n");
    let out = dir.path("out.txt");
    let cfg = dir.write(
        "config.json",
        r#"{"white_space_3file_default":1,"ignorable_cmdline_options":"-custom;-query"}"#,
    );

    // Config file applies (A = base) and its ignorable option is accepted.
    let from_config = run(&[
        "--config",
        path_str(&cfg),
        "--auto",
        "-custom",
        "-o",
        path_str(&out),
        path_str(&base),
        path_str(&local),
        path_str(&remote),
    ]);
    assert_eq!(
        from_config.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&from_config.stderr)
    );
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "x = 1;\n");

    // --cs overrides the config file (C = remote).
    let from_cs = run(&[
        "--cs",
        "WhiteSpace3FileMergeDefault=C",
        "--config",
        path_str(&cfg),
        "--auto",
        "-o",
        path_str(&out),
        path_str(&base),
        path_str(&local),
        path_str(&remote),
    ]);
    assert_eq!(
        from_cs.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&from_cs.stderr)
    );
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "x   =   1;\n");

    // Default ignorable options are accepted without a config file.
    let simple_base = dir.write("simple-base.txt", "a\n");
    let simple_local = dir.write("simple-local.txt", "b\n");
    let simple_remote = dir.write("simple-remote.txt", "a\n");
    let default_ignored = run(&[
        "--auto",
        "-u",
        "-query",
        "-html",
        "-abort",
        "-o",
        path_str(&out),
        path_str(&simple_base),
        path_str(&simple_local),
        path_str(&simple_remote),
    ]);
    assert_eq!(default_ignored.status.code(), Some(0));

    // Unknown options, unknown --cs keys and invalid values exit 2.
    let unknown_option = run(&["--not-known", path_str(&base), path_str(&local)]);
    assert_eq!(unknown_option.status.code(), Some(2));
    let custom_unknown = run(&["--config", path_str(&cfg), "-other", "a", "b"]);
    assert_eq!(custom_unknown.status.code(), Some(2));
    let unknown_key = run(&["--cs", "Nope=1", path_str(&base), path_str(&local)]);
    assert_eq!(unknown_key.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown_key.stderr).contains("未知配置键"));
    let bad_value = run(&["--cs", "FontSize=99", path_str(&base), path_str(&local)]);
    assert_eq!(bad_value.status.code(), Some(2));
    let missing_config = run(&[
        "--config",
        path_str(&dir.path("missing.json")),
        path_str(&base),
        path_str(&local),
    ]);
    assert_eq!(missing_config.status.code(), Some(2));
}

#[test]
fn confighelp_prints_keys_current_values_and_applies_cs() {
    let dir = TempDir::new("confighelp");
    let cfg = dir.write(
        "config.json",
        r#"{"theme":"dark","font_family":"Consolas"}"#,
    );
    let output = run(&[
        "--config",
        path_str(&cfg),
        "--cs",
        "FontSize=17",
        "--cs",
        "Language=English",
        "--confighelp",
    ]);
    assert_eq!(output.status.code(), Some(0));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("Theme = Dark"));
    assert!(text.contains("FontFamily = Consolas"));
    assert!(text.contains("FontSize = 17"));
    assert!(text.contains("Language = en"));
    assert!(text.contains("WhiteSpace3FileMergeDefault = 0"));
    assert!(text.contains("IgnorableCmdlineOptions = -u;-query;-html;-abort"));
}

#[test]
fn auto_merge_binary_equal_copies_and_differing_fails() {
    let dir = TempDir::new("binary");
    let raw = b"abc\0def";
    let a = dir.path("a.bin");
    let b = dir.path("b.bin");
    let d = dir.path("d.bin");
    std::fs::write(&a, raw).unwrap();
    std::fs::write(&b, raw).unwrap();
    std::fs::write(&d, b"abc\0xyz").unwrap();
    let out = dir.path("out.bin");

    let ok = run(&["--auto", "-o", path_str(&out), path_str(&a), path_str(&b)]);
    assert_eq!(ok.status.code(), Some(0));
    assert_eq!(std::fs::read(&out).unwrap(), raw);

    let fail = run(&[
        "--auto",
        "-o",
        path_str(&dir.path("out2.bin")),
        path_str(&a),
        path_str(&d),
    ]);
    assert_eq!(fail.status.code(), Some(1));
    assert!(!dir.path("out2.bin").exists());
}
