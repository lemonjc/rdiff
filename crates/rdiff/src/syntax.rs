//! Language detection and line-oriented syntax highlighting.
//!
//! Uses `syntect` + `two-face` (pure-Rust regex backend) so the viewer covers
//! the common languages shipped with bat's syntax collection without pulling
//! in tree-sitter grammar crates. Output spans use **character** ranges within
//! each line so they compose with fine-diff/find/selection ranges and visible
//! whitespace rendering.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

/// Sentinel used by per-pane language overrides to force plain text.
pub const PLAIN_LANGUAGE: &str = "plain";

/// Semantic token classes shared by the canvas renderer and HTML export.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SyntaxKind {
    Comment,
    Keyword,
    String,
    Number,
    Type,
    Function,
    Constant,
    Tag,
    Attribute,
    Operator,
    Invalid,
}

/// Non-overlapping highlighted character range in one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxSpan {
    pub start: usize,
    pub end: usize,
    pub kind: SyntaxKind,
}

/// One selectable language in the manual picker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageInfo {
    /// Canonical syntect syntax name, used as the persisted session id.
    pub name: String,
    /// File extensions / tokens used for search and auto-detection.
    pub extensions: Vec<String>,
}

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);
static LANGUAGES: LazyLock<Vec<LanguageInfo>> = LazyLock::new(|| {
    let mut languages: Vec<LanguageInfo> = SYNTAXES
        .syntaxes()
        .iter()
        .filter(|syntax| !is_plain(syntax))
        .map(|syntax| LanguageInfo {
            name: syntax.name.clone(),
            extensions: syntax.file_extensions.clone(),
        })
        .collect();
    languages.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    languages.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    languages
});

fn syntaxes() -> &'static SyntaxSet {
    &SYNTAXES
}

fn is_plain(syntax: &SyntaxReference) -> bool {
    syntax.name.eq_ignore_ascii_case("Plain Text")
}

/// All bundled languages, sorted by display name.
pub fn supported_languages() -> &'static [LanguageInfo] {
    &LANGUAGES
}

/// Case-insensitive search across language names and extensions.
pub fn language_matches(info: &LanguageInfo, query: &str) -> bool {
    let query = query.trim().to_ascii_lowercase();
    if query.is_empty() {
        return true;
    }
    info.name.to_ascii_lowercase().contains(&query)
        || info.extensions.iter().any(|ext| {
            ext.eq_ignore_ascii_case(&query) || ext.to_ascii_lowercase().contains(&query)
        })
}

/// Resolve an explicit syntax name (or [`PLAIN_LANGUAGE`]) to a canonical name.
pub fn canonical_language_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(PLAIN_LANGUAGE) {
        return None;
    }
    let set = syntaxes();
    set.find_syntax_by_name(trimmed)
        .or_else(|| set.find_syntax_by_token(trimmed))
        .filter(|syntax| !is_plain(syntax))
        .map(|syntax| syntax.name.clone())
}

fn syntax_by_name(name: &str) -> Option<&'static SyntaxReference> {
    let set = syntaxes();
    set.find_syntax_by_name(name)
        .or_else(|| set.find_syntax_by_token(name))
        .filter(|syntax| !is_plain(syntax))
}

fn syntax_by_names(names: &[&str]) -> Option<&'static SyntaxReference> {
    let set = syntaxes();
    names.iter().find_map(|name| {
        set.find_syntax_by_name(name)
            .filter(|syntax| !is_plain(syntax))
    })
}

fn preferred_extension_syntax(ext: &str) -> Option<&'static SyntaxReference> {
    let names: &[&str] = match ext.to_ascii_lowercase().as_str() {
        // `.h` appears on multiple grammars (C, C++, Objective-C); prefer C
        // for the common C/C++ header case instead of whichever grammar sorts
        // last in the bundled syntax set.
        "h" => &["C"],
        "jsx" => &["TypeScriptReact"],
        _ => &[],
    };
    syntax_by_names(names)
}

fn special_filename(file_name: &str) -> Option<&'static SyntaxReference> {
    let lower = file_name.to_ascii_lowercase();
    let names: &[&str] = match lower.as_str() {
        "makefile" | "gnumakefile" | "bsdmakefile" => &["Makefile"],
        "dockerfile" | "containerfile" => &["Dockerfile"],
        "cmakelists.txt" => &["CMake"],
        "gemfile" | "rakefile" | "podfile" => &["Ruby"],
        ".bashrc" | ".bash_profile" | ".profile" | ".bash_aliases" => {
            &["Bourne Again Shell (bash)", "Bash"]
        }
        ".zshrc" | ".zprofile" | ".zshenv" => &["Bourne Again Shell (zsh)", "Zsh"],
        ".gitignore" | ".dockerignore" => &["Git Ignore", "Ignore List"],
        _ => &[],
    };
    syntax_by_names(names)
}

/// Auto-detect a language from a path (special names / extension) and the
/// first line (shebangs / editor mode lines). Returns the canonical syntax
/// name, or `None` when the file is plain/unknown.
pub fn detect_language(path: Option<&Path>, first_line: Option<&str>) -> Option<String> {
    let set = syntaxes();
    if let Some(path) = path
        && let Some(file_name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
    {
        if let Some(syntax) = special_filename(file_name) {
            return Some(syntax.name.clone());
        }
        if let Some(ext) = path.extension().and_then(|ext| ext.to_str()) {
            if let Some(syntax) = preferred_extension_syntax(ext) {
                return Some(syntax.name.clone());
            }
            if let Some(syntax) = set.find_syntax_by_extension(ext)
                && !is_plain(syntax)
            {
                return Some(syntax.name.clone());
            }
        }
        if let Some(syntax) = set.find_syntax_by_token(file_name)
            && !is_plain(syntax)
        {
            return Some(syntax.name.clone());
        }
    }
    if let Some(line) = first_line {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        if let Some(syntax) = set.find_syntax_by_first_line(line)
            && !is_plain(syntax)
        {
            return Some(syntax.name.clone());
        }
    }
    None
}

/// Effective language for a pane: explicit override (`plain` disables) else
/// automatic detection.
pub fn resolve_language(
    override_name: Option<&str>,
    path: Option<&Path>,
    first_line: Option<&str>,
) -> Option<String> {
    match override_name {
        Some(name) if name.eq_ignore_ascii_case(PLAIN_LANGUAGE) => None,
        Some(name) => canonical_language_name(name),
        None => detect_language(path, first_line),
    }
}

fn scope_is(scope: &str, prefix: &str) -> bool {
    scope == prefix
        || scope
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('.'))
}

fn declaration_scope_is_keyword(scope: &str) -> bool {
    [
        "class",
        "enum",
        "function",
        "impl",
        "interface",
        "module",
        "namespace",
        "struct",
        "trait",
        "type",
        "let",
        "var",
        "const",
    ]
    .iter()
    .any(|word| scope.contains(word))
}

/// Map one TextMate scope to a semantic token class. `None` means the scope
/// is structural/punctuation without its own color; the enclosing scope (or
/// the base foreground) decides.
fn semantic_kind(scope: Scope) -> Option<SyntaxKind> {
    let scope = scope.build_string();
    let is = |prefix: &str| scope_is(&scope, prefix);

    if is("punctuation.definition.string") || is("punctuation.definition.comment") {
        return None;
    }
    if is("invalid") {
        return Some(SyntaxKind::Invalid);
    }
    if is("comment") {
        return Some(SyntaxKind::Comment);
    }
    if is("string") {
        return Some(SyntaxKind::String);
    }
    if is("constant.numeric") {
        return Some(SyntaxKind::Number);
    }
    if is("constant.language.boolean")
        || is("constant")
        || is("support.constant")
        || is("entity.name.constant")
    {
        return Some(SyntaxKind::Constant);
    }
    if is("keyword.operator") {
        return Some(SyntaxKind::Operator);
    }
    if is("meta.preprocessor") {
        return Some(SyntaxKind::Keyword);
    }
    if is("meta") || is("source") || is("text") {
        return None;
    }
    if is("keyword") || is("storage.modifier") {
        return Some(SyntaxKind::Keyword);
    }
    if is("storage.type") {
        return Some(if declaration_scope_is_keyword(&scope) {
            SyntaxKind::Keyword
        } else {
            SyntaxKind::Type
        });
    }
    if is("entity.name.function")
        || is("support.function")
        || is("variable.function")
        || is("meta.function-call")
    {
        return Some(SyntaxKind::Function);
    }
    if is("entity.name.type")
        || is("entity.name.class")
        || is("entity.name.struct")
        || is("entity.name.enum")
        || is("entity.name.trait")
        || is("entity.name.interface")
        || is("entity.name.namespace")
        || is("entity.other.inherited-class")
        || is("support.type")
        || is("support.class")
    {
        return Some(SyntaxKind::Type);
    }
    if is("entity.name.tag") {
        return Some(SyntaxKind::Tag);
    }
    if is("entity.other.attribute-name") {
        return Some(SyntaxKind::Attribute);
    }
    if is("entity.name.label") || is("variable.language") {
        return Some(SyntaxKind::Constant);
    }
    if is("entity.name.section") || is("markup.heading") {
        return Some(SyntaxKind::Keyword);
    }
    if is("markup.underline.link") {
        return Some(SyntaxKind::Attribute);
    }
    if is("markup.raw") {
        return Some(SyntaxKind::String);
    }
    if is("punctuation") {
        return Some(SyntaxKind::Operator);
    }
    None
}

fn kind_for_scopes(
    scopes: &ScopeStack,
    cache: &mut HashMap<Scope, Option<SyntaxKind>>,
) -> Option<SyntaxKind> {
    for &scope in scopes.scopes.iter().rev() {
        let kind = *cache.entry(scope).or_insert_with(|| semantic_kind(scope));
        if let Some(kind) = kind {
            return Some(kind);
        }
    }
    None
}

fn push_span(spans: &mut Vec<SyntaxSpan>, start: usize, end: usize, kind: Option<SyntaxKind>) {
    let Some(kind) = kind else {
        return;
    };
    if end <= start {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.kind == kind
        && last.end == start
    {
        last.end = end;
        return;
    }
    spans.push(SyntaxSpan { start, end, kind });
}

/// Highlight all lines of a document. Returns `None` for plain/unknown
/// languages. Byte offsets reported by syntect are converted to character
/// indices within each line; ranges never include the synthetic newline.
pub fn highlight_lines(language: &str, lines: &[String]) -> Option<Vec<Vec<SyntaxSpan>>> {
    let syntax = syntax_by_name(language)?;
    let set = syntaxes();
    let mut state = ParseState::new(syntax);
    let mut scopes = ScopeStack::new();
    let mut kind_cache: HashMap<Scope, Option<SyntaxKind>> = HashMap::new();
    let mut result = Vec::with_capacity(lines.len());
    let mut buf = String::new();

    for line in lines {
        buf.clear();
        buf.push_str(line);
        buf.push('\n');
        let line_bytes = line.len();
        let mut line_spans = Vec::new();
        let mut cursor_byte = 0usize;
        let mut cursor_char = 0usize;
        let mut current_kind = kind_for_scopes(&scopes, &mut kind_cache);

        if let Ok(operations) = state.parse_line(&buf, set) {
            for (index, operation) in operations {
                let emit_end = index.min(line_bytes);
                if emit_end > cursor_byte {
                    let slice_end = emit_end;
                    let end_char = cursor_char + buf[cursor_byte..slice_end].chars().count();
                    push_span(&mut line_spans, cursor_char, end_char, current_kind);
                    cursor_byte = slice_end;
                    cursor_char = end_char;
                }
                let _ = scopes.apply(&operation);
                current_kind = kind_for_scopes(&scopes, &mut kind_cache);
            }
        }

        if cursor_byte < line_bytes {
            let end_char = cursor_char + line[cursor_byte..].chars().count();
            push_span(&mut line_spans, cursor_char, end_char, current_kind);
        }
        result.push(line_spans);
    }

    Some(result)
}

/// Highlight a single line with a fresh parser (convenience for tests;
/// multi-line documents should use [`highlight_lines`]).
#[cfg(test)]
pub fn highlight_line(language: &str, line: &str) -> Vec<SyntaxSpan> {
    highlight_lines(language, &[line.to_owned()])
        .map(|mut lines| lines.pop().unwrap_or_default())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn detect(name: &str, first_line: Option<&str>) -> Option<String> {
        detect_language(Some(&PathBuf::from(name)), first_line)
    }

    #[test]
    fn detects_common_languages_by_extension() {
        let cases = [
            ("main.rs", "Rust"),
            ("lib.c", "C"),
            ("lib.h", "C"),
            ("app.cpp", "C++"),
            ("app.hpp", "C++"),
            ("program.cs", "C#"),
            ("Main.java", "Java"),
            ("index.js", "JavaScript"),
            ("component.jsx", "TypeScriptReact"),
            ("types.ts", "TypeScript"),
            ("component.tsx", "TypeScriptReact"),
            ("script.py", "Python"),
            ("main.go", "Go"),
            ("script.rb", "Ruby"),
            ("index.php", "PHP"),
            ("query.sql", "SQL"),
            ("run.sh", "Bourne Again Shell (bash)"),
            ("page.html", "HTML"),
            ("style.css", "CSS"),
            ("data.json", "JSON"),
            ("config.yaml", "YAML"),
            ("Cargo.toml", "TOML"),
            ("doc.xml", "XML"),
            ("README.md", "Markdown"),
            ("script.lua", "Lua"),
            ("main.kt", "Kotlin"),
            ("main.swift", "Swift"),
            ("main.zig", "Zig"),
            ("service.proto", "Protocol Buffer"),
            ("schema.graphql", "GraphQL"),
        ];
        let mut mismatches = Vec::new();
        for (file, expected) in cases {
            let detected = detect(file, None);
            if detected.as_deref() != Some(expected) {
                mismatches.push(format!("{file}: expected {expected}, got {detected:?}"));
            }
        }
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }

    #[test]
    fn detects_special_filenames_and_shebangs() {
        assert_eq!(detect("Makefile", None).as_deref(), Some("Makefile"));
        assert_eq!(detect("Dockerfile", None).as_deref(), Some("Dockerfile"));
        assert_eq!(detect("CMakeLists.txt", None).as_deref(), Some("CMake"));
        assert_eq!(detect(".gitignore", None).as_deref(), Some("Git Ignore"));
        assert_eq!(
            detect_language(None, Some("#!/usr/bin/env python3")).as_deref(),
            Some("Python")
        );
        assert_eq!(
            detect_language(None, Some("#!/bin/bash")).as_deref(),
            Some("Bourne Again Shell (bash)")
        );
        assert_eq!(
            detect_language(None, Some("#!/usr/bin/env node")).as_deref(),
            Some("JavaScript")
        );
    }

    #[test]
    fn unknown_and_plain_are_none() {
        assert_eq!(detect("notes.unknownext", None), None);
        assert_eq!(detect("notes.txt", None), None);
        assert_eq!(detect_language(None, Some("plain text")), None);
        assert_eq!(canonical_language_name(PLAIN_LANGUAGE), None);
        assert_eq!(canonical_language_name("Rust").as_deref(), Some("Rust"));
    }

    #[test]
    fn highlights_rust_keywords_strings_numbers_and_comments() {
        let line = String::from(r#"fn main() { let x = "hello"; let n = 42; // note"#);
        let spans = highlight_line("Rust", &line);
        assert!(spans.iter().any(|s| s.kind == SyntaxKind::Keyword));
        assert!(spans.iter().any(|s| s.kind == SyntaxKind::String));
        assert!(spans.iter().any(|s| s.kind == SyntaxKind::Number));
        assert!(spans.iter().any(|s| s.kind == SyntaxKind::Comment));
        for span in &spans {
            assert!(span.end > span.start);
            assert!(span.end <= line.chars().count());
        }
        assert!(spans.windows(2).all(|pair| pair[0].end <= pair[1].start));
    }

    #[test]
    fn multiline_block_comment_and_python_triple_string_carry_state() {
        let rust = vec![
            "fn main() {".to_string(),
            "    /* block".to_string(),
            "       still comment".to_string(),
            "    */ let x = 1;".to_string(),
            "}".to_string(),
        ];
        let spans = highlight_lines("Rust", &rust).unwrap();
        assert!(spans[1].iter().any(|s| s.kind == SyntaxKind::Comment));
        assert_eq!(spans[2].len(), 1);
        assert_eq!(spans[2][0].kind, SyntaxKind::Comment);
        assert!(spans[3].iter().any(|s| s.kind == SyntaxKind::Keyword));

        let python = vec![
            "text = \"\"\"".to_string(),
            "line one".to_string(),
            "line two".to_string(),
            "\"\"\"".to_string(),
            "x = 1".to_string(),
        ];
        let spans = highlight_lines("Python", &python).unwrap();
        assert!(spans[1].iter().all(|s| s.kind == SyntaxKind::String));
        assert!(spans[3].iter().any(|s| s.kind == SyntaxKind::String));
        assert!(spans[4].iter().any(|s| s.kind == SyntaxKind::Number));
    }

    #[test]
    fn spans_use_character_offsets_for_unicode_lines() {
        let lines = vec![String::from("// 中文注释 \"字符串\"")];
        let spans = highlight_lines("Rust", &lines).unwrap();
        let line = &lines[0];
        for span in &spans[0] {
            assert!(span.end <= line.chars().count());
            assert!(
                line.chars()
                    .skip(span.start)
                    .take(span.end - span.start)
                    .count()
                    == span.end - span.start
            );
        }
        assert!(spans[0].iter().all(|s| s.kind == SyntaxKind::Comment));
    }

    #[test]
    fn language_list_is_searchable_and_complete() {
        let names: Vec<&str> = supported_languages()
            .iter()
            .map(|lang| lang.name.as_str())
            .collect();
        for common in [
            "Rust",
            "Python",
            "C",
            "C++",
            "JavaScript",
            "TypeScript",
            "Go",
            "Java",
            "JSON",
            "YAML",
            "TOML",
            "Markdown",
            "HTML",
            "CSS",
            "SQL",
            "Bourne Again Shell (bash)",
        ] {
            assert!(names.contains(&common), "missing language {common}");
        }
        assert!(
            supported_languages()
                .iter()
                .all(|lang| !lang.name.eq_ignore_ascii_case("Plain Text"))
        );
        assert!(
            supported_languages()
                .iter()
                .any(|lang| language_matches(lang, "rust"))
        );
        assert!(
            supported_languages()
                .iter()
                .any(|lang| language_matches(lang, "rs"))
        );
    }

    #[test]
    fn plain_and_unknown_languages_return_no_highlight() {
        assert!(highlight_lines(PLAIN_LANGUAGE, &["fn main() {}".to_string()]).is_none());
        assert!(highlight_lines("No Such Language", &["fn main() {}".to_string()]).is_none());
    }
}
