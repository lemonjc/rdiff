//! Brand icons and monogram fallbacks for the language picker.
//!
//! Brand glyphs come from Simple Icons (CC0-1.0) and are embedded as raw SVG
//! bytes; every bundled syntax has either a brand glyph, a compact monogram
//! badge, or a semantic Lucide glyph, so the picker never shows a bare label.

use gpui_kit::assets::IconName;
use gpui_kit::component::StyledExt as _;
use gpui_kit::{AnyElement, Hsla, IntoElement as _, ParentElement as _, Styled as _, div, px, rgb};

use crate::ui::style;

/// Visual representation of one language option.
#[derive(Clone, Debug)]
pub enum LanguageGlyph {
    Brand { data: &'static [u8], color: u32 },
    Badge { label: String, color: u32 },
    Lucide(IconName),
}

macro_rules! brand {
    ($slug:literal, $color:expr) => {
        LanguageGlyph::Brand {
            data: include_bytes!(concat!("../../assets/language-icons/", $slug, ".svg")),
            color: $color,
        }
    };
}

macro_rules! badge {
    ($label:literal, $color:expr) => {
        LanguageGlyph::Badge {
            label: $label.to_owned(),
            color: $color,
        }
    };
}

const FALLBACK_COLORS: [u32; 12] = [
    0x4F8EF7, 0xD97706, 0x10B981, 0x8B5CF6, 0xEC4899, 0x14B8A6, 0xF97316, 0xEF4444, 0x6366F1,
    0x84CC16, 0x06B6D4, 0xA855F7,
];

/// Glyph for the "auto detect" option.
pub fn for_auto() -> LanguageGlyph {
    LanguageGlyph::Lucide(IconName::WandSparkles)
}

/// Glyph for the plain-text option and unknown auto detection.
pub fn for_plain() -> LanguageGlyph {
    LanguageGlyph::Lucide(IconName::Type)
}

/// Generic code glyph used when auto detection finds nothing.
pub fn for_unknown() -> LanguageGlyph {
    LanguageGlyph::Lucide(IconName::Code)
}

/// Resolve the canonical syntax name (see [`crate::syntax::supported_languages`])
/// to an embedded brand icon, explicit monogram, or a stable fallback badge.
pub fn for_language(name: &str) -> LanguageGlyph {
    match name {
        "Ada" => brand!("ada", 0x000000),
        "Apache Conf" => brand!("apache", 0x7C297D),
        "Groovy" => brand!("apachegroovy", 0x4298B8),
        "AppleScript" | "Objective-C" | "Objective-C++" => brand!("apple", 0x000000),
        "AsciiDoc (Asciidoctor)" => brand!("asciidoctor", 0xE40046),
        "C" => brand!("c", 0xA8B9CC),
        "Caddyfile" => brand!("caddy", 0x1F88C0),
        "Clojure" => brand!("clojure", 0x5881D8),
        "CMake" | "CMake C Header" | "CMake C++ Header" | "CMakeCache" | "CMakeCommands" => {
            brand!("cmake", 0x064F8C)
        }
        "CoffeeScript" => brand!("coffeescript", 0x2F2625),
        "Lisp" => brand!("commonlisp", 0x000000),
        "C++" => brand!("cplusplus", 0x00599C),
        "Crystal" => brand!("crystal", 0x000000),
        "CSS" => brand!("css", 0x663399),
        "D" => brand!("d", 0xB03931),
        "Dart" => brand!("dart", 0x0175C2),
        "debsources" => brand!("debian", 0xA81D33),
        "Dockerfile" | "Dockerfile (with bash)" => brand!("docker", 0x6172FF),
        "DotENV" => brand!("dotenv", 0xECD53F),
        "Elixir" => brand!("elixir", 0x8847B9),
        "Elm" | "Elm Compile Messages" | "Elm Documentation" => brand!("elm", 0x1293D8),
        "Erlang" => brand!("erlang", 0xA90533),
        "Fish" => brand!("fishshell", 0x34C534),
        "Fortran (Fixed Form)"
        | "Fortran (Modern)"
        | "Fortran Namelist"
        | "GFortran Build Results"
        | "OpenMP (Fortran)" => brand!("fortran", 0x734F96),
        "F#" => brand!("fsharp", 0x378BBA),
        "Git Attributes" | "Git Commit" | "Git Common" | "Git Config" | "Git Ignore"
        | "Git Link" | "Git Log" | "Git Mailmap" | "Git Rebase Todo" => brand!("git", 0xF03C2E),
        "Bourne Again Shell (bash)" | "commands-builtin-shell-bash" => {
            brand!("gnubash", 0x4EAA25)
        }
        "Go" | "Gomod" | "Gosum" => brand!("go", 0x00ADD8),
        "GDScript (Godot Engine)" => brand!("godotengine", 0x478CBF),
        "GraphQL" => brand!("graphql", 0xE10098),
        "Cabal" | "Haskell" | "Literate Haskell" => brand!("haskell", 0x5D4F85),
        "HTML" | "HTML (ASP)" | "HTML (EEx)" | "HTML (Erlang)" | "HTML (Tcl)" | "HTML (Twig)" => {
            brand!("html5", 0xE34F26)
        }
        "JavaScript" | "JavaScript (Rails)" => brand!("javascript", 0xF7DF1E),
        "HTML (Jinja2)" | "Jinja2" => brand!("jinja", 0x7E0C1B),
        "JSON" | "JSON (Terraform)" => brand!("json", 0x000000),
        "Julia" => brand!("julia", 0x9558B2),
        "Kotlin" => brand!("kotlin", 0x7F52FF),
        "LaTeX" | "LaTeX Log" | "TeX" => brand!("latex", 0x008080),
        "Less" => brand!("less", 0x1D365D),
        "LLVM" => brand!("llvm", 0x262D3A),
        "Lua" => brand!("lua", 0x000080),
        "Make Output" | "Makefile" => brand!("make", 0x6D00CC),
        "Markdown" | "MultiMarkdown" => brand!("markdown", 0x000000),
        "nginx" => brand!("nginx", 0x009639),
        "Nim" => brand!("nim", 0xFFE953),
        "Nix" => brand!("nixos", 0x5277C3),
        "NSIS" => brand!("nsis", 0x01B0F0),
        "OCaml" | "OCamllex" | "OCamlyacc" | "camlp4" => brand!("ocaml", 0xEC6813),
        "Odin" => brand!("odin", 0x3882D2),
        "Java" | "Java Properties" | "Java Server Page (JSP)" | "Javadoc" => {
            brand!("openjdk", 0x000000)
        }
        "Perl" => brand!("perl", 0x0073A1),
        "PHP" | "PHP Source" => brand!("php", 0x777BB4),
        "Puppet" => brand!("puppet", 0xFFAE1A),
        "PureScript" => brand!("purescript", 0x14161A),
        "Python" | "Requirements.txt" => brand!("python", 0x3776AB),
        "QML" => brand!("qt", 0x41CD52),
        "R" | "R Console" | "Rd (R Documentation)" => brand!("r", 0x276DC3),
        "Racket" => brand!("racket", 0x9F1D20),
        "Robot Framework" => brand!("robotframework", 0x000000),
        "Ruby" | "Ruby Haml" | "Ruby Slim" => brand!("ruby", 0xCC342D),
        "HTML (Rails)" | "Ruby on Rails" => brand!("rubyonrails", 0xD30001),
        "Cargo Build Results" | "Rust" => brand!("rust", 0xDEA584),
        "SCSS" | "Sass" => brand!("sass", 0xCC6699),
        "Scala" => brand!("scala", 0xDC322F),
        "Shell-Unix-Generic" => brand!("shell", 0xFFD500),
        "Solidity" => brand!("solidity", 0x363636),
        "Stylus" => brand!("stylus", 0x333333),
        "Svelte" => brand!("svelte", 0xFF3E00),
        "Swift" => brand!("swift", 0xF05138),
        "Terraform" => brand!("terraform", 0x844FBA),
        "TOML" => brand!("toml", 0x9C4121),
        "TypeScript" | "TypeScriptReact" => brand!("typescript", 0x3178C6),
        "Typst" | "Typst Build Results" | "Typst Code" => brand!("typst", 0x239DAD),
        "VimL" => brand!("vim", 0x019733),
        "Vue Component" => brand!("vuedotjs", 0x4FC08D),
        "XML" => brand!("xml", 0x005FAD),
        "YAML" => brand!("yaml", 0xCB171E),
        "Zig" => brand!("zig", 0xF7A41D),

        "ACUCOBOL" | "COBOL" | "OpenCOBOL" => badge!("COB", 0x005CA9),
        "ASP" => badge!("ASP", 0x6B7280),
        "AWK" => badge!("AWK", 0x7C3AED),
        "ActionScript" => badge!("AS", 0xE11D48),
        "Authorized Keys" | "Known Hosts" | "Private Key" => badge!("KEY", 0x64748B),
        "Batch File" => badge!("BAT", 0x4B5563),
        "BibTeX" => badge!("BT", 0x008080),
        "C#" => badge!("C#", 0x68217A),
        "CFML" | "CFML Script" | "CFML Script (Tags)" => badge!("CF", 0x0F62FE),
        "CUE" => badge!("CUE", 0xE11D48),
        "Comma Separated Values" | "Separated Values" | "Semi-Colon Separated Values" => {
            badge!("CSV", 0x16A34A)
        }
        "CpuInfo" => badge!("CPU", 0x64748B),
        "DMD Output" => badge!("DMD", 0xB03931),
        "Diff" => badge!("±", 0x3B82F6),
        "Email" => badge!("@", 0xEA580C),
        "GLSL" => badge!("GLSL", 0x0EA5E9),
        "Graphviz (DOT)" => badge!("GV", 0x2563EB),
        "Groff/troff" => badge!("ROFF", 0x64748B),
        "HTTP Request and Response" => badge!("HTTP", 0x0284C7),
        "INI" => badge!("INI", 0x64748B),
        "Idris" => badge!("ID", 0xE11D48),
        "JQ" => badge!("JQ", 0x22C55E),
        "Lean 4" => badge!("LEAN", 0x10B981),
        "LiveScript" => badge!("LS", 0x16A34A),
        "MATLAB" => badge!("MAT", 0xE16737),
        "Manpage" => badge!("MAN", 0x64748B),
        "MediaWiki" | "MediawikerPanel" => badge!("WIKI", 0x0EA5E9),
        "MemInfo" => badge!("MEM", 0x64748B),
        "NAnt Build File" => badge!("NANT", 0x4B5563),
        "Navigational Bar SV" | "SystemVerilog" => badge!("SV", 0x8B5CF6),
        "Navigational Bar VHDL" | "VHDL" => badge!("VHDL", 0x8B5CF6),
        "Ninja" => badge!("NJ", 0xF59E0B),
        "Pascal" => badge!("PAS", 0x2563EB),
        "Pipe Separated Values" => badge!("PSV", 0x16A34A),
        "Protocol Buffer" | "Protocol Buffer (TEXT)" => badge!("PB", 0x0EA5E9),
        "Rego" => badge!("REGO", 0x7C3AED),
        "SML" => badge!("SML", 0xE11D48),
        "SQL" | "SQL (Rails)" => badge!("SQL", 0x4479A1),
        "SSH Common" | "SSH Config" | "SSH Crypto" | "SSHD Config" => badge!("SSH", 0x475569),
        "Strace" => badge!("STR", 0x64748B),
        "Tab Separated Values" => badge!("TSV", 0x16A34A),
        "Tcl" => badge!("TCL", 0xB91C1C),
        "TestBox" => badge!("TB", 0x7C3AED),
        "Textile" => badge!("TXT", 0x64748B),
        "Todo.txt" => badge!("✓", 0x22C55E),
        "Unit Test Report" => badge!("TEST", 0x22C55E),
        "varlink" => badge!("VL", 0x64748B),
        "Verilog" => badge!("V", 0x8B5CF6),
        "Vyper" => badge!("VY", 0x6B7280),
        "WGSL" => badge!("WGSL", 0x7C3AED),
        "x86_64 Assembly" => badge!("ASM", 0x64748B),
        "Command Help" => badge!("HELP", 0x64748B),
        "Crontab" => badge!("CRON", 0xB45309),
        "dir" => badge!("DIR", 0x64748B),
        "fstab" => badge!("FST", 0x64748B),
        "gnuplot" => badge!("GP", 0xB91C1C),
        "group" => badge!("GRP", 0x64748B),
        "jcl" => badge!("JCL", 0x7C3AED),
        "jsonnet" => badge!("JN", 0x22C55E),
        "log" | "syslog" => badge!("LOG", 0x64748B),
        "orgmode" => badge!("ORG", 0x16A34A),
        "passwd" => badge!("PWD", 0x64748B),
        "reStructuredText" => badge!("RST", 0x2563EB),
        "resolv" => badge!("DNS", 0x3B82F6),

        "Regular Expression"
        | "Regular Expressions (Javascript)"
        | "Regular Expressions (PHP)"
        | "Regular Expressions (Python)" => LanguageGlyph::Lucide(IconName::Regex),
        "Highlight non-printables" => LanguageGlyph::Lucide(IconName::Pilcrow),

        _ => fallback_badge(name),
    }
}

fn fallback_badge(name: &str) -> LanguageGlyph {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in name.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let color = FALLBACK_COLORS[(hash as usize) % FALLBACK_COLORS.len()];
    LanguageGlyph::Badge {
        label: initials(name),
        color,
    }
}

fn initials(name: &str) -> String {
    let words: Vec<&str> = name
        .split(|ch: char| ch.is_whitespace() || matches!(ch, '/' | '_' | '-' | '(' | ')'))
        .filter(|word| !word.is_empty())
        .collect();
    let mut label = String::new();
    if let Some(first) = words.first() {
        let take = if words.len() == 1 { 2 } else { 1 };
        for ch in first.chars().filter(|ch| ch.is_alphanumeric()).take(take) {
            label.extend(ch.to_uppercase());
        }
    }
    if words.len() > 1
        && let Some(ch) = words[1].chars().find(|ch| ch.is_alphanumeric())
    {
        label.extend(ch.to_uppercase());
    }
    if label.is_empty() {
        label.push('?');
    }
    label
}

/// Nudge dark or washed-out brand colors toward readable accent values while
/// preserving their hue, so icons stay legible in both light and dark themes.
fn readable_accent(hex: u32, dark: bool) -> Hsla {
    let mut color = Hsla::from(rgb(hex));
    if dark {
        if color.l < 0.62 {
            color.l = 0.62;
        }
        if color.s < 0.08 {
            color.l = 0.74;
        }
    } else if color.l > 0.46 {
        color.l = 0.46;
    }
    color
}

/// Render a fixed 18px glyph slot. Selected rows use the selected foreground so
/// the icon stays visible on the primary-filled option row.
pub fn render(
    glyph: LanguageGlyph,
    selected: bool,
    dark: bool,
    selected_fg: Hsla,
    muted: Hsla,
) -> AnyElement {
    match glyph {
        LanguageGlyph::Brand { data, color } => {
            let color = if selected {
                selected_fg
            } else {
                readable_accent(color, dark)
            };
            div()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .child(gpui_kit::svg().data(data).size(px(16.)).text_color(color))
                .into_any_element()
        }
        LanguageGlyph::Badge { label, color } => {
            let color = if selected {
                selected_fg
            } else {
                readable_accent(color, dark)
            };
            let background = if selected {
                style::tint(selected_fg, 0.18)
            } else {
                style::tint(color, 0.14)
            };
            let font_size = match label.chars().count() {
                0 | 1 => 10.0,
                2 => 8.5,
                3 => 7.0,
                _ => 5.8,
            };
            div()
                .size(px(18.))
                .rounded(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .bg(background)
                .child(
                    div()
                        .text_size(px(font_size))
                        .font_medium()
                        .text_color(color)
                        .child(label),
                )
                .into_any_element()
        }
        LanguageGlyph::Lucide(name) => div()
            .size(px(18.))
            .flex()
            .items_center()
            .justify_center()
            .child(style::icon(
                name,
                if selected { selected_fg } else { muted },
                15.,
            ))
            .into_any_element(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax;

    #[test]
    fn common_languages_have_embedded_brand_svgs() {
        for name in [
            "Rust",
            "Python",
            "JavaScript",
            "TypeScript",
            "Go",
            "C",
            "C++",
            "Java",
            "HTML",
            "CSS",
            "Markdown",
            "SQL",
            "C#",
            "Bourne Again Shell (bash)",
        ] {
            match for_language(name) {
                LanguageGlyph::Brand { data, .. } => {
                    assert!(
                        data.starts_with(b"<svg"),
                        "brand asset for {name} is not SVG"
                    );
                }
                LanguageGlyph::Badge { label, .. } => {
                    assert!(!label.is_empty(), "empty badge for {name}");
                }
                LanguageGlyph::Lucide(_) => {}
            }
        }
        assert!(matches!(for_language("Rust"), LanguageGlyph::Brand { .. }));
        assert!(matches!(for_language("C#"), LanguageGlyph::Badge { .. }));
    }

    #[test]
    fn every_supported_language_resolves_to_a_glyph() {
        for info in syntax::supported_languages() {
            match for_language(&info.name) {
                LanguageGlyph::Brand { data, .. } => assert!(data.starts_with(b"<svg")),
                LanguageGlyph::Badge { label, .. } => assert!(!label.is_empty()),
                LanguageGlyph::Lucide(_) => {}
            }
        }
    }

    #[test]
    fn fallback_badges_use_initials_and_stable_colors() {
        let first = for_language("Unmapped Sample Language");
        let second = for_language("Unmapped Sample Language");
        match (first, second) {
            (
                LanguageGlyph::Badge {
                    label: first_label,
                    color: first_color,
                },
                LanguageGlyph::Badge {
                    label: second_label,
                    color: second_color,
                },
            ) => {
                assert_eq!(first_label, "US");
                assert_eq!(first_label, second_label);
                assert_eq!(first_color, second_color);
            }
            _ => panic!("expected badge fallback"),
        }
    }

    #[test]
    fn readable_accent_keeps_dark_and_light_icons_visible() {
        let black = readable_accent(0x000000, true);
        assert!(black.l >= 0.7);
        let white = readable_accent(0xFFFFFF, false);
        assert!(white.l <= 0.46);
    }
}
