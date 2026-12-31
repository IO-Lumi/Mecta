//! Small runtime localization layer. Russian is the default language and all
//! existing Russian strings act as the fallback; English translations are
//! passed next to them as `tr("Русский", "English")`.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

/// Interface language chosen in Settings.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// Russian, the original interface language.
    #[default]
    Russian,
    /// English.
    English,
}

impl Language {
    /// Languages in the order offered in Settings.
    pub const ALL: [Language; 2] = [Language::Russian, Language::English];
    /// Native names shown in the language picker.
    pub const LABELS: [&'static str; 2] = ["Русский", "English"];

    /// Index of the language in [`Language::ALL`].
    pub fn index(self) -> usize {
        match self {
            Language::Russian => 0,
            Language::English => 1,
        }
    }

    /// Language at `index`, falling back to Russian.
    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or_default()
    }
}

static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Makes `language` the active interface language.
pub fn set(language: Language) {
    CURRENT.store(language.index() as u8, Ordering::Relaxed);
}

/// Currently active interface language.
pub fn current() -> Language {
    Language::from_index(CURRENT.load(Ordering::Relaxed) as usize)
}

/// Whether English is currently selected.
pub fn is_english() -> bool {
    current() == Language::English
}

/// Picks the Russian or English variant of a string at runtime.
pub fn tr<'a>(russian: &'a str, english: &'a str) -> &'a str {
    if is_english() { english } else { russian }
}
