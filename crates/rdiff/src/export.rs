//! Self-contained HTML comparison report (used by `Ctrl+P` and printable from
//! a browser; GPUI has no native print API).

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::session::Session;
use crate::view_model::{InputModel, OutputModel, highlight_ranges, row_line};

pub fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Escape `text` and wrap the given char ranges in `<span class="fine">`.
fn highlight_html(text: &str, ranges: &[(usize, usize)]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut masked = vec![false; chars.len()];
    for &(start, end) in ranges {
        for flag in masked.iter_mut().take(end.min(chars.len())).skip(start) {
            *flag = true;
        }
    }
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        let flag = masked[i];
        let start = i;
        while i < chars.len() && masked[i] == flag {
            i += 1;
        }
        let piece: String = chars[start..i].iter().collect();
        if flag {
            let _ = write!(out, "<span class=\"fine\">{}</span>", escape_html(&piece));
        } else {
            out.push_str(&escape_html(&piece));
        }
    }
    out
}

fn translate(locale: &str, key: &str) -> String {
    rust_i18n::t!(key, locale = locale).to_string()
}

fn translate_args(locale: &str, key: &str, args: &[(&str, &str)]) -> String {
    let mut text = translate(locale, key);
    for (name, value) in args {
        text = text.replace(&format!("%{{{name}}}"), value);
    }
    text
}

/// Render the current comparison as a standalone HTML document (Chinese).
#[cfg(test)]
pub fn render_html(session: &Session) -> String {
    render_html_for(session, "zh-CN")
}

/// Render the comparison as standalone HTML in the requested UI locale.
pub fn render_html_for(session: &Session, locale: &str) -> String {
    let labels = session.pane_labels();
    let side_count = session.inputs.len().min(3);
    let merge_output = session.merge.then_some(session.doc.as_ref()).flatten();
    let conflict_label = translate(locale, "«合并冲突»");
    let output_model =
        merge_output.map(|doc| OutputModel::build_with_placeholder(doc, &conflict_label));
    let input_model = InputModel::build(
        &session.rows,
        session.three_way(),
        session.merge_active(),
        session.doc.as_ref(),
    );

    let html_lang = if locale.starts_with("en") {
        "en"
    } else {
        "zh-CN"
    };
    let title = translate(locale, "rdiff 对照视图");
    let mut html = String::new();
    let _ = write!(
        html,
        "<!DOCTYPE html><html lang=\"{html_lang}\"><head><meta charset=\"utf-8\"><title>{}</title><style>",
        escape_html(&title)
    );
    html.push_str(
        "body{font-family:system-ui,'Segoe UI',sans-serif;margin:24px;color:#1f2328;background:#fff}\
h1{font-size:18px;margin:0 0 12px}\
.meta{color:#57606a;font-size:12px;margin-bottom:16px}\
table{border-collapse:collapse;width:100%;table-layout:fixed;font-family:ui-monospace,Consolas,monospace;font-size:13px}\
th,td{border:1px solid #d0d7de;padding:2px 6px;vertical-align:top;white-space:pre-wrap;word-break:break-word}\
th{background:#f6f8fa;text-align:left;font-family:system-ui,sans-serif}\
.ln{color:#8c959f;text-align:right;width:5ch;user-select:none}\
.fine{background:#ffe082}\
.changed{background:#eaf5ff}\
.conflict{background:#ffebe9}\
.ws{background:#fff8c5}\
.missing{color:#8c959f;font-style:italic}\
.output-cell{background:#f6f8fa}\
.output-line{display:block}\
.output-conflict{color:#b42318}\
.output-edited{background:#fff8c5}\
.marker{display:inline-block;width:2ch;font-weight:600}\
</style></head><body>",
    );
    let mode = if merge_output.is_some() {
        translate(locale, "合并对照")
    } else if side_count == 3 {
        translate(locale, "三路 diff")
    } else {
        translate(locale, "双栏 diff")
    };
    let _ = write!(html, "<h1>rdiff — {}</h1>", escape_html(&mode));
    let _ = write!(
        html,
        "<div class=\"meta\">{}</div>",
        escape_html(&translate_args(
            locale,
            "共 %{count} 对齐行",
            &[("count", &session.rows.len().to_string())]
        ))
    );
    let _ = write!(
        html,
        "<table><thead><tr><th>{}</th>",
        escape_html(&translate(locale, "行"))
    );
    let roles = ["A", "B", "C"];
    for (side, role) in roles.iter().enumerate().take(side_count) {
        let label = labels.get(side).cloned().unwrap_or_default();
        let _ = write!(html, "<th>{}: {}</th>", role, escape_html(&label));
    }
    if output_model.is_some() {
        let _ = write!(
            html,
            "<th>{}</th>",
            escape_html(&translate(locale, "合并输出"))
        );
    }
    html.push_str("</tr></thead><tbody>");

    for (row_idx, row) in session.rows.iter().enumerate() {
        html.push_str("<tr>");
        let row_class = if input_model.conflict[row_idx] {
            "conflict"
        } else if input_model.whitespace_only[row_idx] {
            "ws"
        } else if input_model.changed[row_idx] {
            "changed"
        } else {
            ""
        };
        let _ = write!(html, "<td class=\"ln\">{}</td>", row_idx + 1);
        for side in 0..side_count {
            html.push_str("<td");
            if !row_class.is_empty() {
                let _ = write!(html, " class=\"{row_class}\"");
            }
            html.push('>');
            if let Some(line_idx) = row_line(row, side)
                && let Some(line) = session
                    .inputs
                    .get(side)
                    .and_then(|slot| slot.source.lines.get(line_idx))
            {
                let ranges = highlight_ranges(row, side);
                let _ = write!(
                    html,
                    "<span class=\"ln\">{}</span> {}",
                    line_idx + 1,
                    highlight_html(line, &ranges)
                );
            } else {
                html.push_str("<span class=\"missing\">∅</span>");
            }
            html.push_str("</td>");
        }
        if let Some(model) = &output_model {
            html.push_str("<td class=\"output-cell\">");
            if let Some(group_idx) = model
                .groups
                .iter()
                .position(|group| group.rows.start == row_idx)
            {
                let range = model.group_rows[group_idx].clone();
                for out_row in range {
                    let view = &model.rows[out_row];
                    let marker = if view.conflict {
                        "?"
                    } else if view.edited {
                        "m"
                    } else if let Some(side) = view.source {
                        side.label()
                    } else {
                        ""
                    };
                    let class = if view.conflict {
                        "output-line output-conflict"
                    } else if view.edited {
                        "output-line output-edited"
                    } else {
                        "output-line"
                    };
                    let _ = write!(
                        html,
                        "<span class=\"{class}\"><span class=\"marker\">{}</span>{}</span>",
                        escape_html(marker),
                        escape_html(&view.text)
                    );
                }
            }
            html.push_str("</td>");
        }
        html.push_str("</tr>");
    }
    html.push_str("</tbody></table></body></html>");
    html
}

/// Write the HTML report to a temp file (or `dir`) and return its path.
#[cfg(test)]
pub fn write_html_report(session: &Session, dir: Option<&Path>) -> std::io::Result<PathBuf> {
    write_html_report_for(session, dir, "zh-CN")
}

/// Write the HTML report using the requested UI locale.
pub fn write_html_report_for(
    session: &Session,
    dir: Option<&Path>,
    locale: &str,
) -> std::io::Result<PathBuf> {
    let dir = dir
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    std::fs::create_dir_all(&dir)?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = dir.join(format!("rdiff-diff-{}-{stamp}.html", std::process::id()));
    std::fs::write(&path, render_html_for(session, locale))?;
    Ok(path)
}

/// Open a local file in the system default browser. Returns the command
/// error if spawning fails.
pub fn open_in_browser(path: &Path) -> std::io::Result<()> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .spawn()?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(path).spawn()?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open").arg(path).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{InputOrigin, InputSlot};
    use rdiff_core::SourceText;

    fn slot(name: &str, text: &str) -> InputSlot {
        InputSlot {
            source: SourceText::from_text(text),
            origin: InputOrigin::Memory {
                name: name.to_owned(),
            },
            encoding_manual: false,
        }
    }

    fn session(files: &[(&str, &str)], merge: bool) -> Session {
        let mut session = Session {
            inputs: files.iter().map(|(n, t)| slot(n, t)).collect(),
            merge,
            ..Session::empty()
        };
        session.compute(&[]).unwrap();
        session
    }

    #[test]
    fn html_escapes_text_and_marks_two_and_three_way_columns() {
        let s = session(
            &[
                ("a.html", "<script>alert('x')</script>\nplain\n"),
                ("b.html", "<script>alert(\"x\")</script>\nchanged\n"),
            ],
            false,
        );
        let html = render_html(&s);
        assert!(!html.contains("<script>alert"));
        assert!(html.contains("&lt;script&gt;alert("));
        assert!(html.contains("&#39;x&#39;"));
        assert!(html.contains("&lt;/script&gt;"));
        assert!(html.contains("A: a.html"));
        assert!(html.contains("B: b.html"));
        assert!(!html.contains("C:"));
        assert!(!html.contains("合并输出"));
        assert!(html.contains("class=\"changed\""));
        assert!(html.contains("class=\"fine\""));

        let s3 = session(
            &[
                ("a.html", "one\n"),
                ("b.html", "one\n"),
                ("c.html", "one\n"),
            ],
            false,
        );
        let html3 = render_html(&s3);
        assert!(html3.contains("C: c.html"));
        assert!(html3.contains("共 1 对齐行"));

        let s_missing = session(&[("a", "x\ny\n"), ("b", "x\n")], false);
        assert!(render_html(&s_missing).contains("class=\"missing\""));
    }

    #[test]
    fn merge_html_adds_output_column_with_markers_and_conflict_class() {
        let s = session(
            &[
                ("base", "base\n"),
                ("local", "local\n"),
                ("remote", "remote\n"),
            ],
            true,
        );
        let html = render_html(&s);
        assert!(html.contains("合并输出"));
        assert!(html.contains("output-conflict"));
        assert!(html.contains("«合并冲突»"));
        assert!(html.contains("class=\"conflict\""));

        let s_delta = session(
            &[
                ("base", "a\nb\n"),
                ("local", "a\nB\n"),
                ("remote", "a\nb\n"),
            ],
            true,
        );
        let html = render_html(&s_delta);
        assert!(html.contains("output-line"));
        assert!(html.contains(">B<"));
        assert!(html.contains(">b<"));
    }

    #[test]
    fn english_html_uses_english_labels_and_placeholder() {
        let s = session(
            &[("base", "a\n"), ("local", "b\n"), ("remote", "c\n")],
            true,
        );
        let html = render_html_for(&s, "en");
        assert!(html.contains("<html lang=\"en\">"));
        assert!(html.contains("rdiff comparison view"));
        assert!(html.contains("Merge comparison"));
        assert!(html.contains("Merge output"));
        assert!(html.contains("Merge conflict"));
        assert!(html.contains("aligned rows"));
        assert!(!html.contains("合并"));
    }

    #[test]
    fn write_html_report_creates_file() {
        let dir = std::env::temp_dir().join(format!("rdiff-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = session(&[("a", "x\n"), ("b", "y\n")], false);
        let path = write_html_report(&s, Some(&dir)).unwrap();
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.starts_with("<!DOCTYPE html>"));
        assert!(content.contains("rdiff"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
