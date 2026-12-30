//! KDiff3-style `--cs key=value` configuration overrides and `--confighelp`.

use crate::settings::{FineDiffMode, Settings, ThemePref};

/// Every supported configuration key with a short description, in the order
/// printed by `--confighelp`.
pub const CONFIG_KEYS: &[(&str, &str)] = &[
    ("Theme", "界面主题：System / Light / Dark"),
    ("ShowWhitespace", "显示空白字符（空格/Tab）"),
    ("HighlightWhitespaceDelta", "高亮仅空白差异的行"),
    ("ShowOnlyDifferences", "仅显示差异块及上下文"),
    ("ContextLines", "仅显示差异时的上下文行数（0–50）"),
    ("IgnoreMinorDifferences", "忽略次要差异（空白及已忽略方面）"),
    ("MinorDifferencesBlue", "次要差异使用蓝色分层显示"),
    ("FineDiffMode", "行内细粒度差异：characters / words / off"),
    ("SmartLinePairing", "两路修改块按行相似度智能配对"),
    ("ShowLineNumbers", "显示行号槽"),
    ("WordWrap", "自动换行"),
    ("SyntaxHighlight", "启用语法高亮"),
    ("IgnoreCase", "行匹配忽略大小写"),
    ("IgnoreNumbers", "行匹配忽略数字"),
    ("IgnoreComments", "行匹配忽略 C/C++ 注释"),
    ("AutoAdvance", "解决冲突后自动前进到下一个未解决冲突"),
    ("AutoAdvanceDelay", "自动前进延迟（毫秒，0–2000）"),
    (
        "WhiteSpace2FileMergeDefault",
        "两文件合并空白冲突默认来源：0 关 / 1 A / 2 B / 3 C",
    ),
    (
        "WhiteSpace3FileMergeDefault",
        "三路合并空白冲突默认来源：0 关 / 1 A / 2 B / 3 C",
    ),
    ("AutoMergeRegExp", "整行匹配的正则自动合并表达式"),
    (
        "RunRegExpAutoMergeOnMergeStart",
        "合并开始时自动运行正则自动合并",
    ),
    ("CreateBakFiles", "覆盖保存前生成 <输出>.orig 备份"),
    ("AutoCopySelection", "自动复制输入/输出选区到剪贴板"),
    ("Language", "界面语言：zh-CN / en"),
    ("TabSize", "Tab 宽度（1–16）"),
    ("ReplaceTabs", "按 Tab 插入空格而非制表符"),
    ("AutoIndentation", "回车时保持当前行缩进"),
    ("FontFamily", "等宽字体族（留空沿用主题字体）"),
    ("FontSize", "字号（8–18 px）"),
    ("IgnorableCmdlineOptions", "忽略的未知 CLI 参数（分号分隔）"),
];

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}

fn parse_theme(value: &str) -> Option<ThemePref> {
    match value.trim().to_ascii_lowercase().as_str() {
        "system" | "0" => Some(ThemePref::System),
        "light" | "1" => Some(ThemePref::Light),
        "dark" | "2" => Some(ThemePref::Dark),
        _ => None,
    }
}

fn parse_fine_mode(value: &str) -> Option<FineDiffMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "characters" | "character" | "char" | "chars" | "字符" => Some(FineDiffMode::Characters),
        "words" | "word" | "词" => Some(FineDiffMode::Words),
        "off" | "none" | "disabled" | "关闭" => Some(FineDiffMode::Off),
        _ => None,
    }
}

fn parse_whitespace_default(value: &str) -> Option<u8> {
    match value.trim().to_ascii_lowercase().as_str() {
        "0" | "off" | "none" | "false" | "disable" => Some(0),
        "1" | "a" => Some(1),
        "2" | "b" => Some(2),
        "3" | "c" => Some(3),
        _ => None,
    }
}

fn parse_language(value: &str) -> Option<String> {
    let lower = value.trim().to_ascii_lowercase();
    if lower == "en" || lower.starts_with("en-") || lower.starts_with("en_") || lower == "english" {
        Some("en".to_owned())
    } else if lower == "zh"
        || lower == "zh-cn"
        || lower == "zh_cn"
        || lower == "chinese"
        || value.trim() == "中文"
        || value.trim() == "简体中文"
    {
        Some("zh-CN".to_owned())
    } else {
        None
    }
}

fn invalid(key: &str, value: &str, rule: &str) -> String {
    format!("配置键 {key} 的值无效: {value:?}（{rule}）")
}

fn set_key(settings: &mut Settings, key: &str, value: &str) -> Result<(), String> {
    let boolean = |settings: &mut Settings,
                   key: &str,
                   apply: fn(&mut Settings, bool)|
     -> Result<(), String> {
        let parsed = parse_bool(value).ok_or_else(|| invalid(key, value, "期望 true/false"))?;
        apply(settings, parsed);
        Ok(())
    };
    match key {
        "Theme" => {
            settings.theme =
                parse_theme(value).ok_or_else(|| invalid(key, value, "期望 System/Light/Dark"))?;
        }
        "ShowWhitespace" => boolean(settings, key, |s, v| s.show_whitespace_chars = v)?,
        "HighlightWhitespaceDelta" => {
            boolean(settings, key, |s, v| s.highlight_whitespace_delta = v)?
        }
        "ShowOnlyDifferences" => boolean(settings, key, |s, v| s.show_only_differences = v)?,
        "ContextLines" => {
            let parsed: u8 = value
                .trim()
                .parse()
                .map_err(|_| invalid(key, value, "期望 0–50 的整数"))?;
            if parsed > crate::view_filter::MAX_CONTEXT_LINES as u8 {
                return Err(invalid(key, value, "期望 0–50 的整数"));
            }
            settings.context_lines = parsed;
        }
        "IgnoreMinorDifferences" => boolean(settings, key, |s, v| s.ignore_minor_differences = v)?,
        "MinorDifferencesBlue" => boolean(settings, key, |s, v| s.minor_differences_blue = v)?,
        "FineDiffMode" => {
            settings.fine_diff_mode = parse_fine_mode(value)
                .ok_or_else(|| invalid(key, value, "期望 characters / words / off"))?;
        }
        "SmartLinePairing" => boolean(settings, key, |s, v| s.smart_line_pairing = v)?,
        "ShowLineNumbers" => boolean(settings, key, |s, v| s.show_line_numbers = v)?,
        "WordWrap" => boolean(settings, key, |s, v| s.word_wrap = v)?,
        "SyntaxHighlight" => boolean(settings, key, |s, v| s.syntax_highlight = v)?,
        "IgnoreCase" => boolean(settings, key, |s, v| s.ignore_case = v)?,
        "IgnoreNumbers" => boolean(settings, key, |s, v| s.ignore_numbers = v)?,
        "IgnoreComments" => boolean(settings, key, |s, v| s.ignore_comments = v)?,
        "AutoAdvance" => boolean(settings, key, |s, v| s.auto_advance = v)?,
        "AutoAdvanceDelay" => {
            let parsed: u64 = value
                .trim()
                .parse()
                .map_err(|_| invalid(key, value, "期望 0–2000 的整数"))?;
            if parsed > 2000 {
                return Err(invalid(key, value, "期望 0–2000 的整数"));
            }
            settings.auto_advance_delay_ms = parsed;
        }
        "WhiteSpace2FileMergeDefault" | "WhiteSpace3FileMergeDefault" => {
            let parsed = parse_whitespace_default(value)
                .ok_or_else(|| invalid(key, value, "期望 0/off、1/A、2/B 或 3/C"))?;
            if key == "WhiteSpace2FileMergeDefault" {
                settings.white_space_2file_default = parsed;
            } else {
                settings.white_space_3file_default = parsed;
            }
        }
        "AutoMergeRegExp" => {
            if !value.is_empty() {
                rdiff_core::validate_regex(value)
                    .map_err(|err| invalid(key, value, &format!("正则无效: {err}")))?;
            }
            settings.regex_auto_merge = value.to_owned();
        }
        "RunRegExpAutoMergeOnMergeStart" => {
            boolean(settings, key, |s, v| s.regex_on_merge_start = v)?
        }
        "CreateBakFiles" => boolean(settings, key, |s, v| s.create_backup_files = v)?,
        "AutoCopySelection" => boolean(settings, key, |s, v| s.auto_copy_selection = v)?,
        "Language" => {
            settings.language =
                parse_language(value).ok_or_else(|| invalid(key, value, "期望 zh-CN 或 en"))?;
        }
        "TabSize" => {
            let parsed: u8 = value
                .trim()
                .parse()
                .map_err(|_| invalid(key, value, "期望 1–16 的整数"))?;
            if !(1..=16).contains(&parsed) {
                return Err(invalid(key, value, "期望 1–16 的整数"));
            }
            settings.tab_size = parsed;
        }
        "ReplaceTabs" => boolean(settings, key, |s, v| s.replace_tabs = v)?,
        "AutoIndentation" => boolean(settings, key, |s, v| s.auto_indentation = v)?,
        "FontFamily" => settings.font_family = value.trim().to_owned(),
        "FontSize" => {
            let parsed: f32 = value
                .trim()
                .parse()
                .map_err(|_| invalid(key, value, "期望 8–18 的数字"))?;
            if !parsed.is_finite() || !(8.0..=18.0).contains(&parsed) {
                return Err(invalid(key, value, "期望 8–18 的数字"));
            }
            settings.font_size = parsed;
        }
        "IgnorableCmdlineOptions" => settings.ignorable_cmdline_options = value.to_owned(),
        _ => return Err(format!("未知配置键: {key}")),
    }
    Ok(())
}

/// Apply one `Key=Value` assignment from `--cs` (or a test/config helper).
pub fn apply_assignment(settings: &mut Settings, assignment: &str) -> Result<(), String> {
    let Some((key, value)) = assignment.split_once('=') else {
        return Err(format!("--cs 需要 Key=Value 形式（实际: {assignment:?}）"));
    };
    let key = key.trim();
    if key.is_empty() {
        return Err(format!("--cs 缺少键名: {assignment:?}"));
    }
    set_key(settings, key, value)
}

/// Current value of one configuration key, formatted for `--confighelp`.
pub fn current_value(settings: &Settings, key: &str) -> Option<String> {
    let value = match key {
        "Theme" => match settings.theme {
            ThemePref::System => "System",
            ThemePref::Light => "Light",
            ThemePref::Dark => "Dark",
        }
        .to_owned(),
        "ShowWhitespace" => settings.show_whitespace_chars.to_string(),
        "HighlightWhitespaceDelta" => settings.highlight_whitespace_delta.to_string(),
        "ShowOnlyDifferences" => settings.show_only_differences.to_string(),
        "ContextLines" => settings.context_lines.to_string(),
        "IgnoreMinorDifferences" => settings.ignore_minor_differences.to_string(),
        "MinorDifferencesBlue" => settings.minor_differences_blue.to_string(),
        "FineDiffMode" => match settings.fine_diff_mode {
            FineDiffMode::Characters => "characters",
            FineDiffMode::Words => "words",
            FineDiffMode::Off => "off",
        }
        .to_owned(),
        "SmartLinePairing" => settings.smart_line_pairing.to_string(),
        "ShowLineNumbers" => settings.show_line_numbers.to_string(),
        "WordWrap" => settings.word_wrap.to_string(),
        "SyntaxHighlight" => settings.syntax_highlight.to_string(),
        "IgnoreCase" => settings.ignore_case.to_string(),
        "IgnoreNumbers" => settings.ignore_numbers.to_string(),
        "IgnoreComments" => settings.ignore_comments.to_string(),
        "AutoAdvance" => settings.auto_advance.to_string(),
        "AutoAdvanceDelay" => settings.auto_advance_delay_ms.to_string(),
        "WhiteSpace2FileMergeDefault" => settings.white_space_2file_default.to_string(),
        "WhiteSpace3FileMergeDefault" => settings.white_space_3file_default.to_string(),
        "AutoMergeRegExp" => settings.regex_auto_merge.clone(),
        "RunRegExpAutoMergeOnMergeStart" => settings.regex_on_merge_start.to_string(),
        "CreateBakFiles" => settings.create_backup_files.to_string(),
        "AutoCopySelection" => settings.auto_copy_selection.to_string(),
        "Language" => settings.language.clone(),
        "TabSize" => settings.tab_size.to_string(),
        "ReplaceTabs" => settings.replace_tabs.to_string(),
        "AutoIndentation" => settings.auto_indentation.to_string(),
        "FontFamily" => settings.font_family.clone(),
        "FontSize" => settings.font_size().to_string(),
        "IgnorableCmdlineOptions" => settings.ignorable_cmdline_options.clone(),
        _ => return None,
    };
    Some(value)
}

/// Format the `--confighelp` listing with current values and descriptions.
pub fn config_help(settings: &Settings) -> String {
    let mut out = String::from("rdiff 配置键（--cs Key=Value 或设置文件 JSON 字段）:\n");
    for (key, description) in CONFIG_KEYS {
        let value = current_value(settings, key).unwrap_or_default();
        out.push_str(&format!("  {key} = {value}\n      {description}\n"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assignments_map_to_settings_and_validate_values() {
        let mut settings = Settings::default();
        let assignments = [
            "Theme=Dark",
            "ShowWhitespace=yes",
            "ShowOnlyDifferences=true",
            "ContextLines=7",
            "IgnoreMinorDifferences=on",
            "ShowLineNumbers=false",
            "WordWrap=on",
            "SyntaxHighlight=false",
            "IgnoreCase=1",
            "IgnoreNumbers=true",
            "IgnoreComments=yes",
            "AutoAdvance=true",
            "AutoAdvanceDelay=350",
            "WhiteSpace2FileMergeDefault=A",
            "WhiteSpace3FileMergeDefault=C",
            "AutoMergeRegExp=^Id: .*$",
            "RunRegExpAutoMergeOnMergeStart=true",
            "CreateBakFiles=false",
            "AutoCopySelection=on",
            "Language=English",
            "TabSize=8",
            "ReplaceTabs=no",
            "AutoIndentation=off",
            "FontFamily=Cascadia Mono",
            "FontSize=15.5",
            "IgnorableCmdlineOptions=-u;-query",
        ];
        for assignment in assignments {
            apply_assignment(&mut settings, assignment).unwrap();
        }
        assert_eq!(settings.theme, ThemePref::Dark);
        assert!(settings.show_whitespace_chars);
        assert!(settings.show_only_differences);
        assert_eq!(settings.context_lines, 7);
        assert!(settings.ignore_minor_differences);
        assert!(!settings.show_line_numbers);
        assert!(settings.word_wrap);
        assert!(!settings.syntax_highlight);
        assert!(settings.ignore_case);
        assert!(settings.ignore_numbers);
        assert!(settings.ignore_comments);
        assert!(settings.auto_advance);
        assert_eq!(settings.auto_advance_delay_ms, 350);
        assert_eq!(settings.white_space_2file_default, 1);
        assert_eq!(settings.white_space_3file_default, 3);
        assert_eq!(settings.regex_auto_merge, "^Id: .*$");
        assert!(settings.regex_on_merge_start);
        assert!(!settings.create_backup_files);
        assert!(settings.auto_copy_selection);
        assert_eq!(settings.language, "en");
        assert_eq!(settings.tab_size, 8);
        assert!(!settings.replace_tabs);
        assert!(!settings.auto_indentation);
        assert_eq!(settings.font_family, "Cascadia Mono");
        assert_eq!(settings.font_size, 15.5);
        assert_eq!(settings.ignorable_options(), vec!["-u", "-query"]);

        assert!(apply_assignment(&mut settings, "Nope=1").is_err());
        assert!(apply_assignment(&mut settings, "FontSize=99").is_err());
        assert!(apply_assignment(&mut settings, "ContextLines=51").is_err());
        assert!(apply_assignment(&mut settings, "ContextLines=-1").is_err());
        assert!(apply_assignment(&mut settings, "TabSize=0").is_err());
        assert!(apply_assignment(&mut settings, "Language=fr").is_err());
        assert!(apply_assignment(&mut settings, "AutoMergeRegExp=(").is_err());
        assert!(apply_assignment(&mut settings, "NotAnAssignment").is_err());
    }

    #[test]
    fn config_help_lists_all_keys_with_current_values() {
        let mut settings = Settings::default();
        apply_assignment(&mut settings, "Theme=Light").unwrap();
        apply_assignment(&mut settings, "FontSize=17").unwrap();
        let help = config_help(&settings);
        for (key, _) in CONFIG_KEYS {
            assert!(help.contains(key), "missing key {key}");
        }
        assert!(help.contains("Theme = Light"));
        assert!(help.contains("FontSize = 17"));
        assert!(help.contains("IgnorableCmdlineOptions = -u;-query;-html;-abort"));
        assert_eq!(current_value(&settings, "Unknown"), None);
    }
}
