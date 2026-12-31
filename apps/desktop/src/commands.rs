//! The desktop command registry.
//!
//! Every menu entry and command-palette result comes from [`COMMANDS`].
//! Each entry names a message the shell already handles; there is no path here
//! that can create a visible command with no implementation behind it.

/// Which top-level menu a command belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CommandCategory {
    /// File operations.
    File,
    /// Document editing.
    Edit,
    /// Panel and theme visibility.
    View,
    /// Editing tools and checks.
    Tools,
    /// Help and palette actions.
    Help,
}

impl CommandCategory {
    /// Every category in menu-bar order.
    pub const ALL: [Self; 5] = [Self::File, Self::Edit, Self::View, Self::Tools, Self::Help];

    /// The catalogue id for this menu's heading.
    pub fn menu_key(self) -> &'static str {
        match self {
            Self::File => "menu.file",
            Self::Edit => "menu.edit",
            Self::View => "menu.view",
            Self::Tools => "menu.tools",
            Self::Help => "menu.help",
        }
    }
}

/// One command in the menu bar and command palette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    /// Stable identifier used by messages and tests.
    pub id: &'static str,
    /// The menu that owns it.
    pub category: CommandCategory,
    /// Catalogue id for its label.
    pub label_key: &'static str,
    /// Extra search terms, including Arabic aliases, for the palette.
    pub keywords: &'static str,
    /// Configurable preference action whose shortcut should be shown, if any.
    pub shortcut_action: Option<&'static str>,
}

/// Every visible command, in menu order.
pub const COMMANDS: &[Command] = &[
    Command {
        id: "file.new",
        category: CommandCategory::File,
        label_key: "file.new",
        keywords: "new empty document clear ملف جديد",
        shortcut_action: Some("new"),
    },
    Command {
        id: "file.open",
        category: CommandCategory::File,
        label_key: "file.open",
        keywords: "open load subtitle file فتح",
        shortcut_action: Some("open"),
    },
    Command {
        id: "file.save",
        category: CommandCategory::File,
        label_key: "file.save",
        keywords: "save write حفظ",
        shortcut_action: Some("save"),
    },
    Command {
        id: "file.save-as",
        category: CommandCategory::File,
        label_key: "file.save_as",
        keywords: "save as export format حفظ باسم",
        shortcut_action: Some("save-as"),
    },
    Command {
        id: "file.burn",
        category: CommandCategory::File,
        label_key: "file.burn",
        keywords: "burn hardcode export video حرق",
        shortcut_action: None,
    },
    Command {
        id: "file.restore-draft",
        category: CommandCategory::File,
        label_key: "file.restore_draft",
        keywords: "restore draft recovery autosave استعادة",
        shortcut_action: None,
    },
    Command {
        id: "file.discard-draft",
        category: CommandCategory::File,
        label_key: "file.discard_draft",
        keywords: "discard delete draft recovery حذف",
        shortcut_action: None,
    },
    Command {
        id: "edit.undo",
        category: CommandCategory::Edit,
        label_key: "edit.undo",
        keywords: "undo revert تراجع",
        shortcut_action: Some("undo"),
    },
    Command {
        id: "edit.redo",
        category: CommandCategory::Edit,
        label_key: "edit.redo",
        keywords: "redo repeat إعادة",
        shortcut_action: Some("redo"),
    },
    Command {
        id: "edit.insert",
        category: CommandCategory::Edit,
        label_key: "edit.insert",
        keywords: "insert add cue جديد",
        shortcut_action: None,
    },
    Command {
        id: "edit.delete",
        category: CommandCategory::Edit,
        label_key: "edit.delete",
        keywords: "delete remove cue حذف",
        shortcut_action: None,
    },
    Command {
        id: "edit.split",
        category: CommandCategory::Edit,
        label_key: "edit.split",
        keywords: "split divide cue تقسيم",
        shortcut_action: None,
    },
    Command {
        id: "edit.merge",
        category: CommandCategory::Edit,
        label_key: "edit.merge",
        keywords: "merge join cue دمج",
        shortcut_action: None,
    },
    Command {
        id: "edit.sort",
        category: CommandCategory::Edit,
        label_key: "edit.sort",
        keywords: "sort order by start time ترتيب",
        shortcut_action: None,
    },
    Command {
        id: "edit.find-next",
        category: CommandCategory::Edit,
        label_key: "search.find_next",
        keywords: "find search next بحث",
        shortcut_action: Some("find"),
    },
    Command {
        id: "edit.replace-current",
        category: CommandCategory::Edit,
        label_key: "search.replace",
        keywords: "replace current row استبدال",
        shortcut_action: None,
    },
    Command {
        id: "edit.replace-all",
        category: CommandCategory::Edit,
        label_key: "search.replace_all",
        keywords: "replace all استبدال الكل",
        shortcut_action: None,
    },
    Command {
        id: "view.toggle-theme",
        category: CommandCategory::View,
        label_key: "command.toggle_theme",
        keywords: "theme dark light appearance مظهر",
        shortcut_action: None,
    },
    Command {
        id: "view.toggle-media",
        category: CommandCategory::View,
        label_key: "command.toggle_media",
        keywords: "media video audio preview panel وسائط",
        shortcut_action: None,
    },
    Command {
        id: "view.toggle-ocr",
        category: CommandCategory::View,
        label_key: "command.toggle_ocr",
        keywords: "ocr recognize image text panel تعرف",
        shortcut_action: None,
    },
    Command {
        id: "view.toggle-ai",
        category: CommandCategory::View,
        label_key: "command.toggle_ai",
        keywords: "ai translate panel translation ترجمة",
        shortcut_action: None,
    },
    Command {
        id: "view.toggle-workspace",
        category: CommandCategory::View,
        label_key: "command.toggle_workspace",
        keywords: "workspace pipeline panel مساحة العمل",
        shortcut_action: None,
    },
    Command {
        id: "view.toggle-speech",
        category: CommandCategory::View,
        label_key: "command.toggle_speech",
        keywords: "speech audio transcribe align tts panel كلام",
        shortcut_action: None,
    },
    Command {
        id: "view.toggle-batch",
        category: CommandCategory::View,
        label_key: "command.toggle_batch",
        keywords: "batch convert files panel دفعة",
        shortcut_action: Some("batch"),
    },
    Command {
        id: "view.toggle-preferences",
        category: CommandCategory::View,
        label_key: "command.toggle_preferences",
        keywords: "preferences settings options إعدادات",
        shortcut_action: Some("preferences"),
    },
    Command {
        id: "view.toggle-spellcheck",
        category: CommandCategory::View,
        label_key: "command.toggle_spellcheck",
        keywords: "spell check spelling dictionary تدقيق إملائي",
        shortcut_action: None,
    },
    Command {
        id: "view.toggle-update-center",
        category: CommandCategory::View,
        label_key: "command.toggle_update_center",
        keywords: "update upgrade center version تحديث",
        shortcut_action: None,
    },
    Command {
        id: "tools.toggle-issues",
        category: CommandCategory::Tools,
        label_key: "command.toggle_issues",
        keywords: "checks validation issues timing text فحص",
        shortcut_action: None,
    },
    Command {
        id: "tools.fix-issues",
        category: CommandCategory::Tools,
        label_key: "issues.fix_all",
        keywords: "fix repair validate issues إصلاح",
        shortcut_action: None,
    },
    Command {
        id: "tools.open-media",
        category: CommandCategory::Tools,
        label_key: "command.open_media",
        keywords: "open media video audio file فتح وسائط",
        shortcut_action: None,
    },
    Command {
        id: "tools.open-speech-audio",
        category: CommandCategory::Tools,
        label_key: "command.open_speech_audio",
        keywords: "open speech audio transcribe file صوت",
        shortcut_action: None,
    },
    Command {
        id: "tools.open-ocr-image",
        category: CommandCategory::Tools,
        label_key: "command.open_ocr_image",
        keywords: "open ocr image recognize صورة",
        shortcut_action: None,
    },
    Command {
        id: "help.command-palette",
        category: CommandCategory::Help,
        label_key: "menu.command_palette",
        keywords: "command palette search actions commands أوامر",
        shortcut_action: None,
    },
    Command {
        id: "help.focus-editor",
        category: CommandCategory::Help,
        label_key: "command.focus_editor",
        keywords: "focus editor cue text F6 تركيز",
        shortcut_action: None,
    },
    Command {
        id: "help.shortcuts",
        category: CommandCategory::Help,
        label_key: "command.keyboard_shortcuts",
        keywords: "keyboard shortcuts keys help اختصارات",
        shortcut_action: None,
    },
];

/// Commands in one category, in registry order.
pub fn in_category(category: CommandCategory) -> impl Iterator<Item = &'static Command> {
    COMMANDS
        .iter()
        .filter(move |command| command.category == category)
}

/// Commands matching a palette query by id, keywords or label text.
///
/// The comparison is case-insensitive; an empty query returns every command.
pub fn filter_commands(
    query: &str,
    label_for: impl Fn(&'static str) -> String,
) -> Vec<&'static Command> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return COMMANDS.iter().collect();
    }
    COMMANDS
        .iter()
        .filter(|command| {
            let haystack = format!(
                "{} {} {} {}",
                command.id,
                command.keywords,
                command.label_key,
                label_for(command.label_key)
            )
            .to_lowercase();
            haystack.contains(&needle)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn command_ids_are_unique() {
        let mut seen = HashSet::new();
        for command in COMMANDS {
            assert!(
                seen.insert(command.id),
                "duplicate command id {}",
                command.id
            );
        }
    }

    #[test]
    fn every_category_has_commands() {
        for category in CommandCategory::ALL {
            assert!(
                in_category(category).next().is_some(),
                "category {category:?} has no commands"
            );
        }
    }

    #[test]
    fn filter_matches_id_and_ignores_case() {
        let matches = filter_commands("SPELL", |_| String::new());
        assert!(
            matches
                .iter()
                .any(|command| command.id == "view.toggle-spellcheck")
        );
        assert!(matches.iter().all(|command| command.id != "file.new"));
    }

    #[test]
    fn filter_with_empty_query_returns_every_command() {
        assert_eq!(filter_commands("", |_| String::new()).len(), COMMANDS.len());
        assert_eq!(
            filter_commands("   ", |_| String::new()).len(),
            COMMANDS.len()
        );
    }
}
