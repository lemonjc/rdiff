//! Loading inputs, computing alignment/merge state and the headless `--auto`
//! path.

use std::path::PathBuf;

use rdiff_core::{
    AlignRow, DiffOptions, MergeDoc, OutputSettings, SourceText, align_rows,
    default_output_settings, encode_text, serialize_lines,
};

use crate::cli::Cli;

/// A prepared text session (diff or merge).
pub struct TextSession {
    pub sources: Vec<SourceText>,
    pub three_way: bool,
    pub merge: bool,
    pub rows: Vec<AlignRow>,
    pub doc: Option<MergeDoc>,
    pub output: Option<PathBuf>,
    pub output_settings: OutputSettings,
    pub options: DiffOptions,
    pub aliases: [Option<String>; 3],
}

/// Binary input handling result.
pub struct BinarySession {
    pub sources: Vec<SourceText>,
    /// Index of a source whose bytes can be written to the output directly
    /// (files are equal, or one side equals the other two).
    pub copy_source: Option<usize>,
}

#[allow(clippy::large_enum_variant)]
pub enum Prepared {
    Text(TextSession),
    Binary(BinarySession),
}

/// Load the input files and compute alignment (and merge document in merge
/// mode).
pub fn prepare(cli: &Cli) -> Result<Prepared, String> {
    let mut sources = Vec::with_capacity(cli.files.len());
    for path in &cli.files {
        let source =
            SourceText::load(path).map_err(|err| format!("无法读取 {}: {err}", path.display()))?;
        sources.push(source);
    }
    let aliases = cli.aliases();

    if sources.iter().any(|source| source.is_binary) {
        let copy_source = binary_copy_source(&sources);
        return Ok(Prepared::Binary(BinarySession {
            sources,
            copy_source,
        }));
    }

    let a = sources[0].lines.clone();
    let b = sources[1].lines.clone();
    let c = sources.get(2).map(|source| source.lines.clone());
    let three_way = c.is_some();
    let options = DiffOptions::default();
    let rows = match &c {
        Some(c) => {
            align_rows(&a, &b, Some(c), &options, &[]).expect("no manual anchors cannot fail")
        }
        None => rdiff_core::align_two(&a, &b, &options),
    };

    let merge = cli.merge_mode();
    let (doc, rows) = if merge {
        let doc = MergeDoc::new(a, b, c, rows);
        let rows = doc.rows.clone();
        (Some(doc), rows)
    } else {
        (None, rows)
    };
    let output_settings = default_output_settings(&sources[0], &sources[1], sources.get(2));

    Ok(Prepared::Text(TextSession {
        sources,
        three_way,
        merge,
        rows,
        doc,
        output: cli.output.clone(),
        output_settings,
        options,
        aliases,
    }))
}

/// Pick a source to copy for binary files (KDiff3's `--auto` logic).
fn binary_copy_source(sources: &[SourceText]) -> Option<usize> {
    if sources.len() == 2 {
        return (sources[0].raw == sources[1].raw).then_some(0);
    }
    if sources.len() == 3 {
        if sources[1].raw == sources[2].raw {
            return Some(2);
        }
        if sources[0].raw == sources[1].raw {
            return Some(2);
        }
        if sources[0].raw == sources[2].raw {
            return Some(1);
        }
    }
    None
}

/// Write serialized merge output to `path`.
pub fn write_output(path: &std::path::Path, session: &TextSession) -> Result<(), String> {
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
    std::fs::write(path, bytes).map_err(|err| format!("写入 {} 失败: {err}", path.display()))
}

/// Headless `--auto` handling. Returns `Ok(Some(exit_code))` when handled
/// without a window, `Ok(None)` when conflicts remain and the GUI must open.
pub fn try_auto_save(prepared: &Prepared, cli: &Cli) -> Result<Option<i32>, String> {
    if !cli.auto {
        return Ok(None);
    }
    let Some(output) = &cli.output else {
        return Ok(None);
    };
    match prepared {
        Prepared::Binary(session) => match session.copy_source {
            Some(index) => {
                std::fs::write(output, &session.sources[index].raw)
                    .map_err(|err| format!("写入 {} 失败: {err}", output.display()))?;
                Ok(Some(0))
            }
            None => Err("二进制文件不同，无法文本合并".to_owned()),
        },
        Prepared::Text(session) => {
            if !session.merge {
                return Ok(None);
            }
            let Some(doc) = &session.doc else {
                return Ok(None);
            };
            if doc.unsolved_conflicts() > 0 {
                return Ok(None);
            }
            write_output(output, session)?;
            Ok(Some(0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli;
    use std::path::Path;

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
        let prepared = prepare(&cli).unwrap();
        let result = try_auto_save(&prepared, &cli).unwrap();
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
        let prepared = prepare(&cli).unwrap();
        let result = try_auto_save(&prepared, &cli).unwrap();
        assert_eq!(result, None);
        assert!(!out.exists());
        match &prepared {
            Prepared::Text(session) => {
                assert_eq!(session.doc.as_ref().unwrap().unsolved_conflicts(), 1);
            }
            Prepared::Binary(_) => panic!("expected text session"),
        }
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
        let prepared = prepare(&cli).unwrap();
        assert!(matches!(
            &prepared,
            Prepared::Binary(BinarySession {
                copy_source: Some(_),
                ..
            })
        ));
        let result = try_auto_save(&prepared, &cli).unwrap();
        assert_eq!(result, Some(0));
        assert_eq!(std::fs::read(&out).unwrap(), b"abc\0def");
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
        let prepared = prepare(&cli).unwrap();
        assert!(try_auto_save(&prepared, &cli).is_err());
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
        let prepared = prepare(&cli).unwrap();
        assert_eq!(try_auto_save(&prepared, &cli).unwrap(), Some(0));
        assert_eq!(std::fs::read(&out).unwrap(), b"a\r\nB\r\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn manual_anchors_can_be_applied_through_core() {
        // Regression guard for manual alignment path used by the GUI.
        let a = vec!["start".to_owned(), "x".to_owned(), "end".to_owned()];
        let b = vec![
            "start".to_owned(),
            "y".to_owned(),
            "x".to_owned(),
            "end".to_owned(),
        ];
        let opts = DiffOptions::default();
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
        let anchored = align_rows(&a, &b, None, &opts, &anchors).unwrap();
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
}
