//! Translated texts for the settings types of `ichigo-games`.
//!
//! The crate only knows Fluent message ids; the application owns the translations. The trait
//! keeps the call sites (`value.label()`) unchanged. Texts that belong to a *game* (title,
//! description, tags, option labels) are not here: they come translated from its manifest.

use ichigo_games::library::{DxvkHud, FsrQuality, GamescopeFilter, GamescopeMode, SyncMode};

/// Drop-down label of a settings choice.
pub trait Labeled {
    fn label(self) -> String;
}

macro_rules! labeled {
    ($($ty:ty),+ $(,)?) => {
        $(impl Labeled for $ty {
            fn label(self) -> String {
                ichigo_locale::loader().get(self.label_id())
            }
        })+
    };
}

labeled!(
    DxvkHud,
    FsrQuality,
    SyncMode,
    GamescopeMode,
    GamescopeFilter
);
