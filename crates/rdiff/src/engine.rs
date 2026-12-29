//! Session loading, startup auto-merge, output writing and the headless
//! `--auto` path.

use std::path::Path;

use rdiff_core::{encode_text, serialize_lines};

use crate::cli::Cli;
use crate::session::{InputSlot, Session};
use crate::settings::Settings;

/// Build a session from CLI arguments (0..=3 input files) and apply startup
/// auto-merge settings unless `--qall` was given.
pub fn open_session(cli: &Cli, settings: &Settings) -> Result<Session, String> {
    let mut inputs = Vec::with_capacity(cli.files.len());
    for path in &cli.files {
        inputs.push(InputSlot::from_file(path)?);
    }
    let mut session = Session {
        inputs,
        output: cli.output.clone(),
        merge: cli.merge_mode(),
        aliases: cli.aliases(),
        options: settings.diff_options(),
        ..Session::empty()
    };
    session.compute(&[])?;
    if !cli.qall {
        apply_auto_merges(&mut session, settings)?;
    }
    Ok(session)
}

/// Apply merge-start automation: whitespace conflict defaults (S2) followed
/// by regex auto-merge on start.
pub fn apply_auto_merges(session: &mut Session, settings: &Settings) -> Result<(), String> {
    if let Some(side) = settings.whitespace_default(session.inputs.len() == 3)
        && let Some(doc) = session.doc.as_mut()
    {
        doc.choose_global(side, rdiff_core::GlobalScope::UnsolvedWhitespaceConflicts);
    }
    let regex = settings.regex_auto_merge.trim();
    if settings.regex_on_merge_start
        && !regex.is_empty()
        && let Some(doc) = session.doc.as_mut()
    {
        doc.apply_regex_auto_merge(regex)
            .map_err(|err| format!("正则自动合并失败: {err}"))?;
    }
    Ok(())
}

/// `<output>.orig` backup path used before overwriting an existing file.
pub fn backup_output_path(path: &Path) -> std::path::PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".orig");
    std::path::PathBuf::from(name)
}

fn backup_existing_output(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    let backup = backup_output_path(path);
    std::fs::copy(path, &backup).map(|_| ()).map_err(|err| {
        format!(
            "备份 {} 到 {} 失败: {err}",
            path.display(),
            backup.display()
        )
    })
}

/// Serialize the merge output and write it to `path`. When
/// `create_backup` is true and `path` already exists, the previous file is
/// copied to `<path>.orig` first (overwriting an older backup); a failed
/// backup aborts the save without touching the target.
pub fn write_output(path: &Path, session: &Session, create_backup: bool) -> Result<(), String> {
    let doc = session
        .doc
        .as_ref()
        .ok_or_else(|| "没有合并结果".to_owned())?;
    let lines = doc
        .output_lines()
        .map_err(|remaining| format!("仍有 {remaining} 个未解决冲突，无法保存"))?;
    let text = serialize_lines(
        &lines,
        session.output_settings.line_ending,
        session.output_settings.final_newline,
    );
    let bytes = encode_text(
        &text,
        session.output_settings.encoding,
        session.output_settings.bom,
    );
    if create_backup {
        backup_existing_output(path)?;
    }
    std::fs::write(path, bytes).map_err(|err| format!("写入 {} 失败: {err}", path.display()))
}

/// Headless `--auto` handling. Returns `Ok(Some(exit_code))` when handled
/// without a window, `Ok(None)` when conflicts remain and the GUI must open.
pub fn try_auto_save(
    session: &Session,
    cli: &Cli,
    settings: &Settings,
) -> Result<Option<i32>, String> {
    if !cli.auto {
        return Ok(None);
    }
    let Some(output) = &cli.output else {
        return Ok(None);
    };
    if session.inputs.len() < 2 {
        return Err("--auto 需要至少两个输入文件".to_owned());
    }
    if session.is_binary {
        return match session.binary_copy_source {
            Some(index) => {
                if settings.create_backup_files {
                    backup_existing_output(output)?;
                }
                std::fs::write(output, &session.inputs[index].source.raw)
                    .map_err(|err| format!("写入 {} 失败: {err}", output.display()))?;
                Ok(Some(0))
            }
            None => Err("二进制文件不同，无法文本合并".to_owned()),
        };
    }
    if !session.merge {
        return Ok(None);
    }
    let Some(doc) = &session.doc else {
        return Ok(None);
    };
    if doc.unsolved_conflicts() > 0 {
        return Ok(None);
    }
    write_output(output, session, settings.create_backup_files)?;
    Ok(Some(0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli;
    use rdiff_core::{LineEnding, TextEncoding};
    use std::path::{Path, PathBuf};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "rdiff-test-{}-{}-{}",
            name,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_file(dir: &Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, content).unwrap();
        path
    }

    fn run_cli(items: &[&str]) -> Cli {
        let owned: Vec<String> = items.iter().map(|s| (*s).to_owned()).collect();
        cli::parse(&owned).unwrap()
    }

    #[test]
    fn clean_merge_auto_saves_without_gui() {
        let dir = temp_dir("clean-merge");
        let base = write_file(&dir, "base.txt", "top\nbase1\nbottom\n");
        let local = write_file(&dir, "local.txt", "top\nlocal1\nbottom\n");
        let remote = write_file(&dir, "remote.txt", "top\nbase1\nbottom2\n");
        let out = dir.join("out.txt");
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &Settings::default()).unwrap();
        let result = try_auto_save(&session, &cli, &Settings::default()).unwrap();
        assert_eq!(result, Some(0));
        assert_eq!(
            std::fs::read_to_string(&out).unwrap(),
            "top\nlocal1\nbottom2\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn conflict_merge_is_left_for_gui() {
        let dir = temp_dir("conflict-merge");
        let base = write_file(&dir, "base.txt", "value\n");
        let local = write_file(&dir, "local.txt", "mine\n");
        let remote = write_file(&dir, "remote.txt", "yours\n");
        let out = dir.join("out.txt");
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &Settings::default()).unwrap();
        let result = try_auto_save(&session, &cli, &Settings::default()).unwrap();
        assert_eq!(result, None);
        assert!(!out.exists());
        assert_eq!(session.doc.as_ref().unwrap().unsolved_conflicts(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_equal_inputs_copy_directly() {
        let dir = temp_dir("binary-equal");
        let a = write_file(&dir, "a.bin", "abc\0def");
        let b = write_file(&dir, "b.bin", "abc\0def");
        let c = write_file(&dir, "c.bin", "abc\0def");
        let out = dir.join("out.bin");
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            a.to_str().unwrap(),
            b.to_str().unwrap(),
            c.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &Settings::default()).unwrap();
        assert!(session.is_binary);
        assert!(session.binary_copy_source.is_some());
        let result = try_auto_save(&session, &cli, &Settings::default()).unwrap();
        assert_eq!(result, Some(0));
        assert_eq!(std::fs::read(&out).unwrap(), b"abc\0def");

        // Overwriting an existing binary output follows the same .orig rule.
        std::fs::write(&out, b"old binary").unwrap();
        assert_eq!(
            try_auto_save(&session, &cli, &Settings::default()).unwrap(),
            Some(0)
        );
        assert_eq!(std::fs::read(&out).unwrap(), b"abc\0def");
        assert_eq!(
            std::fs::read(backup_output_path(&out)).unwrap(),
            b"old binary"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn binary_differing_inputs_report_error() {
        let dir = temp_dir("binary-diff");
        let a = write_file(&dir, "a.bin", "abc\0def");
        let b = write_file(&dir, "b.bin", "abc\0xyz");
        let out = dir.join("out.bin");
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            a.to_str().unwrap(),
            b.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &Settings::default()).unwrap();
        assert!(try_auto_save(&session, &cli, &Settings::default()).is_err());
        assert!(!out.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn output_settings_follow_base_file() {
        let dir = temp_dir("output-settings");
        let base = write_file(&dir, "base.txt", "a\r\nb\r\n");
        let local = write_file(&dir, "local.txt", "a\r\nB\r\n");
        let remote = write_file(&dir, "remote.txt", "a\r\nb\r\n");
        let out = dir.join("out.txt");
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &Settings::default()).unwrap();
        assert_eq!(
            try_auto_save(&session, &cli, &Settings::default()).unwrap(),
            Some(0)
        );
        assert_eq!(std::fs::read(&out).unwrap(), b"a\r\nB\r\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_regex_merge_and_qall() {
        let dir = temp_dir("regex-start");
        let base = write_file(&dir, "base.txt", "$Id: 1 $\nkeep\n");
        let local = write_file(&dir, "local.txt", "$Id: 2 $\nkeep\n");
        let remote = write_file(&dir, "remote.txt", "$Id: 3 $\nkeep\n");
        let out = dir.join("out.txt");
        let settings = Settings {
            regex_auto_merge: r"\$Id: \d+ \$".to_owned(),
            regex_on_merge_start: true,
            ..Settings::default()
        };

        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &settings).unwrap();
        assert_eq!(session.doc.as_ref().unwrap().unsolved_conflicts(), 0);
        assert_eq!(
            try_auto_save(&session, &cli, &Settings::default()).unwrap(),
            Some(0)
        );
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "$Id: 3 $\nkeep\n");

        // --qall disables startup auto merge.
        let cli_qall = run_cli(&[
            "--qall",
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli_qall, &settings).unwrap();
        assert_eq!(session.doc.as_ref().unwrap().unsolved_conflicts(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whitespace_defaults_apply_on_start_and_qall_disables() {
        let dir = temp_dir("ws-default");
        let base = write_file(&dir, "base.txt", "x = 1;\n");
        let local = write_file(&dir, "local.txt", "x  =  1;\n");
        let remote = write_file(&dir, "remote.txt", "x   =   1;\n");
        let out = dir.join("out.txt");
        let settings = Settings {
            white_space_3file_default: 3,
            ..Settings::default()
        };
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &settings).unwrap();
        assert_eq!(session.doc.as_ref().unwrap().unsolved_conflicts(), 0);
        assert_eq!(
            try_auto_save(&session, &cli, &Settings::default()).unwrap(),
            Some(0)
        );
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "x   =   1;\n");

        let cli_qall = run_cli(&[
            "--qall",
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli_qall, &settings).unwrap();
        assert_eq!(session.doc.as_ref().unwrap().unsolved_conflicts(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whitespace_default_two_file_maps_to_a_or_b() {
        let dir = temp_dir("ws-default-2");
        let base = write_file(&dir, "base.txt", "a b\n");
        let local = write_file(&dir, "local.txt", "a  b\n");
        let out = dir.join("out.txt");
        let settings = Settings {
            white_space_2file_default: 1,
            ..Settings::default()
        };
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &settings).unwrap();
        assert_eq!(session.doc.as_ref().unwrap().unsolved_conflicts(), 0);
        assert_eq!(
            try_auto_save(&session, &cli, &Settings::default()).unwrap(),
            Some(0)
        );
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "a b\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ignore_case_setting_affects_alignment_keys() {
        let dir = temp_dir("ignore-case");
        let a = write_file(&dir, "a.txt", "Value\n");
        let b = write_file(&dir, "b.txt", "value\n");
        let settings = Settings {
            ignore_case: true,
            ..Settings::default()
        };
        let cli = run_cli(&[a.to_str().unwrap(), b.to_str().unwrap()]);
        let session = open_session(&cli, &settings).unwrap();
        assert!(session.rows[0].eq_ab);
        let plain = open_session(&cli, &Settings::default()).unwrap();
        assert!(!plain.rows[0].eq_ab);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_anchors_can_be_applied_through_core() {
        let a = vec!["start".to_owned(), "x".to_owned(), "end".to_owned()];
        let b = vec![
            "start".to_owned(),
            "y".to_owned(),
            "x".to_owned(),
            "end".to_owned(),
        ];
        let opts = rdiff_core::DiffOptions::default();
        let natural = rdiff_core::align_two(&a, &b, &opts);
        assert!(
            natural
                .iter()
                .any(|row| row.a == Some(1) && row.b == Some(2))
        );
        let anchors = vec![rdiff_core::AlignAnchor {
            a: 1..2,
            b: 1..2,
            c: None,
        }];
        let anchored = rdiff_core::align_rows(&a, &b, None, &opts, &anchors).unwrap();
        assert!(
            anchored
                .iter()
                .any(|row| row.a == Some(1) && row.b == Some(1))
        );
        assert!(
            !anchored
                .iter()
                .any(|row| row.a == Some(1) && row.b == Some(2))
        );
    }

    #[test]
    fn auto_merge_with_mixed_line_endings_writes_default_directly() {
        let dir = temp_dir("le-conflict-auto");
        let base = write_file(&dir, "base.txt", "a\nb\n");
        let local = write_file(&dir, "local.txt", "a\nB\r\n");
        let remote = write_file(&dir, "remote.txt", "a\nb\n");
        let out = dir.join("out.txt");
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &Settings::default()).unwrap();
        assert!(session.output_settings.line_ending_conflict);
        assert_eq!(session.output_settings.line_ending, LineEnding::Lf);
        assert!(session.line_ending_prompt_needed());
        // Headless --auto cannot prompt: writes with the default line ending.
        assert_eq!(
            try_auto_save(&session, &cli, &Settings::default()).unwrap(),
            Some(0)
        );
        assert_eq!(std::fs::read(&out).unwrap(), b"a\nB\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn explicit_output_encoding_and_line_ending_write_selected_bytes() {
        use crate::session::{LineEndingChoice, OutputEncodingChoice};
        let dir = temp_dir("output-choices");
        let base = write_file(&dir, "base.txt", "x\ny\n");
        let local = write_file(&dir, "local.txt", "x\r\nY\r\n");
        let remote = write_file(&dir, "remote.txt", "x\ny\n");
        let out = dir.join("out.txt");
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let mut session = open_session(&cli, &Settings::default()).unwrap();
        assert_eq!(session.output_settings.encoding, TextEncoding::Utf8);
        assert!(session.output_settings.line_ending_conflict);

        session.output_encoding_choice = OutputEncodingChoice::Encoding(TextEncoding::Utf16Le);
        session.output_line_ending_choice = LineEndingChoice::CrLf;
        session.refresh_output_settings();
        assert!(!session.output_settings.bom);
        write_output(&out, &session, false).unwrap();
        let expected: Vec<u8> = "x\r\nY\r\n"
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        assert_eq!(std::fs::read(&out).unwrap(), expected);

        // "From B" copies B's encoding and BOM.
        let local16 = dir.join("local16.txt");
        let utf16_bytes = rdiff_core::encode_text(
            &rdiff_core::serialize_lines(&["x".to_owned(), "Y".to_owned()], LineEnding::Lf, true),
            TextEncoding::Utf16Le,
            true,
        );
        std::fs::write(&local16, utf16_bytes).unwrap();
        let cli_b = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local16.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let mut session = open_session(&cli_b, &Settings::default()).unwrap();
        assert_eq!(session.inputs[0].source.encoding, TextEncoding::Utf8);
        assert_eq!(session.inputs[1].source.encoding, TextEncoding::Utf16Le);
        assert!(session.inputs[1].source.bom);
        session.output_encoding_choice = OutputEncodingChoice::Input(1);
        session.output_line_ending_choice = LineEndingChoice::Lf;
        session.refresh_output_settings();
        assert_eq!(session.output_settings.encoding, TextEncoding::Utf16Le);
        assert!(session.output_settings.bom);
        write_output(&out, &session, false).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[..2], &[0xFF, 0xFE]);
        assert_eq!(
            &bytes[2..],
            "x\r\nY\r\n"
                .replace("\r\n", "\n")
                .encode_utf16()
                .flat_map(|u| u.to_le_bytes())
                .collect::<Vec<_>>()
                .as_slice()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn output_backup_rules() {
        let dir = temp_dir("backup");
        let base = write_file(&dir, "base.txt", "a\nb\n");
        let local = write_file(&dir, "local.txt", "a\nB\n");
        let remote = write_file(&dir, "remote.txt", "a\nb\n");
        let out = dir.join("merged.txt");
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let settings = Settings::default();
        let session = open_session(&cli, &settings).unwrap();
        let backup = backup_output_path(&out);
        assert_eq!(backup, dir.join("merged.txt.orig"));

        // New file: no backup is created.
        write_output(&out, &session, settings.create_backup_files).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "a\nB\n");
        assert!(!backup.exists());

        // Existing target: previous content is copied to .orig.
        std::fs::write(&out, "old content 1\n").unwrap();
        write_output(&out, &session, true).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "a\nB\n");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "old content 1\n");

        // Existing .orig is overwritten with the current previous content.
        std::fs::write(&out, "old content 2\n").unwrap();
        write_output(&out, &session, true).unwrap();
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "a\nB\n");
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), "old content 2\n");

        // Backup failure aborts the save and leaves the target untouched.
        std::fs::remove_file(&backup).unwrap();
        std::fs::create_dir(&backup).unwrap();
        std::fs::write(&out, "keep me\n").unwrap();
        let err = write_output(&out, &session, true).unwrap_err();
        assert!(err.contains("备份"), "err: {err}");
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "keep me\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_save_respects_backup_setting() {
        let dir = temp_dir("backup-auto");
        let base = write_file(&dir, "base.txt", "a\nb\n");
        let local = write_file(&dir, "local.txt", "a\nB\n");
        let remote = write_file(&dir, "remote.txt", "a\nb\n");
        let out = dir.join("merged.txt");
        std::fs::write(&out, "old\n").unwrap();
        let cli = run_cli(&[
            "--auto",
            "-o",
            out.to_str().unwrap(),
            base.to_str().unwrap(),
            local.to_str().unwrap(),
            remote.to_str().unwrap(),
        ]);
        let session = open_session(&cli, &Settings::default()).unwrap();
        let settings = Settings {
            create_backup_files: false,
            ..Settings::default()
        };
        assert_eq!(try_auto_save(&session, &cli, &settings).unwrap(), Some(0));
        assert_eq!(std::fs::read_to_string(&out).unwrap(), "a\nB\n");
        assert!(!backup_output_path(&out).exists());

        std::fs::write(&out, "old 2\n").unwrap();
        assert_eq!(
            try_auto_save(&session, &cli, &Settings::default()).unwrap(),
            Some(0)
        );
        assert_eq!(
            std::fs::read_to_string(backup_output_path(&out)).unwrap(),
            "old 2\n"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
