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
