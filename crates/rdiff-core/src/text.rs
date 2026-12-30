//! Text loading, encoding/line-ending detection, line splitting and
//! line-comparison helpers.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use encoding_rs::Encoding;

/// Dominant line-ending style found in a text file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    Lf,
    CrLf,
    Cr,
    Mixed,
    /// No line terminator at all (empty or single-line file without newline).
    None,
}

impl LineEnding {
    pub fn label(self) -> &'static str {
        match self {
            LineEnding::Lf => "LF",
            LineEnding::CrLf => "CRLF",
            LineEnding::Cr => "CR",
            LineEnding::Mixed => "Mixed",
            LineEnding::None => "—",
        }
    }

    /// Line ending written during serialization. `Mixed` falls back to LF.
    pub fn dominant(self) -> &'static str {
        match self {
            LineEnding::CrLf => "\r\n",
            LineEnding::Cr => "\r",
            LineEnding::Lf | LineEnding::Mixed | LineEnding::None => "\n",
        }
    }
}

/// Text encoding of a loaded source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf16Le,
    Utf16Be,
    Legacy(&'static Encoding),
}

impl TextEncoding {
    /// Explicit encodings offered by the UI pickers. Every label round-trips
    /// through [`TextEncoding::from_label`].
    pub const CHOICES: &'static [&'static str] = &[
        "UTF-8",
        "UTF-16 LE",
        "UTF-16 BE",
        "GBK",
        "GB18030",
        "Big5",
        "Shift_JIS",
        "EUC-JP",
        "EUC-KR",
        "windows-1252",
        "windows-1251",
        "ISO-8859-2",
        "KOI8-R",
    ];

    pub fn label(self) -> &'static str {
        match self {
            TextEncoding::Utf8 => "UTF-8",
            TextEncoding::Utf16Le => "UTF-16 LE",
            TextEncoding::Utf16Be => "UTF-16 BE",
            TextEncoding::Legacy(enc) => enc.name(),
        }
    }

    pub fn to_encoding(self) -> &'static Encoding {
        match self {
            TextEncoding::Utf8 => encoding_rs::UTF_8,
            TextEncoding::Utf16Le => encoding_rs::UTF_16LE,
            TextEncoding::Utf16Be => encoding_rs::UTF_16BE,
            TextEncoding::Legacy(enc) => enc,
        }
    }

    /// Resolve a displayed label or WHATWG label back to an encoding choice.
    pub fn from_label(label: &str) -> Option<Self> {
        let trimmed = label.trim();
        match trimmed.to_ascii_uppercase().as_str() {
            "UTF-8" | "UTF8" => Some(TextEncoding::Utf8),
            "UTF-16 LE" | "UTF-16LE" => Some(TextEncoding::Utf16Le),
            "UTF-16 BE" | "UTF-16BE" => Some(TextEncoding::Utf16Be),
            _ => Encoding::for_label(trimmed.as_bytes()).map(TextEncoding::Legacy),
        }
    }
}

/// A loaded input file (or an in-memory buffer).
#[derive(Clone, Debug)]
pub struct SourceText {
    pub path: Option<PathBuf>,
    pub raw: Vec<u8>,
    /// Decoded text with line endings normalized to `\n`.
    pub text: String,
    /// Lines without terminators; empty file has zero lines.
    pub lines: Vec<String>,
    pub encoding: TextEncoding,
    pub bom: bool,
    pub line_ending: LineEnding,
    pub final_newline: bool,
    pub is_binary: bool,
    pub encoding_had_errors: bool,
}

impl SourceText {
    pub fn load(path: impl AsRef<Path>) -> std::io::Result<Self> {
        let path = path.as_ref();
        let bytes = std::fs::read(path)?;
        Ok(Self::from_bytes(Some(path.to_path_buf()), bytes))
    }

    pub fn from_bytes(path: Option<PathBuf>, bytes: Vec<u8>) -> Self {
        let (decoded, encoding, bom, had_errors) = decode_bytes(&bytes);
        let (normalized, line_ending, final_newline) = normalize_newlines(&decoded);
        let is_binary = normalized.contains('\0');
        let lines = if is_binary {
            Vec::new()
        } else {
            split_lines(&normalized, final_newline)
        };
        let text = if is_binary { String::new() } else { normalized };
        SourceText {
            path,
            raw: bytes,
            text,
            lines,
            encoding,
            bom,
            line_ending,
            final_newline,
            is_binary,
            encoding_had_errors: had_errors,
        }
    }

    /// Build a source from Rust text (normalizes CRLF/CR; UTF-8 without BOM).
    pub fn from_text(text: &str) -> Self {
        Self::from_bytes(None, text.as_bytes().to_vec())
    }

    /// Re-decode the retained raw bytes with an explicit encoding override,
    /// keeping `path` and `raw` untouched. A BOM matching `encoding` is
    /// stripped and recorded in `bom`; `encoding_had_errors` reports bytes
    /// that could not be mapped.
    pub fn reload_with_encoding(&mut self, encoding: TextEncoding) {
        let (data, bom) = match encoding {
            TextEncoding::Utf8 if self.raw.starts_with(&[0xEF, 0xBB, 0xBF]) => {
                (&self.raw[3..], true)
            }
            TextEncoding::Utf16Le if self.raw.starts_with(&[0xFF, 0xFE]) => (&self.raw[2..], true),
            TextEncoding::Utf16Be if self.raw.starts_with(&[0xFE, 0xFF]) => (&self.raw[2..], true),
            _ => (self.raw.as_slice(), false),
        };
        let (decoded, had_errors) = encoding.to_encoding().decode_without_bom_handling(data);
        let decoded = decoded.into_owned();
        self.apply_decoded(&decoded, encoding, bom, had_errors);
    }

    fn apply_decoded(
        &mut self,
        decoded: &str,
        encoding: TextEncoding,
        bom: bool,
        had_errors: bool,
    ) {
        let (normalized, line_ending, final_newline) = normalize_newlines(decoded);
        let is_binary = normalized.contains('\0');
        self.lines = if is_binary {
            Vec::new()
        } else {
            split_lines(&normalized, final_newline)
        };
        self.text = if is_binary { String::new() } else { normalized };
        self.encoding = encoding;
        self.bom = bom;
        self.encoding_had_errors = had_errors;
        self.line_ending = line_ending;
        self.final_newline = final_newline;
        self.is_binary = is_binary;
    }

    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "untitled".to_owned())
    }

    pub fn line(&self, idx: usize) -> &str {
        &self.lines[idx]
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// Serialize lines with this source's encoding/BOM and the given line
    /// ending settings.
    pub fn encode_lines(
        &self,
        lines: &[String],
        line_ending: LineEnding,
        final_newline: bool,
    ) -> Vec<u8> {
        let text = serialize_lines(lines, line_ending, final_newline);
        encode_text(&text, self.encoding, self.bom)
    }
}

/// Convert raw bytes into decoded text, reporting the chosen encoding and BOM.
fn decode_bytes(bytes: &[u8]) -> (String, TextEncoding, bool, bool) {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let (text, had_errors) = encoding_rs::UTF_8.decode_without_bom_handling(&bytes[3..]);
        return (text.into_owned(), TextEncoding::Utf8, true, had_errors);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let (text, had_errors) = encoding_rs::UTF_16LE.decode_without_bom_handling(&bytes[2..]);
        return (text.into_owned(), TextEncoding::Utf16Le, true, had_errors);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let (text, had_errors) = encoding_rs::UTF_16BE.decode_without_bom_handling(&bytes[2..]);
        return (text.into_owned(), TextEncoding::Utf16Be, true, had_errors);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return (text.to_owned(), TextEncoding::Utf8, false, false);
    }
    let mut detector = chardetng::EncodingDetector::new();
    detector.feed(bytes, true);
    let encoding = detector.guess(None, true);
    let (text, _, had_errors) = encoding.decode(bytes);
    (
        text.into_owned(),
        TextEncoding::Legacy(encoding),
        false,
        had_errors,
    )
}

/// Normalize CRLF and lone CR to LF, recording the line-ending style.
fn normalize_newlines(text: &str) -> (String, LineEnding, bool) {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut lf = 0usize;
    let mut crlf = 0usize;
    let mut cr = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\r' => {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                    crlf += 1;
                    i += 2;
                } else {
                    cr += 1;
                    i += 1;
                }
                out.push('\n');
            }
            b'\n' => {
                lf += 1;
                i += 1;
                out.push('\n');
            }
            _ => {
                let start = i;
                while i < bytes.len() && bytes[i] != b'\r' && bytes[i] != b'\n' {
                    i += 1;
                }
                out.push_str(&text[start..i]);
            }
        }
    }
    let kinds = usize::from(lf > 0) + usize::from(crlf > 0) + usize::from(cr > 0);
    let style = if kinds == 0 {
        LineEnding::None
    } else if kinds > 1 {
        LineEnding::Mixed
    } else if lf > 0 {
        LineEnding::Lf
    } else if crlf > 0 {
        LineEnding::CrLf
    } else {
        LineEnding::Cr
    };
    let final_newline = matches!(bytes.last(), Some(b'\n') | Some(b'\r'));
    (out, style, final_newline)
}

fn split_lines(normalized: &str, final_newline: bool) -> Vec<String> {
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<String> = normalized.split('\n').map(str::to_owned).collect();
    if final_newline {
        lines.pop();
    }
    lines
}

/// Join lines using the given line ending style.
pub fn serialize_lines(lines: &[String], line_ending: LineEnding, final_newline: bool) -> String {
    let eol = line_ending.dominant();
    let mut out = String::with_capacity(lines.iter().map(|l| l.len() + eol.len()).sum());
    for (idx, line) in lines.iter().enumerate() {
        if idx > 0 {
            out.push_str(eol);
        }
        out.push_str(line);
    }
    if final_newline && !lines.is_empty() {
        out.push_str(eol);
    }
    out
}

/// Encode text using the selected encoding, optionally prefixing a BOM.
pub fn encode_text(text: &str, encoding: TextEncoding, bom: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 3);
    match encoding {
        TextEncoding::Utf8 => {
            if bom {
                out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            }
            out.extend_from_slice(text.as_bytes());
        }
        TextEncoding::Utf16Le => {
            if bom {
                out.extend_from_slice(&[0xFF, 0xFE]);
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_le_bytes());
            }
        }
        TextEncoding::Utf16Be => {
            if bom {
                out.extend_from_slice(&[0xFE, 0xFF]);
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&unit.to_be_bytes());
            }
        }
        TextEncoding::Legacy(enc) => {
            let (bytes, _, _) = enc.encode(text);
            out.extend_from_slice(&bytes);
        }
    }
    out
}

/// Options controlling line comparison and diffing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffOptions {
    /// Treat whitespace-only differences as equal during line matching
    /// (KDiff3 default: on).
    pub ignore_whitespace: bool,
    pub ignore_case: bool,
    /// Ignore digits when matching lines.
    pub ignore_numbers: bool,
    /// Strip C/C++ comments before line matching (`//`, `/* ... */`,
    /// string/char literals respected).
    pub ignore_comments: bool,
    /// Pair similar lines inside 2-way change blocks instead of index-wise.
    pub smart_line_pairing: bool,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            ignore_whitespace: true,
            ignore_case: false,
            ignore_numbers: false,
            ignore_comments: false,
            smart_line_pairing: false,
        }
    }
}

impl DiffOptions {
    pub fn strict() -> Self {
        Self {
            ignore_whitespace: false,
            ignore_case: false,
            ignore_numbers: false,
            ignore_comments: false,
            smart_line_pairing: false,
        }
    }
}

pub fn is_whitespace_char(c: char) -> bool {
    c == ' ' || c == '\t' || c == '\r'
}

pub fn is_whitespace_only(line: &str) -> bool {
    line.chars().all(is_whitespace_char)
}

/// Byte offset of the first non-whitespace character (whitespace is ASCII).
pub fn first_non_whitespace(line: &str) -> usize {
    line.chars()
        .take_while(|c| is_whitespace_char(*c))
        .map(char::len_utf8)
        .sum()
}

/// Normalize a line according to comparison options.
pub fn normalize_key<'a>(line: &'a str, opts: &DiffOptions) -> Cow<'a, str> {
    if !opts.ignore_whitespace && !opts.ignore_case && !opts.ignore_numbers {
        return Cow::Borrowed(line);
    }
    let mut out = String::with_capacity(line.len());
    for c in line.chars() {
        if opts.ignore_whitespace && is_whitespace_char(c) {
            continue;
        }
        if opts.ignore_numbers && c.is_ascii_digit() {
            continue;
        }
        if opts.ignore_case {
            for lower in c.to_lowercase() {
                out.push(lower);
            }
        } else {
            out.push(c);
        }
    }
    Cow::Owned(out)
}

/// Compare two lines under the given options.
pub fn lines_equal(a: &str, b: &str, opts: &DiffOptions) -> bool {
    if a == b {
        return true;
    }
    normalize_key(a, opts) == normalize_key(b, opts)
}

/// Strip C/C++ comments from one line for line matching, replacing comment
/// characters with spaces. `in_block_comment` carries `/* ... */` state
/// across lines. String and character literals are copied verbatim so comment
/// markers inside them are preserved.
pub fn strip_c_comments(line: &str, in_block_comment: &mut bool) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = 0usize;
    let n = chars.len();
    while i < n {
        if *in_block_comment {
            if i + 1 < n && chars[i] == '*' && chars[i + 1] == '/' {
                out.push(' ');
                out.push(' ');
                i += 2;
                *in_block_comment = false;
            } else {
                out.push(' ');
                i += 1;
            }
            continue;
        }
        let c = chars[i];
        if c == '/' && i + 1 < n && chars[i + 1] == '/' {
            for _ in i..n {
                out.push(' ');
            }
            break;
        }
        if c == '/' && i + 1 < n && chars[i + 1] == '*' {
            out.push(' ');
            out.push(' ');
            i += 2;
            *in_block_comment = true;
            continue;
        }
        if c == '"' || c == '\'' {
            let quote = c;
            out.push(c);
            i += 1;
            while i < n {
                let ch = chars[i];
                out.push(ch);
                i += 1;
                if ch == '\\' && i < n {
                    out.push(chars[i]);
                    i += 1;
                    continue;
                }
                if ch == quote {
                    break;
                }
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Produce comparison keys for a whole file of lines: stateful C/C++ comment
/// stripping (when `ignore_comments` is set) followed by per-line
/// normalization (whitespace / numbers / case options).
pub fn line_keys<T: AsRef<str>>(lines: &[T], opts: &DiffOptions) -> Vec<String> {
    let mut in_block = false;
    lines
        .iter()
        .map(|line| {
            let raw = line.as_ref();
            if opts.ignore_comments {
                let stripped = strip_c_comments(raw, &mut in_block);
                normalize_key(&stripped, opts).into_owned()
            } else {
                normalize_key(raw, opts).into_owned()
            }
        })
        .collect()
}

/// Output encoding and line-ending settings for a merge result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputSettings {
    pub encoding: TextEncoding,
    pub bom: bool,
    pub line_ending: LineEnding,
    pub final_newline: bool,
    /// True when the inputs disagree on line endings: any input is `Mixed`,
    /// or two or more distinct non-`None` styles are present.
    pub line_ending_conflict: bool,
}

/// Default output settings derived from the inputs: encoding/BOM from A;
/// line ending is A's dominant style, falling back to B/C when A has no
/// terminators (never `Mixed`; mixed inputs resolve to `LF`).
pub fn default_output_settings(
    a: &SourceText,
    b: &SourceText,
    c: Option<&SourceText>,
) -> OutputSettings {
    let mut first_style: Option<LineEnding> = None;
    let mut conflict = false;
    for source in [Some(a), Some(b), c].into_iter().flatten() {
        match source.line_ending {
            LineEnding::None => {}
            LineEnding::Mixed => conflict = true,
            style => match first_style {
                None => first_style = Some(style),
                Some(prev) if prev != style => conflict = true,
                _ => {}
            },
        }
    }
    let line_ending = match first_style {
        Some(LineEnding::CrLf) => LineEnding::CrLf,
        Some(LineEnding::Cr) => LineEnding::Cr,
        _ => LineEnding::Lf,
    };
    let final_newline = if !a.lines.is_empty() {
        a.final_newline
    } else if !b.lines.is_empty() {
        b.final_newline
    } else if let Some(c) = c {
        c.final_newline
    } else {
        false
    };
    OutputSettings {
        encoding: a.encoding,
        bom: a.bom,
        line_ending,
        final_newline,
        line_ending_conflict: conflict,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_lines_like_kdiff3() {
        let empty = SourceText::from_bytes(None, Vec::new());
        assert!(empty.lines.is_empty());
        assert_eq!(empty.line_ending, LineEnding::None);
        assert!(!empty.final_newline);

        let one = SourceText::from_text("a\n");
        assert_eq!(one.lines, vec!["a"]);
        assert!(one.final_newline);
        assert_eq!(one.line_ending, LineEnding::Lf);

        let no_nl = SourceText::from_text("a\nb");
        assert_eq!(no_nl.lines, vec!["a", "b"]);
        assert!(!no_nl.final_newline);

        let blank = SourceText::from_text("\n");
        assert_eq!(blank.lines, vec![""]);
        assert!(blank.final_newline);

        let trailing = SourceText::from_text("a\n\n");
        assert_eq!(trailing.lines, vec!["a", ""]);
        assert!(trailing.final_newline);
    }

    #[test]
    fn normalizes_crlf_and_reports_style() {
        let src = SourceText::from_text("a\r\nb\r\n");
        assert_eq!(src.lines, vec!["a", "b"]);
        assert_eq!(src.line_ending, LineEnding::CrLf);
        assert!(src.final_newline);

        let cr = SourceText::from_text("x\ry");
        assert_eq!(cr.lines, vec!["x", "y"]);
        assert_eq!(cr.line_ending, LineEnding::Cr);

        let mixed = SourceText::from_text("a\nb\r\nc");
        assert_eq!(mixed.line_ending, LineEnding::Mixed);
        assert_eq!(mixed.lines, vec!["a", "b", "c"]);
    }

    #[test]
    fn utf8_bom_round_trip() {
        let mut raw = vec![0xEF, 0xBB, 0xBF];
        raw.extend_from_slice("héllo\nwörld\n".as_bytes());
        let src = SourceText::from_bytes(None, raw.clone());
        assert_eq!(src.encoding, TextEncoding::Utf8);
        assert!(src.bom);
        assert_eq!(src.lines, vec!["héllo", "wörld"]);
        let out = src.encode_lines(&src.lines, LineEnding::Lf, true);
        assert_eq!(out, raw);
    }

    #[test]
    fn utf16le_round_trip() {
        let text = "alpha\r\nbeta\r\n";
        let mut raw = vec![0xFF, 0xFE];
        for unit in text.encode_utf16() {
            raw.extend_from_slice(&unit.to_le_bytes());
        }
        let src = SourceText::from_bytes(None, raw.clone());
        assert_eq!(src.encoding, TextEncoding::Utf16Le);
        assert!(src.bom);
        assert_eq!(src.lines, vec!["alpha", "beta"]);
        assert_eq!(src.line_ending, LineEnding::CrLf);
        let out = src.encode_lines(&src.lines, LineEnding::CrLf, true);
        assert_eq!(out, raw);
    }

    #[test]
    fn detects_binary_with_nul() {
        let src = SourceText::from_bytes(None, vec![0x00, 0x01, 0x02, 0x00]);
        assert!(src.is_binary);
        assert!(src.lines.is_empty());
    }

    #[test]
    fn non_utf8_falls_back_to_legacy_encoding() {
        // GBK / GB18030 encoded "中文\n"
        let (bytes, _, _) = encoding_rs::GBK.encode("中文\n");
        let src = SourceText::from_bytes(None, bytes.into_owned());
        assert!(!src.is_binary);
        assert_eq!(src.lines, vec!["中文"]);
        assert!(matches!(src.encoding, TextEncoding::Legacy(_)));
    }

    #[test]
    fn compare_options() {
        let opts = DiffOptions::default();
        assert!(lines_equal("a b", "ab", &opts));
        assert!(!lines_equal("a b", "ab", &DiffOptions::strict()));
        let opts_case = DiffOptions {
            ignore_case: true,
            ..DiffOptions::default()
        };
        assert!(lines_equal("Hello", "hello", &opts_case));
        let opts_num = DiffOptions {
            ignore_numbers: true,
            ..DiffOptions::default()
        };
        assert!(lines_equal("v1.2", "v1.3", &opts_num));
        assert!(!lines_equal("v1.2", "v1.3", &opts));
    }

    #[test]
    fn encoding_choices_round_trip() {
        for label in TextEncoding::CHOICES {
            let enc =
                TextEncoding::from_label(label).unwrap_or_else(|| panic!("bad label {label}"));
            assert!(
                enc.label().eq_ignore_ascii_case(label),
                "label mismatch for {label}: {}",
                enc.label()
            );
            assert_eq!(
                TextEncoding::from_label(enc.label()),
                Some(enc),
                "canonical label must round-trip for {label}"
            );
        }
    }

    #[test]
    fn explicit_encoding_override_redecodes_raw_bytes_and_restores() {
        // UTF-8 bytes for "café\n"
        let mut src = SourceText::from_bytes(None, "café\n".as_bytes().to_vec());
        assert_eq!(src.encoding, TextEncoding::Utf8);
        assert_eq!(src.lines, vec!["café"]);
        src.reload_with_encoding(TextEncoding::from_label("windows-1252").unwrap());
        assert_eq!(src.encoding.label(), "windows-1252");
        assert_ne!(src.lines, vec!["café"]);
        assert!(src.lines[0].starts_with("caf"));
        // Raw bytes are kept for further overrides.
        assert_eq!(src.raw, "café\n".as_bytes());
        src.reload_with_encoding(TextEncoding::Utf8);
        assert_eq!(src.lines, vec!["café"]);
        assert!(!src.encoding_had_errors);
    }

    #[test]
    fn gbk_bytes_decode_by_explicit_label_and_bom_is_detected() {
        let (bytes, _, _) = encoding_rs::GBK.encode("中文\n测试\n");
        let mut src = SourceText::from_bytes(None, vec![0xEF, 0xBB, 0xBF]);
        src.raw = bytes.into_owned();
        src.reload_with_encoding(TextEncoding::from_label("gbk").unwrap());
        assert_eq!(src.lines, vec!["中文", "测试"]);
        assert!(!src.bom);
        assert!(!src.encoding_had_errors);

        // UTF-16LE bytes with BOM re-decoded explicitly keeps bom=true.
        let mut raw = vec![0xFF, 0xFE];
        for unit in "a\r\nb".encode_utf16() {
            raw.extend_from_slice(&unit.to_le_bytes());
        }
        let mut src = SourceText::from_bytes(None, Vec::new());
        src.raw = raw;
        src.reload_with_encoding(TextEncoding::Utf16Le);
        assert_eq!(src.lines, vec!["a", "b"]);
        assert!(src.bom);
        assert_eq!(src.line_ending, LineEnding::CrLf);
    }

    #[test]
    fn encode_text_bom_is_controllable() {
        assert_eq!(encode_text("a", TextEncoding::Utf8, true), b"\xEF\xBB\xBFa");
        assert_eq!(encode_text("a", TextEncoding::Utf8, false), b"a");
        assert_eq!(
            encode_text("a", TextEncoding::Utf16Le, true),
            vec![0xFF, 0xFE, b'a', 0]
        );
        assert_eq!(
            encode_text("a", TextEncoding::Utf16Le, false),
            vec![b'a', 0]
        );
        assert_eq!(
            encode_text("a", TextEncoding::Utf16Be, true),
            vec![0xFE, 0xFF, 0, b'a']
        );
    }

    #[test]
    fn default_output_settings_detects_line_ending_conflicts() {
        let lf = SourceText::from_text("a\nb\n");
        let crlf = SourceText::from_text("a\r\nb\r\n");
        let cr = SourceText::from_text("a\rb\r");
        let mixed = SourceText::from_text("a\nb\r\n");
        let none = SourceText::from_text("single");

        let plain = default_output_settings(&lf, &lf, None);
        assert_eq!(plain.line_ending, LineEnding::Lf);
        assert!(!plain.line_ending_conflict);

        let conflict = default_output_settings(&lf, &crlf, None);
        assert_eq!(conflict.line_ending, LineEnding::Lf, "A's dominant style");
        assert!(conflict.line_ending_conflict);

        let base_none = default_output_settings(&none, &crlf, Some(&lf));
        assert_eq!(base_none.line_ending, LineEnding::CrLf, "falls back to B");
        assert!(base_none.line_ending_conflict);

        let mixed_a = default_output_settings(&mixed, &mixed, None);
        assert_eq!(mixed_a.line_ending, LineEnding::Lf, "Mixed resolves to LF");
        assert!(mixed_a.line_ending_conflict);

        let all_none = default_output_settings(&none, &none, None);
        assert_eq!(all_none.line_ending, LineEnding::Lf);
        assert!(!all_none.line_ending_conflict);

        let cr_base = default_output_settings(&cr, &lf, None);
        assert_eq!(cr_base.line_ending, LineEnding::Cr);
        assert!(cr_base.line_ending_conflict);
    }

    #[test]
    fn serializes_lines_with_eol() {
        let lines = vec!["a".to_owned(), "b".to_owned()];
        assert_eq!(serialize_lines(&lines, LineEnding::Lf, true), "a\nb\n");
        assert_eq!(serialize_lines(&lines, LineEnding::CrLf, false), "a\r\nb");
        assert_eq!(serialize_lines(&[], LineEnding::Lf, true), "");
    }
}

#[cfg(test)]
mod comment_tests {
    use super::*;

    fn opts() -> DiffOptions {
        DiffOptions {
            ignore_comments: true,
            ..DiffOptions::default()
        }
    }

    #[test]
    fn line_comments_are_stripped_but_markers_in_strings_survive() {
        let mut block = false;
        assert_eq!(
            strip_c_comments("let x = 1; // one", &mut block),
            "let x = 1;       "
        );
        assert_eq!(
            strip_c_comments("let url = \"http://x\"; // c", &mut block),
            "let url = \"http://x\";     "
        );
        assert_eq!(
            strip_c_comments("char c = '/'; // c", &mut block),
            "char c = '/';     "
        );
    }

    #[test]
    fn block_comments_span_lines_and_no_longer_affect_matching() {
        let a = vec!["code();", "/* start", "middle", "end */", "tail();"];
        let b = vec!["code();", "/* start", "DIFFERENT", "end */", "tail();"];
        let keys_a = line_keys(&a, &opts());
        let keys_b = line_keys(&b, &opts());
        assert_eq!(keys_a, vec!["code();", "", "", "", "tail();"]);
        assert_eq!(keys_a, keys_b);
    }

    #[test]
    fn inline_block_comments_are_ignored_only_when_enabled() {
        let a = vec!["let v = 1; /* note */"];
        let b = vec!["let v = 1;"];
        let on = DiffOptions {
            ignore_comments: true,
            ..DiffOptions::default()
        };
        let off = DiffOptions::default();
        assert_eq!(line_keys(&a, &on), line_keys(&b, &on));
        assert_ne!(line_keys(&a, &off), line_keys(&b, &off));
    }

    #[test]
    fn ignore_case_and_numbers_combine() {
        let o = DiffOptions {
            ignore_case: true,
            ignore_numbers: true,
            ignore_comments: true,
            ..DiffOptions::default()
        };
        let a = vec!["Value = 10; // x"];
        let b = vec!["value=;"];
        assert_eq!(line_keys(&a, &o), line_keys(&b, &o));
    }
}
