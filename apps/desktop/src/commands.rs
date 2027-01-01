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
    /// Subtitle timing and checking.
    Subtitle,
    /// Video playback and frame tools.
    Video,
    /// Audio, speech and sync tools.
    Audio,
    /// Editing tools and checks.
    Tools,
    /// Translation and AI actions.
    Ai,
    /// Panel and theme visibility.
    View,
    /// Panel dismissal and focus movement.
    Window,
    /// Help, palette and update actions.
    Help,
}

impl CommandCategory {
    /// Every category in menu-bar order.
    pub const ALL: [Self; 10] = [
        Self::File,
        Self::Edit,
        Self::Subtitle,
        Self::Video,
        Self::Audio,
        Self::Tools,
        Self::Ai,
        Self::View,
        Self::Window,
        Self::Help,
    ];

    /// The catalogue id for this menu's heading.
    pub fn menu_key(self) -> &'static str {
        match self {
            Self::File => "menu.file",
            Self::Edit => "menu.edit",
            Self::Subtitle => "menu.subtitle",
            Self::Video => "menu.video",
            Self::Audio => "menu.audio",
            Self::Tools => "menu.tools",
            Self::Ai => "menu.ai",
            Self::View => "menu.view",
            Self::Window => "menu.window",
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
        id: "subtitle.apply-timing",
        category: CommandCategory::Subtitle,
        label_key: "command.apply_timing",
        keywords: "timing start end apply cue توقيت تطبيق",
        shortcut_action: None,
    },
    Command {
        id: "subtitle.shift-earlier",
        category: CommandCategory::Subtitle,
        label_key: "command.shift_earlier",
        keywords: "shift earlier all subtitles one second تقديم",
        shortcut_action: None,
    },
    Command {
        id: "subtitle.shift-later",
        category: CommandCategory::Subtitle,
        label_key: "command.shift_later",
        keywords: "shift later delay all subtitles one second تأخير",
        shortcut_action: None,
    },
    Command {
        id: "subtitle.spell-scan",
        category: CommandCategory::Subtitle,
        label_key: "command.run_spellcheck",
        keywords: "spell check scan run تدقيق إملائي",
        shortcut_action: None,
    },
    Command {
        id: "video.play-pause",
        category: CommandCategory::Video,
        label_key: "command.video_play_pause",
        keywords: "video play pause transport تشغيل إيقاف",
        shortcut_action: None,
    },
    Command {
        id: "video.stop",
        category: CommandCategory::Video,
        label_key: "command.video_stop",
        keywords: "video stop playback إيقاف",
        shortcut_action: None,
    },
    Command {
        id: "video.preview-position",
        category: CommandCategory::Video,
        label_key: "command.video_preview_position",
        keywords: "video preview frame playhead position معاينة",
        shortcut_action: None,
    },
    Command {
        id: "video.preview-cue",
        category: CommandCategory::Video,
        label_key: "command.video_preview_cue",
        keywords: "video preview selected cue frame معاينة الترجمة",
        shortcut_action: None,
    },
    Command {
        id: "video.sweep-keyframes",
        category: CommandCategory::Video,
        label_key: "command.video_sweep",
        keywords: "video keyframe sweep scene detect لقطات",
        shortcut_action: None,
    },
    Command {
        id: "video.accept-sweep",
        category: CommandCategory::Video,
        label_key: "command.video_accept_sweep",
        keywords: "video accept sweep proposals insert cues قبول",
        shortcut_action: None,
    },
    Command {
        id: "video.dismiss-sweep",
        category: CommandCategory::Video,
        label_key: "command.video_dismiss_sweep",
        keywords: "video dismiss sweep proposals clear تجاهل",
        shortcut_action: None,
    },
    Command {
        id: "video.ocr",
        category: CommandCategory::Video,
        label_key: "command.video_ocr",
        keywords: "video ocr read cues embedded frames قراءة",
        shortcut_action: None,
    },
    Command {
        id: "audio.run-asr",
        category: CommandCategory::Audio,
        label_key: "command.audio_transcribe",
        keywords: "audio speech transcribe whisper تفريغ الكلام",
        shortcut_action: None,
    },
    Command {
        id: "audio.cancel-asr",
        category: CommandCategory::Audio,
        label_key: "command.audio_cancel_transcribe",
        keywords: "audio speech cancel transcription إلغاء",
        shortcut_action: None,
    },
    Command {
        id: "audio.run-align",
        category: CommandCategory::Audio,
        label_key: "command.audio_align",
        keywords: "audio speech align subtitles مزامنة",
        shortcut_action: None,
    },
    Command {
        id: "audio.cancel-align",
        category: CommandCategory::Audio,
        label_key: "command.audio_cancel_align",
        keywords: "audio speech cancel align إلغاء",
        shortcut_action: None,
    },
    Command {
        id: "audio.run-tts",
        category: CommandCategory::Audio,
        label_key: "command.audio_synthesize",
        keywords: "audio speech synthesize tts generate توليد الكلام",
        shortcut_action: None,
    },
    Command {
        id: "audio.cancel-tts",
        category: CommandCategory::Audio,
        label_key: "command.audio_cancel_synthesize",
        keywords: "audio speech cancel synthesize tts إلغاء",
        shortcut_action: None,
    },
    Command {
        id: "audio.detect-sync",
        category: CommandCategory::Audio,
        label_key: "command.audio_detect_sync",
        keywords: "audio sync offset detect shift تزامن",
        shortcut_action: None,
    },
    Command {
        id: "audio.cancel-sync",
        category: CommandCategory::Audio,
        label_key: "command.audio_cancel_sync",
        keywords: "audio sync offset cancel إلغاء",
        shortcut_action: None,
    },
    Command {
        id: "audio.apply-sync",
        category: CommandCategory::Audio,
        label_key: "command.audio_apply_sync",
        keywords: "audio sync offset apply shift تطبيق",
        shortcut_action: None,
    },
    Command {
        id: "audio.detect-drift",
        category: CommandCategory::Audio,
        label_key: "command.audio_detect_drift",
        keywords: "audio drift timing detect انحراف",
        shortcut_action: None,
    },
    Command {
        id: "audio.cancel-drift",
        category: CommandCategory::Audio,
        label_key: "command.audio_cancel_drift",
        keywords: "audio drift cancel إلغاء",
        shortcut_action: None,
    },
    Command {
        id: "audio.apply-drift",
        category: CommandCategory::Audio,
        label_key: "command.audio_apply_drift",
        keywords: "audio drift correction apply تصحيح",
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
        id: "ai.translate-document",
        category: CommandCategory::Ai,
        label_key: "command.ai_translate_document",
        keywords: "ai translate document translation ترجمة",
        shortcut_action: None,
    },
    Command {
        id: "ai.translate-selected",
        category: CommandCategory::Ai,
        label_key: "command.ai_translate_selected",
        keywords: "ai translate selected cue translation ترجمة",
        shortcut_action: None,
    },
    Command {
        id: "ai.cancel",
        category: CommandCategory::Ai,
        label_key: "command.ai_cancel",
        keywords: "ai cancel translation إلغاء",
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
        id: "window.dismiss-panel",
        category: CommandCategory::Window,
        label_key: "command.dismiss_panel",
        keywords: "window close dismiss panel escape إغلاق",
        shortcut_action: None,
    },
    Command {
        id: "window.focus-next",
        category: CommandCategory::Window,
        label_key: "command.focus_next",
        keywords: "window focus next control tab التالي",
        shortcut_action: None,
    },
    Command {
        id: "window.focus-previous",
        category: CommandCategory::Window,
        label_key: "command.focus_previous",
        keywords: "window focus previous control shift tab السابق",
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
    Command {
        id: "help.check-for-updates",
        category: CommandCategory::Help,
        label_key: "command.check_for_updates",
        keywords: "update check version upgrade تحديثات",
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
    fn categories_follow_the_menu_bar_order() {
        assert_eq!(
            CommandCategory::ALL.map(CommandCategory::menu_key),
            [
                "menu.file",
                "menu.edit",
                "menu.subtitle",
                "menu.video",
                "menu.audio",
                "menu.tools",
                "menu.ai",
                "menu.view",
                "menu.window",
                "menu.help",
            ]
        );
        let mut last = 0;
        for command in COMMANDS {
            let position = CommandCategory::ALL
                .iter()
                .position(|category| *category == command.category)
                .expect("command category is in ALL");
            assert!(
                position >= last,
                "command {} is out of menu order",
                command.id
            );
            last = position;
        }
    }

    #[test]
    fn original_commands_keep_their_ids_and_categories() {
        let expected = [
            ("file.new", CommandCategory::File),
            ("file.open", CommandCategory::File),
            ("file.save", CommandCategory::File),
            ("file.save-as", CommandCategory::File),
            ("file.burn", CommandCategory::File),
            ("file.restore-draft", CommandCategory::File),
            ("file.discard-draft", CommandCategory::File),
            ("edit.undo", CommandCategory::Edit),
            ("edit.redo", CommandCategory::Edit),
            ("edit.insert", CommandCategory::Edit),
            ("edit.delete", CommandCategory::Edit),
            ("edit.split", CommandCategory::Edit),
            ("edit.merge", CommandCategory::Edit),
            ("edit.sort", CommandCategory::Edit),
            ("edit.find-next", CommandCategory::Edit),
            ("edit.replace-current", CommandCategory::Edit),
            ("edit.replace-all", CommandCategory::Edit),
            ("view.toggle-theme", CommandCategory::View),
            ("view.toggle-media", CommandCategory::View),
            ("view.toggle-ocr", CommandCategory::View),
            ("view.toggle-ai", CommandCategory::View),
            ("view.toggle-workspace", CommandCategory::View),
            ("view.toggle-speech", CommandCategory::View),
            ("view.toggle-batch", CommandCategory::View),
            ("view.toggle-preferences", CommandCategory::View),
            ("view.toggle-spellcheck", CommandCategory::View),
            ("view.toggle-update-center", CommandCategory::View),
            ("tools.toggle-issues", CommandCategory::Tools),
            ("tools.fix-issues", CommandCategory::Tools),
            ("tools.open-media", CommandCategory::Tools),
            ("tools.open-speech-audio", CommandCategory::Tools),
            ("tools.open-ocr-image", CommandCategory::Tools),
            ("help.command-palette", CommandCategory::Help),
            ("help.focus-editor", CommandCategory::Help),
            ("help.shortcuts", CommandCategory::Help),
        ];
        for (id, category) in expected {
            let command = COMMANDS
                .iter()
                .find(|command| command.id == id)
                .unwrap_or_else(|| panic!("missing original command {id}"));
            assert_eq!(command.category, category, "category changed for {id}");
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
