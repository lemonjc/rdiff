use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn git_command(program: &str) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

pub const TOOL_NAME: &str = "rdiff";

const KEY_DIFF_TOOL: &str = "diff.tool";
const KEY_DIFF_GUI_TOOL: &str = "diff.guitool";
const KEY_MERGE_TOOL: &str = "merge.tool";
const KEY_MERGE_GUI_TOOL: &str = "merge.guitool";
const KEY_DIFFTOOL_CMD: &str = "difftool.rdiff.cmd";
const KEY_MERGETOOL_CMD: &str = "mergetool.rdiff.cmd";
const KEY_MERGETOOL_TRUST_EXIT_CODE: &str = "mergetool.rdiff.trustExitCode";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GitScope {
    Global,
    Local,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GitTarget {
    Global,
    Local(PathBuf),
    /// Direct config-file target used by tests and embedders.
    #[allow(dead_code)]
    File(PathBuf),
}

impl GitTarget {
    pub fn is_file(&self) -> bool {
        matches!(self, Self::File(_))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GitConfigBackend {
    pub program: String,
    pub target: GitTarget,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitIntegrationStatus {
    pub git_available: bool,
    pub git_version: Option<String>,
    pub default_diff_tool: Option<String>,
    pub default_gui_diff_tool: Option<String>,
    pub default_merge_tool: Option<String>,
    pub default_gui_merge_tool: Option<String>,
    pub diff_cmd: Option<String>,
    pub merge_cmd: Option<String>,
    pub trust_exit_code: bool,
    pub error: Option<String>,
}

impl GitIntegrationStatus {
    pub fn diff_ready(&self) -> bool {
        self.default_diff_tool.as_deref() == Some(TOOL_NAME)
            && self.default_gui_diff_tool.as_deref() == Some(TOOL_NAME)
            && self.diff_cmd.is_some()
    }

    pub fn merge_ready(&self) -> bool {
        self.default_merge_tool.as_deref() == Some(TOOL_NAME)
            && self.default_gui_merge_tool.as_deref() == Some(TOOL_NAME)
            && self.merge_cmd.is_some()
            && self.trust_exit_code
    }
}

impl GitConfigBackend {
    pub fn global() -> Self {
        Self {
            program: "git".to_owned(),
            target: GitTarget::Global,
        }
    }

    pub fn new(program: impl Into<String>, target: GitTarget) -> Self {
        Self {
            program: program.into(),
            target,
        }
    }

    pub fn inspect(&self) -> GitIntegrationStatus {
        let mut status = GitIntegrationStatus::default();
        match self.git_version() {
            Ok(version) => {
                status.git_available = true;
                status.git_version = Some(version);
            }
            Err(error) => {
                status.error = Some(error);
                return status;
            }
        }
        let result = (|| -> Result<(), String> {
            status.default_diff_tool = self.get_key(KEY_DIFF_TOOL)?;
            status.default_gui_diff_tool = self.get_key(KEY_DIFF_GUI_TOOL)?;
            status.default_merge_tool = self.get_key(KEY_MERGE_TOOL)?;
            status.default_gui_merge_tool = self.get_key(KEY_MERGE_GUI_TOOL)?;
            status.diff_cmd = self.get_key(KEY_DIFFTOOL_CMD)?;
            status.merge_cmd = self.get_key(KEY_MERGETOOL_CMD)?;
            status.trust_exit_code = self
                .get_key(KEY_MERGETOOL_TRUST_EXIT_CODE)?
                .map(|value| parse_git_bool(&value))
                .unwrap_or(false);
            Ok(())
        })();
        if let Err(error) = result {
            status.error = Some(error);
        }
        status
    }

    pub fn install_diff(&self, executable: &Path) -> Result<(), String> {
        let diff_cmd = diff_tool_command(executable);
        // Write the tool-specific key first so a partial failure does not switch
        // the user's default diff tool to a missing command.
        self.set_key(KEY_DIFFTOOL_CMD, &diff_cmd)?;
        self.set_key(KEY_DIFF_TOOL, TOOL_NAME)?;
        self.set_key(KEY_DIFF_GUI_TOOL, TOOL_NAME)?;
        Ok(())
    }

    pub fn install_merge(&self, executable: &Path) -> Result<(), String> {
        let merge_cmd = merge_tool_command(executable);
        // Write tool-specific keys first so a partial failure does not switch
        // the user's default merge tool to a missing command.
        self.set_key(KEY_MERGETOOL_CMD, &merge_cmd)?;
        self.set_key(KEY_MERGETOOL_TRUST_EXIT_CODE, "true")?;
        self.set_key(KEY_MERGE_TOOL, TOOL_NAME)?;
        self.set_key(KEY_MERGE_GUI_TOOL, TOOL_NAME)?;
        Ok(())
    }

    #[cfg(test)]
    pub fn install(&self, executable: &Path) -> Result<(), String> {
        self.install_diff(executable)?;
        self.install_merge(executable)
    }

    pub fn uninstall_diff(&self) -> Result<(), String> {
        let diff_tool = self.get_key(KEY_DIFF_TOOL)?;
        let diff_gui_tool = self.get_key(KEY_DIFF_GUI_TOOL)?;
        self.unset_key(KEY_DIFFTOOL_CMD)?;
        if diff_tool.as_deref() == Some(TOOL_NAME) {
            self.unset_key(KEY_DIFF_TOOL)?;
        }
        if diff_gui_tool.as_deref() == Some(TOOL_NAME) {
            self.unset_key(KEY_DIFF_GUI_TOOL)?;
        }
        Ok(())
    }

    pub fn uninstall_merge(&self) -> Result<(), String> {
        let merge_tool = self.get_key(KEY_MERGE_TOOL)?;
        let merge_gui_tool = self.get_key(KEY_MERGE_GUI_TOOL)?;
        self.unset_key(KEY_MERGETOOL_CMD)?;
        self.unset_key(KEY_MERGETOOL_TRUST_EXIT_CODE)?;
        if merge_tool.as_deref() == Some(TOOL_NAME) {
            self.unset_key(KEY_MERGE_TOOL)?;
        }
        if merge_gui_tool.as_deref() == Some(TOOL_NAME) {
            self.unset_key(KEY_MERGE_GUI_TOOL)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn uninstall(&self) -> Result<(), String> {
        self.uninstall_diff()?;
        self.uninstall_merge()
    }

    pub fn detect_repo_root(program: &str, start_dir: &Path) -> Result<PathBuf, String> {
        let output = git_command(program)
            .arg("-C")
            .arg(start_dir)
            .args(["rev-parse", "--show-toplevel"])
            .output()
            .map_err(|error| format!("无法执行 {program}：{error}"))?;
        if !output.status.success() {
            let message = stderr_line(&output);
            return Err(if message.is_empty() {
                "未检测到 Git 仓库".to_owned()
            } else {
                format!("未检测到 Git 仓库：{message}")
            });
        }
        let root = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if root.is_empty() {
            return Err("未检测到 Git 仓库".to_owned());
        }
        Ok(PathBuf::from(root))
    }

    fn git_version(&self) -> Result<String, String> {
        let output = git_command(&self.program)
            .arg("--version")
            .output()
            .map_err(|error| format!("无法执行 {}：{error}", self.program))?;
        if !output.status.success() {
            return Err(format!(
                "{} --version 失败：{}",
                self.program,
                stderr_line(&output)
            ));
        }
        let version = String::from_utf8_lossy(&output.stdout)
            .lines()
            .next()
            .unwrap_or_default()
            .trim()
            .to_owned();
        Ok(if version.is_empty() {
            "git".to_owned()
        } else {
            version
        })
    }

    fn config_prefix(&self) -> Vec<OsString> {
        let mut args = Vec::new();
        if let GitTarget::Local(root) = &self.target {
            args.push(OsString::from("-C"));
            args.push(root.as_os_str().to_os_string());
        }
        args.push(OsString::from("config"));
        match &self.target {
            GitTarget::Global => args.push(OsString::from("--global")),
            GitTarget::Local(_) => args.push(OsString::from("--local")),
            GitTarget::File(path) => {
                args.push(OsString::from("--file"));
                args.push(path.as_os_str().to_os_string());
            }
        }
        args
    }

    fn run(&self, args: &[OsString]) -> Result<Output, String> {
        git_command(&self.program)
            .args(args)
            .output()
            .map_err(|error| format!("无法执行 {}：{error}", self.program))
    }

    fn get_key(&self, key: &str) -> Result<Option<String>, String> {
        let mut args = self.config_prefix();
        args.push(OsString::from("--get"));
        args.push(OsString::from(key));
        let output = self.run(&args)?;
        match output.status.code() {
            Some(0) => Ok(Some(
                String::from_utf8_lossy(&output.stdout)
                    .trim_end_matches(['\r', '\n'])
                    .to_owned(),
            )),
            Some(1) => Ok(None),
            _ => Err(format!("读取 {key} 失败：{}", stderr_line(&output))),
        }
    }

    fn set_key(&self, key: &str, value: &str) -> Result<(), String> {
        let mut args = self.config_prefix();
        args.push(OsString::from(key));
        args.push(OsString::from(value));
        let output = self.run(&args)?;
        if output.status.success() {
            Ok(())
        } else {
            Err(format!("写入 {key} 失败：{}", stderr_line(&output)))
        }
    }

    fn unset_key(&self, key: &str) -> Result<(), String> {
        let mut args = self.config_prefix();
        args.push(OsString::from("--unset-all"));
        args.push(OsString::from(key));
        let output = self.run(&args)?;
        if output.status.success() || matches!(output.status.code(), Some(1 | 5)) {
            Ok(())
        } else {
            Err(format!("移除 {key} 失败：{}", stderr_line(&output)))
        }
    }
}

fn parse_git_bool(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "true" | "yes" | "on" | "1"
    )
}

fn stderr_line(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

pub fn shell_quote_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let text = if cfg!(windows) {
        raw.replace('\\', "/")
    } else {
        raw.into_owned()
    };
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for ch in text.chars() {
        if matches!(ch, '\\' | '"' | '$' | '`') {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    quoted
}

pub fn diff_tool_command(executable: &Path) -> String {
    format!(
        "{} --L1 \"$MERGED (A)\" --L2 \"$MERGED (B)\" \"$LOCAL\" \"$REMOTE\"",
        shell_quote_path(executable)
    )
}

pub fn merge_tool_command(executable: &Path) -> String {
    format!(
        "{} --auto --L1 \"$MERGED (Base)\" --L2 \"$MERGED (Local)\" --L3 \"$MERGED (Remote)\" -o \"$MERGED\" \"$BASE\" \"$LOCAL\" \"$REMOTE\"",
        shell_quote_path(executable)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempConfig {
        path: PathBuf,
    }

    impl TempConfig {
        fn new(name: &str) -> Self {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "rdiff-git-test-{name}-{}-{unique}.gitconfig",
                std::process::id()
            ));
            let _ = fs::remove_file(&path);
            Self { path }
        }

        fn backend(&self) -> GitConfigBackend {
            GitConfigBackend::new("git", GitTarget::File(self.path.clone()))
        }
    }

    impl Drop for TempConfig {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    fn set_file_key(path: &Path, key: &str, value: &str) {
        let status = Command::new("git")
            .arg("config")
            .arg("--file")
            .arg(path)
            .arg(key)
            .arg(value)
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn shell_quote_escapes_shell_metacharacters() {
        let path = Path::new("C:/Program Files/rdiff$`\"x/rdiff.exe");
        assert_eq!(
            shell_quote_path(path),
            "\"C:/Program Files/rdiff\\$\\`\\\"x/rdiff.exe\""
        );
    }

    #[test]
    fn tool_commands_use_expected_git_variables() {
        let exe = Path::new("C:/Tools/rdiff/rdiff.exe");
        assert_eq!(
            diff_tool_command(exe),
            "\"C:/Tools/rdiff/rdiff.exe\" --L1 \"$MERGED (A)\" --L2 \"$MERGED (B)\" \"$LOCAL\" \"$REMOTE\""
        );
        assert_eq!(
            merge_tool_command(exe),
            "\"C:/Tools/rdiff/rdiff.exe\" --auto --L1 \"$MERGED (Base)\" --L2 \"$MERGED (Local)\" --L3 \"$MERGED (Remote)\" -o \"$MERGED\" \"$BASE\" \"$LOCAL\" \"$REMOTE\""
        );
    }

    #[test]
    fn install_inspect_uninstall_round_trip_preserves_other_config() {
        let temp = TempConfig::new("roundtrip");
        let backend = temp.backend();
        set_file_key(&temp.path, "user.name", "Tester");
        set_file_key(&temp.path, "other.tool", "keep-me");
        let exe = Path::new("C:/Tools With Space/rdiff.exe");

        backend.install(exe).unwrap();
        let status = backend.inspect();
        assert!(status.git_available);
        assert_eq!(status.default_diff_tool.as_deref(), Some("rdiff"));
        assert_eq!(status.default_gui_diff_tool.as_deref(), Some("rdiff"));
        assert_eq!(status.default_merge_tool.as_deref(), Some("rdiff"));
        assert_eq!(status.default_gui_merge_tool.as_deref(), Some("rdiff"));
        assert_eq!(
            status.diff_cmd.as_deref(),
            Some(diff_tool_command(exe).as_str())
        );
        assert_eq!(
            status.merge_cmd.as_deref(),
            Some(merge_tool_command(exe).as_str())
        );
        assert!(status.trust_exit_code);
        assert!(status.diff_ready());
        assert!(status.merge_ready());

        // Installing again is idempotent.
        backend.install(exe).unwrap();
        assert_eq!(
            backend.get_key(KEY_DIFFTOOL_CMD).unwrap().as_deref(),
            Some(diff_tool_command(exe).as_str())
        );

        backend.uninstall().unwrap();
        let status = backend.inspect();
        assert_eq!(status.default_diff_tool, None);
        assert_eq!(status.default_gui_diff_tool, None);
        assert_eq!(status.default_merge_tool, None);
        assert_eq!(status.default_gui_merge_tool, None);
        assert_eq!(status.diff_cmd, None);
        assert_eq!(status.merge_cmd, None);
        assert!(!status.trust_exit_code);
        assert_eq!(
            backend.get_key("user.name").unwrap().as_deref(),
            Some("Tester")
        );
        assert_eq!(
            backend.get_key("other.tool").unwrap().as_deref(),
            Some("keep-me")
        );
        // Removing absent keys is a no-op.
        backend.uninstall().unwrap();
    }

    #[test]
    fn diff_and_merge_operations_are_independent() {
        let temp = TempConfig::new("split");
        let backend = temp.backend();
        let exe = Path::new("C:/Tools/rdiff/rdiff.exe");

        backend.install_diff(exe).unwrap();
        let status = backend.inspect();
        assert!(status.diff_ready());
        assert_eq!(status.default_gui_diff_tool.as_deref(), Some("rdiff"));
        assert!(!status.merge_ready());
        assert_eq!(status.default_merge_tool, None);
        assert_eq!(status.default_gui_merge_tool, None);
        assert_eq!(status.merge_cmd, None);
        assert!(!status.trust_exit_code);

        backend.install_merge(exe).unwrap();
        let status = backend.inspect();
        assert!(status.diff_ready());
        assert!(status.merge_ready());

        backend.uninstall_diff().unwrap();
        let status = backend.inspect();
        assert!(!status.diff_ready());
        assert_eq!(status.default_diff_tool, None);
        assert_eq!(status.default_gui_diff_tool, None);
        assert_eq!(status.diff_cmd, None);
        assert!(status.merge_ready());

        backend.uninstall_merge().unwrap();
        let status = backend.inspect();
        assert!(!status.diff_ready());
        assert!(!status.merge_ready());
        assert_eq!(status.default_merge_tool, None);
        assert_eq!(status.default_gui_merge_tool, None);
        assert_eq!(status.merge_cmd, None);
        assert!(!status.trust_exit_code);
    }

    #[test]
    fn uninstall_keeps_defaults_changed_to_another_tool() {
        let temp = TempConfig::new("other-tool");
        let backend = temp.backend();
        let exe = Path::new("C:/Tools/rdiff/rdiff.exe");
        backend.install(exe).unwrap();
        set_file_key(&temp.path, "diff.tool", "meld");
        set_file_key(&temp.path, "diff.guitool", "bcompare");
        set_file_key(&temp.path, "merge.tool", "kdiff3");
        set_file_key(&temp.path, "merge.guitool", "bcompare");
        backend.uninstall().unwrap();
        let status = backend.inspect();
        assert_eq!(status.default_diff_tool.as_deref(), Some("meld"));
        assert_eq!(status.default_gui_diff_tool.as_deref(), Some("bcompare"));
        assert_eq!(status.default_merge_tool.as_deref(), Some("kdiff3"));
        assert_eq!(status.default_gui_merge_tool.as_deref(), Some("bcompare"));
        assert_eq!(status.diff_cmd, None);
        assert_eq!(status.merge_cmd, None);
        assert!(!status.trust_exit_code);
    }

    #[test]
    fn local_target_writes_repository_config() {
        let repo = std::env::temp_dir().join(format!(
            "rdiff-git-local-repo-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&repo).unwrap();
        let init = Command::new("git")
            .arg("init")
            .arg("-q")
            .arg(&repo)
            .status()
            .unwrap();
        assert!(init.success());
        let backend = GitConfigBackend::new("git", GitTarget::Local(repo.clone()));
        let exe = Path::new("C:/Tools/rdiff/rdiff.exe");
        backend.install(exe).unwrap();
        let status = backend.inspect();
        assert!(status.diff_ready());
        assert!(status.merge_ready());
        backend.uninstall().unwrap();
        let status = backend.inspect();
        assert_eq!(status.default_diff_tool, None);
        assert_eq!(status.default_merge_tool, None);
        let _ = fs::remove_dir_all(&repo);
    }

    #[test]
    fn missing_git_reports_error_without_panicking() {
        let temp = TempConfig::new("missing");
        let backend = GitConfigBackend::new(
            "rdiff-definitely-missing-git-binary",
            GitTarget::File(temp.path.clone()),
        );
        let status = backend.inspect();
        assert!(!status.git_available);
        assert!(status.error.unwrap().contains("无法执行"));
        assert!(
            backend
                .install(Path::new("C:/Tools/rdiff/rdiff.exe"))
                .is_err()
        );
    }

    #[test]
    fn detects_git_repository_root() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = GitConfigBackend::detect_repo_root("git", repo).unwrap();
        assert!(root.join(".git").exists() || root.join("Cargo.toml").exists());
        let not_repo = std::env::temp_dir().join(format!(
            "rdiff-not-a-repo-{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&not_repo).unwrap();
        let result = GitConfigBackend::detect_repo_root("git", &not_repo);
        let _ = fs::remove_dir(&not_repo);
        assert!(result.is_err());
    }
}
