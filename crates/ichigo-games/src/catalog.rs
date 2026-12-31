//! The games the launcher offers.
//!
//! **Nothing here names a game.** The catalogue is a runtime registry filled from the game portal
//! (FragolaTeam/game-manifests, read by `portal` and fetched by `portal_source`): a game appears
//! when its manifest is published and disappears when it is retired, without a launcher release.
//! Before the first load the registry is empty (`games()` is `&[]`), which the interface shows as
//! its loading / empty / error state.
//!
//! `GameCatalogEntry` keeps the shape the rest of the launcher already used (a small `Copy` value
//! with `id`, `folder_name`, ...): each snapshot is leaked once, so entries are `'static`. A
//! refresh that changes nothing installs nothing; one that does leaks one more snapshot (a few
//! kilobytes), which is the price of not threading lifetimes through every crate.

use std::collections::BTreeMap;
use std::sync::RwLock;

use crate::portal::{
    self, CommonSetting, FpsUnlockSpec, GameManifest, LiveCatalog, Localized, OptionSpec, TagInfo,
    VersionFile,
};

/// One game of the registry. Everything it says comes from its `game.json`.
#[derive(Debug, Clone, Copy)]
pub struct GameCatalogEntry {
    pub id: &'static str,
    /// Name in the portal's default language: for logs and error messages. The interface shows
    /// [`localized_title`](Self::localized_title).
    pub title: &'static str,
    /// Folder of the game below the games directory (`library.folder_name`).
    pub folder_name: &'static str,
    /// Raw URL of the store poster.
    pub poster: &'static str,
    /// Raw URL of the library icon.
    pub logo: &'static str,
    /// Store listing the promotional images are fetched from (`media.store.id`).
    pub play_id: &'static str,
    data: &'static GameManifest,
}

/// Everything the registry holds, replaced as a whole by [`install`].
#[derive(Debug)]
pub struct Snapshot {
    games: Vec<GameCatalogEntry>,
    tags: BTreeMap<String, TagInfo>,
    audio_languages: BTreeMap<String, Localized>,
    common_settings: Vec<CommonSetting>,
    default_language: String,
    /// Why games were left out, one line each (shown in the logs and the diagnostics).
    pub skipped: Vec<String>,
}

impl Snapshot {
    /// Builds a snapshot from parsed manifests. Games are ordered by `order`, then by `id`
    /// (the order the portal's catalog already has, enforced here so a hand-edited catalog
    /// cannot reorder the interface unexpectedly). A repeated id or folder keeps its first game.
    pub fn build(
        default_language: String,
        manifests: Vec<GameManifest>,
        tags: BTreeMap<String, TagInfo>,
        audio_languages: BTreeMap<String, Localized>,
        common_settings: Vec<CommonSetting>,
        mut skipped: Vec<String>,
    ) -> Self {
        let mut manifests = manifests;
        manifests.sort_by(|a, b| (a.order, &a.id).cmp(&(b.order, &b.id)));
        let mut games: Vec<GameCatalogEntry> = Vec::new();
        for manifest in manifests {
            if let Some(clash) = games
                .iter()
                .find(|g| g.id == manifest.id || g.folder_name == manifest.folder_name)
            {
                skipped.push(format!(
                    "{}: same id or folder as `{}`, skipped",
                    manifest.id, clash.id
                ));
                continue;
            }
            let data: &'static GameManifest = Box::leak(Box::new(manifest));
            games.push(GameCatalogEntry {
                id: &data.id,
                title: portal::pick(&data.name, &default_language, &default_language),
                folder_name: &data.folder_name,
                poster: &data.poster_url,
                logo: &data.logo_url,
                play_id: &data.store_id,
                data,
            });
        }
        Self {
            games,
            tags,
            audio_languages,
            common_settings,
            default_language,
            skipped,
        }
    }

    /// The games of the snapshot, in display order.
    pub fn games(&self) -> &[GameCatalogEntry] {
        &self.games
    }

    /// What distinguishes two snapshots for the interface: the same games with the same data.
    pub fn same_content_as(&self, other: &Snapshot) -> bool {
        self.games.len() == other.games.len()
            && self
                .games
                .iter()
                .zip(&other.games)
                .all(|(a, b)| a.data == b.data)
            && self.tags == other.tags
            && self.audio_languages == other.audio_languages
            && self.common_settings == other.common_settings
    }
}

static REGISTRY: RwLock<Option<&'static Snapshot>> = RwLock::new(None);
static LANGUAGE: RwLock<String> = RwLock::new(String::new());

/// Installs `snapshot` as the registry, replacing the previous one.
pub fn install(snapshot: Snapshot) {
    let leaked: &'static Snapshot = Box::leak(Box::new(snapshot));
    *REGISTRY.write().unwrap_or_else(|p| p.into_inner()) = Some(leaked);
}

/// Language the texts of the manifests are shown in (a code of the portal's `languages`).
pub fn set_language(language: &str) {
    *LANGUAGE.write().unwrap_or_else(|p| p.into_inner()) = language.to_owned();
}

fn snapshot() -> Option<&'static Snapshot> {
    *REGISTRY.read().unwrap_or_else(|p| p.into_inner())
}

/// The portal's own default language (`en`), `en` before the first load.
fn default_language() -> &'static str {
    snapshot().map_or("en", |s| s.default_language.as_str())
}

/// `texts` in the interface language, falling back to the portal's default language.
pub fn text(texts: &'static Localized) -> &'static str {
    // One lock at a time (see "Global state" in docs/ARCHITECTURE.md): the registry's first.
    let default = default_language();
    let language = LANGUAGE.read().unwrap_or_else(|p| p.into_inner());
    portal::pick(texts, &language, default)
}

/// Every game of the registry in display order (empty until the portal has been read).
pub fn games() -> &'static [GameCatalogEntry] {
    snapshot().map_or(&[], |s| s.games.as_slice())
}

pub fn by_id(id: &str) -> Option<&'static GameCatalogEntry> {
    games().iter().find(|game| game.id == id)
}

/// Whether the registry already holds exactly what `other` would install.
pub fn same_content_as(other: &Snapshot) -> bool {
    snapshot().is_some_and(|current| current.same_content_as(other))
}

/// Games left out of the last snapshot and why.
pub fn skipped() -> &'static [String] {
    snapshot().map_or(&[], |s| s.skipped.as_slice())
}

/// Common settings the portal declares (`common/settings.json`).
pub fn common_settings() -> &'static [CommonSetting] {
    snapshot().map_or(&[], |s| s.common_settings.as_slice())
}

/// A genre or feature tag: its translated label and the raw URL of its symbolic icon.
#[derive(Debug, Clone, Copy)]
pub struct GameTag {
    pub id: &'static str,
    pub label: &'static str,
    pub icon_url: Option<&'static str>,
}

/// A voice-over package that a game offers as a separate download.
#[derive(Debug, Clone, Copy)]
pub struct VoicePack {
    /// Language code. It is the `language` (or `matching_field`) of the download entries and
    /// names the pack's install slot (`en-us`, `ja-jp`...).
    pub code: &'static str,
    names: Option<&'static Localized>,
}

impl VoicePack {
    /// The language's name in the interface language (the code itself when the vocabulary has
    /// no entry for it).
    pub fn label(&self) -> &'static str {
        self.names.map_or(self.code, text)
    }
}

/// What the wish-history export can do for one game.
///
/// Games with this capability keep the link of their in-game history (the page wish trackers
/// import from) in the web cache of their embedded browser, but only after the player has opened
/// that history once. The link is recognised by the `game_biz` it carries, not by the id of the
/// event page, because those ids change between game versions.
#[derive(Debug, Clone, Copy)]
pub struct WishSupport {
    /// `game_biz` of the link without its region suffix (`abc` for `abc_global` and `abc_cn`).
    pub biz_prefix: &'static str,
    screen_label: &'static Localized,
}

impl WishSupport {
    /// Name of the in-game history screen ("Wish History", "Warp History"...), so the
    /// instructions can tell the player where to look.
    pub fn screen_label(&self) -> &'static str {
        text(self.screen_label)
    }
}

impl GameCatalogEntry {
    /// The full manifest of the game, for code that interprets a feature the catalogue does not
    /// wrap (`features`, `options`, `launch`...).
    pub fn manifest(&self) -> &'static GameManifest {
        self.data
    }

    /// `biz` of the game's download manifest in FragolaTeam/game-manifests.
    pub fn manifest_biz(&self) -> &'static str {
        &self.data.source.biz
    }

    /// The publisher's live catalogue, `None` when the download manifest is the only source.
    pub fn live_catalog(&self) -> Option<&'static LiveCatalog> {
        self.data.source.live.as_ref()
    }

    /// The file of the game folder that must record the installed version, if the game has one.
    pub fn version_file(&self) -> Option<&'static VersionFile> {
        self.data.version_file.as_ref()
    }

    /// `(code, file name)` of the files installed voice packs leave in the game folder.
    pub fn voice_markers(&self) -> &'static [(String, String)] {
        self.data
            .features
            .voice_packs
            .as_ref()
            .map_or(&[], |voice| voice.installed_markers.as_slice())
    }

    /// Name of the game in the interface language.
    pub fn localized_title(&self) -> &'static str {
        text(&self.data.name)
    }

    /// Store description in the interface language.
    pub fn localized_description(&self) -> &'static str {
        text(&self.data.description)
    }

    /// Studio that develops the game.
    pub fn developer(&self) -> &'static str {
        &self.data.developer
    }

    /// Company that publishes the game.
    pub fn publisher(&self) -> &'static str {
        &self.data.publisher
    }

    /// Genre and feature tags, in display order. A tag id the vocabulary does not define is left
    /// out rather than shown as a raw id.
    pub fn tags(&self) -> Vec<GameTag> {
        let Some(snapshot) = snapshot() else {
            return Vec::new();
        };
        self.data
            .tags
            .iter()
            .filter_map(|id| {
                let info = snapshot.tags.get(id)?;
                Some(GameTag {
                    id,
                    label: text(&info.label),
                    icon_url: info.icon.as_deref(),
                })
            })
            .collect()
    }

    /// FPS unlocker support, `None` when the unlocker cannot do anything for this game.
    pub fn fps_unlock(&self) -> Option<&'static FpsUnlockSpec> {
        self.data.features.fps_unlock.as_ref()
    }

    /// Wish-history export support, `None` for games that have no such history link.
    pub fn wish_history(&self) -> Option<WishSupport> {
        let wish = self.data.features.wish_history.as_ref()?;
        Some(WishSupport {
            biz_prefix: &wish.biz_prefix,
            screen_label: &wish.screen_label,
        })
    }

    /// Options the game adds to the common settings.
    pub fn options(&self) -> &'static [OptionSpec] {
        &self.data.options
    }

    /// Wine compatibility switches (`noxalia`...) the launch passes to the runner.
    pub fn compat_config(&self) -> &'static str {
        &self.data.compat_config
    }

    /// Programs of the game Wine must not run.
    pub fn disabled_dlls(&self) -> &'static [String] {
        &self.data.disabled_dlls
    }

    /// Steam app id the runner is told the game has (`0` for "none").
    pub fn launcher_ticket(&self) -> Option<&'static crate::ticket::TicketSpec> {
        self.data.launcher_ticket.as_ref()
    }

    pub fn steam_game_id(&self) -> &'static str {
        &self.data.steam_game_id
    }

    /// File names that identify an installed copy of the game.
    pub fn executable_candidates(&self) -> &'static [String] {
        &self.data.executables
    }

    /// Folders below the install root (besides the root itself) where the executable is normally
    /// found, so a typical install is recognised without searching the whole tree.
    fn executable_subdirs(&self) -> &'static [String] {
        &self.data.executable_subdirs
    }

    /// The game executable below `root`, if the game is installed there.
    pub fn find_executable(&self, root: &std::path::Path) -> Option<std::path::PathBuf> {
        /// Directories that only hold game data or unfinished downloads: thousands of files, and
        /// never an executable worth finding. Skipping them keeps the fallback search cheap.
        const SKIPPED_DIRS: &[&str] = &[
            "downloading",
            "patching",
            "repairing",
            "content",
            "paks",
            "streamingassets",
            "webcaches",
        ];

        if !root.is_dir() {
            return None;
        }
        let candidates = self.executable_candidates();
        // Cheap exact matches first (the root, then the usual subfolders), then a
        // case-insensitive search below the root.
        std::iter::once(root.to_path_buf())
            .chain(
                self.executable_subdirs()
                    .iter()
                    .map(|subdir| root.join(subdir)),
            )
            .flat_map(|dir| candidates.iter().map(move |name| dir.join(name)))
            .find(|path| path.is_file())
            .or_else(|| {
                ichigo_core::fs::find_file(
                    root,
                    8,
                    |dir| {
                        dir.file_name()
                            .and_then(|name| name.to_str())
                            .is_none_or(|name| {
                                !SKIPPED_DIRS
                                    .iter()
                                    .any(|skipped| skipped.eq_ignore_ascii_case(name))
                            })
                    },
                    |name| {
                        candidates
                            .iter()
                            .any(|candidate| candidate.eq_ignore_ascii_case(name))
                    },
                )
            })
    }

    pub fn is_installed(&self, root: &std::path::Path) -> bool {
        self.find_executable(root).is_some()
    }

    /// Voice-over packages this game lets the user choose from (empty when it has none), in the
    /// order of the manifest.
    pub fn voice_packs(&self) -> Vec<VoicePack> {
        let Some(voice) = self.data.features.voice_packs.as_ref() else {
            return Vec::new();
        };
        let audio = snapshot().map(|s| &s.audio_languages);
        voice
            .languages
            .iter()
            .map(|code| VoicePack {
                code,
                names: audio.and_then(|names| names.get(code)),
            })
            .collect()
    }

    /// Voice-over codes selected when nothing has been chosen yet: the manifest's `default`.
    pub fn default_voice_packs(&self) -> Vec<String> {
        self.data
            .features
            .voice_packs
            .as_ref()
            .map(|voice| voice.default.clone())
            .unwrap_or_default()
    }

    /// Keep only the codes this game really offers, once each, in the manifest's order.
    pub fn normalize_voice_packs<S: AsRef<str>>(&self, codes: &[S]) -> Vec<String> {
        self.voice_packs()
            .iter()
            .filter(|pack| codes.iter().any(|code| code.as_ref() == pack.code))
            .map(|pack| pack.code.to_owned())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    fn game(id: &str) -> &'static GameCatalogEntry {
        fixtures::install();
        by_id(id).unwrap()
    }

    #[test]
    fn every_portal_game_is_in_the_registry_in_catalog_order() {
        fixtures::install();
        let ids: Vec<_> = games().iter().map(|g| g.id).collect();
        assert_eq!(ids.len(), 7, "{ids:?}");
        assert!(ids.contains(&"petit-planet"));
    }

    #[test]
    fn folders_come_from_the_manifest() {
        // Library folder = game title for everyone, including Petit Planet.
        assert_eq!(game("petit-planet").folder_name, "Petit Planet");
        assert_eq!(game("genshin-impact").folder_name, "Genshin Impact");
    }

    #[test]
    fn every_game_has_a_download_manifest() {
        fixtures::install();
        for game in games() {
            assert!(!game.manifest_biz().is_empty(), "{}", game.id);
        }
        assert_eq!(game("wuthering-waves").manifest_biz(), "wuwa_global");
        assert_eq!(game("petit-planet").manifest_biz(), "hyg_global");
    }

    #[test]
    fn tags_are_translated_and_keep_manifest_order() {
        let tags = game("petit-planet").tags();
        assert_eq!(tags.len(), 5);
        assert!(tags
            .iter()
            .all(|t| !t.label.is_empty() && t.icon_url.is_some()));
    }

    #[test]
    fn voice_packs() {
        let codes: Vec<_> = game("genshin-impact")
            .voice_packs()
            .iter()
            .map(|p| p.code)
            .collect();
        assert_eq!(codes, ["en-us", "ja-jp", "ko-kr", "zh-cn"]);
        assert!(!game("genshin-impact").voice_packs()[1].label().is_empty());
        assert!(game("honkai-impact-3rd").voice_packs().is_empty());
        assert!(game("wuthering-waves").default_voice_packs().is_empty());
        assert_eq!(game("genshin-impact").default_voice_packs(), ["en-us"]);
        assert_eq!(
            game("zenless-zone-zero").normalize_voice_packs(&["ko-kr", "xx-xx", "en-us", "ko-kr"]),
            ["en-us", "ko-kr"]
        );
    }

    #[test]
    fn wish_history_follows_the_manifest_and_biz() {
        fixtures::install();
        let supported: Vec<_> = games()
            .iter()
            .filter(|g| g.wish_history().is_some())
            .map(|g| g.id)
            .collect();
        assert_eq!(supported.len(), 3, "{supported:?}");
        for game in games() {
            if let Some(w) = game.wish_history() {
                let biz = game.manifest_biz();
                assert!(biz.starts_with(w.biz_prefix), "{}", game.id);
                assert!(!w.screen_label().is_empty());
            }
        }
    }

    #[test]
    fn executables() {
        assert_eq!(
            game("petit-planet").executable_candidates(),
            ["PetitPlanet.exe"]
        );
    }

    #[test]
    fn a_duplicate_folder_or_id_is_left_out_alone() {
        let raw = fixtures::raw();
        let mut manifests: Vec<_> = raw
            .games
            .iter()
            .map(|(id, text)| crate::portal::parse_game(text.as_ref().unwrap(), id).unwrap())
            .collect();
        let mut clone = manifests[0].clone();
        clone.id = "clone".into();
        manifests.push(clone);
        let snapshot = Snapshot::build(
            "en".into(),
            manifests,
            Default::default(),
            Default::default(),
            vec![],
            vec![],
        );
        assert_eq!(snapshot.games.len(), 7);
        assert_eq!(snapshot.skipped.len(), 1, "{:?}", snapshot.skipped);
    }

    /// A game the launcher has never heard of, from a publisher it has never heard of, is
    /// offered from its manifest alone.
    #[test]
    fn a_new_game_needs_only_its_manifest() {
        let text = include_str!("../fixtures/games/silver-palace.json")
            .replace("silver-palace", "new-game")
            .replace("Silver Palace", "New Game")
            .replace("\"elementa\"", "\"someone-new\"");
        let manifest = crate::portal::parse_game(&text, "new-game").unwrap();
        let snapshot = Snapshot::build(
            "en".into(),
            vec![manifest],
            Default::default(),
            Default::default(),
            vec![],
            vec![],
        );
        assert_eq!(snapshot.games.len(), 1, "{:?}", snapshot.skipped);
    }
}
