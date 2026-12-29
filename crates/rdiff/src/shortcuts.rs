//! Rebindable global shortcuts. Output-editor context bindings stay fixed.

use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShortcutDef {
    pub id: &'static str,
    /// Source-language label (also the i18n key).
    pub label: &'static str,
    pub default: &'static str,
}

pub const SHORTCUTS: &[ShortcutDef] = &[
    ShortcutDef {
        id: "save",
        label: "保存",
        default: "ctrl-s",
    },
    ShortcutDef {
        id: "save_as",
        label: "另存为",
        default: "ctrl-shift-s",
    },
    ShortcutDef {
        id: "open",
        label: "打开文件",
        default: "ctrl-o",
    },
    ShortcutDef {
        id: "reload",
        label: "重载输入",
        default: "f5",
    },
    ShortcutDef {
        id: "paste_input",
        label: "粘贴为输入",
        default: "ctrl-v",
    },
    ShortcutDef {
        id: "next_delta",
        label: "下一个差异",
        default: "f8",
    },
    ShortcutDef {
        id: "prev_delta",
        label: "上一个差异",
        default: "shift-f8",
    },
    ShortcutDef {
        id: "next_conflict",
        label: "下一个冲突",
        default: "f6",
    },
    ShortcutDef {
        id: "prev_conflict",
        label: "上一个冲突",
        default: "shift-f6",
    },
    ShortcutDef {
        id: "next_unsolved",
        label: "下一个未解决冲突",
        default: "f7",
    },
    ShortcutDef {
        id: "prev_unsolved",
        label: "上一个未解决冲突",
        default: "shift-f7",
    },
    ShortcutDef {
        id: "choose_a",
        label: "采用 A",
        default: "alt-1",
    },
    ShortcutDef {
        id: "choose_b",
        label: "采用 B",
        default: "alt-2",
    },
    ShortcutDef {
        id: "choose_c",
        label: "采用 C",
        default: "alt-3",
    },
    ShortcutDef {
        id: "edit_line",
        label: "编辑输出行",
        default: "f2",
    },
    ShortcutDef {
        id: "copy_line",
        label: "复制当前输出行",
        default: "ctrl-shift-c",
    },
    ShortcutDef {
        id: "auto_solve",
        label: "自动解决",
        default: "ctrl-m",
    },
    ShortcutDef {
        id: "cancel",
        label: "取消/关闭弹层",
        default: "escape",
    },
    ShortcutDef {
        id: "current_delta",
        label: "当前差异",
        default: "ctrl-space",
    },
    ShortcutDef {
        id: "first_delta",
        label: "首个差异",
        default: "ctrl-home",
    },
    ShortcutDef {
        id: "last_delta",
        label: "末个差异",
        default: "ctrl-end",
    },
    ShortcutDef {
        id: "open_find",
        label: "查找",
        default: "ctrl-f",
    },
    ShortcutDef {
        id: "find_next",
        label: "下一个查找命中",
        default: "f3",
    },
    ShortcutDef {
        id: "find_prev",
        label: "上一个查找命中",
        default: "shift-f3",
    },
    ShortcutDef {
        id: "print_html",
        label: "导出对照 HTML",
        default: "ctrl-p",
    },
    ShortcutDef {
        id: "open_settings",
        label: "打开设置",
        default: "ctrl-,",
    },
];

pub fn find_def(id: &str) -> Option<&'static ShortcutDef> {
    SHORTCUTS.iter().find(|def| def.id == id)
}

/// Keystroke currently used for `id` (override or default).
pub fn effective_keystroke(id: &str, overrides: &BTreeMap<String, String>) -> String {
    overrides
        .get(id)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .or_else(|| find_def(id).map(|def| def.default.to_owned()))
        .unwrap_or_default()
}

/// Validate a keystroke string before storing it in settings.
pub fn validate_keystroke(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.chars().any(char::is_whitespace) {
        return false;
    }
    let parts: Vec<&str> = value.split('-').collect();
    if parts.iter().any(|part| part.is_empty()) {
        return false;
    }
    let key = parts[parts.len() - 1];
    if matches!(
        key.to_ascii_lowercase().as_str(),
        "ctrl" | "control" | "shift" | "alt" | "platform" | "cmd" | "super" | "win" | "function"
    ) {
        return false;
    }
    parts[..parts.len() - 1].iter().all(|modifier| {
        matches!(
            modifier.to_ascii_lowercase().as_str(),
            "ctrl" | "control" | "shift" | "alt" | "platform" | "cmd" | "super" | "win" | "fn"
        )
    })
}

/// Pure binding list: action id + effective keystroke in declaration order.
pub fn shortcut_specs(overrides: &BTreeMap<String, String>) -> Vec<(&'static ShortcutDef, String)> {
    SHORTCUTS
        .iter()
        .map(|def| {
            let key = effective_keystroke(def.id, overrides);
            let key = if validate_keystroke(&key) {
                key
            } else {
                def.default.to_owned()
            };
            (def, key)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overrides_apply_and_invalid_values_fall_back_to_defaults() {
        let mut overrides = BTreeMap::new();
        overrides.insert("save".to_owned(), "ctrl-alt-s".to_owned());
        overrides.insert("open".to_owned(), "ctrl".to_owned());
        overrides.insert("unknown".to_owned(), "ctrl-k".to_owned());
        let specs = shortcut_specs(&overrides);
        assert_eq!(specs.len(), SHORTCUTS.len());
        let save = specs.iter().find(|(def, _)| def.id == "save").unwrap();
        assert_eq!(save.1, "ctrl-alt-s");
        let open = specs.iter().find(|(def, _)| def.id == "open").unwrap();
        assert_eq!(open.1, "ctrl-o");
        assert_eq!(effective_keystroke("save", &overrides), "ctrl-alt-s");
        assert_eq!(effective_keystroke("reload", &overrides), "f5");
        assert!(!validate_keystroke("ctrl-"));
        assert!(!validate_keystroke("ctrl-shift"));
        assert!(!validate_keystroke("not-a-mod-a"));
        assert!(validate_keystroke("ctrl-shift-z"));
        assert!(validate_keystroke("f8"));
        assert!(validate_keystroke("alt-3"));
    }
}
