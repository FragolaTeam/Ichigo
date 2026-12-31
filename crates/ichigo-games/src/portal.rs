//! Reading of the game portal published in FragolaTeam/game-manifests (see its
//! `docs/GAME_FORMAT.md`, the source of truth of every name used here).
//!
//! Pure functions: text in, typed data out. No network, no disk and no global state, so the format
//! is testable without either. Fetching and caching live in `portal_source`, the registry the rest
//! of the launcher reads in `catalog`.
//!
//! Two rules from the format shape the code:
//! - a game that does not validate is **skipped with a message**, never fatal for the others
//!   (`parse_game` returns `Err`, the caller collects the messages);
//! - **unknown features, option kinds and keys are ignored**, which is how the format grows
//!   without a launcher release.

use serde_json::Value;
use std::collections::BTreeMap;

/// The only `schema` this launcher understands. A different one is rejected as a whole, because
/// the meaning of its fields is not known.
pub const SUPPORTED_SCHEMA: u64 = 1;

/// A `{language: text}` map of the manifests.
pub type Localized = BTreeMap<String, String>;

/// The text for `language`, else for `default_language`, else any text, else empty.
pub fn pick<'a>(texts: &'a Localized, language: &str, default_language: &str) -> &'a str {
    texts
        .get(language)
        .or_else(|| texts.get(default_language))
        .or_else(|| texts.values().next())
        .map(String::as_str)
        .unwrap_or("")
}

// ---------------------------------------------------------------------------------------------
// catalog.json
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct IndexEntry {
    pub id: String,
    pub order: i64,
    pub manifest: String,
}

/// `catalog.json`: where everything else is and which games exist, already in display order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CatalogIndex {
    pub default_language: String,
    pub languages: Vec<String>,
    pub tags_url: Option<String>,
    pub audio_languages_url: Option<String>,
    pub common_settings_url: Option<String>,
    pub games: Vec<IndexEntry>,
    /// `base_url` of the catalog: what the keys of `revisions` are relative to.
    pub base_url: Option<String>,
    /// `revisions`: repository path -> fingerprint of the file's bytes. Empty for a catalog that
    /// predates the field (the launcher then revalidates each file with its `ETag`).
    pub revisions: BTreeMap<String, String>,
}

impl CatalogIndex {
    /// The revision the catalog announces for the file at `url`, if `url` is a file of its own
    /// repository that it lists.
    pub fn revision_of(&self, url: &str) -> Option<&str> {
        let path = url
            .strip_prefix(self.base_url.as_deref()?)?
            .strip_prefix('/')?;
        self.revisions.get(path).map(String::as_str)
    }
}

/// A game id becomes a file name in the cache: it must be a plain word, never a path.
fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn parse_index(text: &str) -> Result<CatalogIndex, String> {
    let root = parse_root(text, "catalog.json")?;
    let default_language = string(&root, "default_language").unwrap_or_else(|| "en".to_owned());
    let languages = strings(root.get("languages"));
    let vocabulary = root.get("vocabulary");
    let url_of = |key: &str| {
        vocabulary
            .and_then(|v| v.get(key))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let mut games = Vec::new();
    for (position, entry) in root
        .get("games")
        .and_then(Value::as_array)
        .ok_or("catalog.json: `games` is missing")?
        .iter()
        .enumerate()
    {
        // An entry the launcher cannot follow is dropped alone.
        let (Some(id), Some(manifest)) = (string(entry, "id"), string(entry, "manifest")) else {
            tracing::warn!("catalog.json: entry {position} has no `id` or `manifest`, skipped");
            continue;
        };
        if !is_safe_id(&id) {
            tracing::warn!("catalog.json: entry {position} has an unusable `id`, skipped");
            continue;
        }
        games.push(IndexEntry {
            id,
            order: entry.get("order").and_then(Value::as_i64).unwrap_or(0),
            manifest,
        });
    }
    Ok(CatalogIndex {
        default_language,
        languages,
        tags_url: url_of("tags"),
        audio_languages_url: url_of("audio_languages"),
        common_settings_url: string(&root, "common_settings"),
        games,
        base_url: string(&root, "base_url"),
        revisions: root
            .get("revisions")
            .and_then(Value::as_object)
            .map(|map| {
                map.iter()
                    .filter_map(|(path, rev)| Some((path.clone(), rev.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default(),
    })
}

// ---------------------------------------------------------------------------------------------
// vocabularies and common settings
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct TagInfo {
    pub label: Localized,
    /// Raw URL of a symbolic SVG.
    pub icon: Option<String>,
}

/// `vocabulary/tags.json`. Entries that are not valid are left out one by one.
pub fn parse_tags(text: &str) -> Result<BTreeMap<String, TagInfo>, String> {
    let root = parse_root(text, "tags.json")?;
    let mut tags = BTreeMap::new();
    for (id, entry) in root
        .get("tags")
        .and_then(Value::as_object)
        .ok_or("tags.json: `tags` is missing")?
        .iter()
    {
        let label = localized(entry.get("label"));
        if label.is_empty() {
            tracing::warn!("tags.json: tag `{id}` has no label, skipped");
            continue;
        }
        tags.insert(
            id.clone(),
            TagInfo {
                label,
                icon: string(entry, "icon"),
            },
        );
    }
    Ok(tags)
}

/// `vocabulary/audio_languages.json`: voice language code -> translated name.
pub fn parse_audio_languages(text: &str) -> Result<BTreeMap<String, Localized>, String> {
    let root = parse_root(text, "audio_languages.json")?;
    Ok(root
        .get("languages")
        .and_then(Value::as_object)
        .ok_or("audio_languages.json: `languages` is missing")?
        .iter()
        .map(|(code, names)| (code.clone(), localized(Some(names))))
        .collect())
}

/// One entry of `common/settings.json`. The launcher owns what the common settings *do*; the
/// registry only says which exist, which a game may override and which need a feature.
#[derive(Debug, Clone, PartialEq)]
pub struct CommonSetting {
    pub id: String,
    pub kind: String,
    pub overridable: bool,
    pub requires_feature: Option<String>,
    pub default: Value,
}

pub fn parse_common_settings(text: &str) -> Result<Vec<CommonSetting>, String> {
    let root = parse_root(text, "common/settings.json")?;
    Ok(root
        .get("settings")
        .and_then(Value::as_array)
        .ok_or("common/settings.json: `settings` is missing")?
        .iter()
        .filter_map(|entry| {
            Some(CommonSetting {
                id: string(entry, "id")?,
                kind: string(entry, "kind").unwrap_or_default(),
                overridable: entry
                    .get("overridable")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                requires_feature: string(entry, "requires_feature"),
                default: entry.get("default").cloned().unwrap_or(Value::Null),
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------------------------
// games/<id>/game.json
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub biz: String,
    /// Raw URL of the download manifest (`<biz>.json`).
    pub manifest: String,
    /// The publisher's live catalogue, for games whose version and files can be asked for
    /// directly. Without it the download manifest is the only source.
    pub live: Option<LiveCatalog>,
}

/// `source.live`: protocol `branch-build` (a branch listing naming the live version, then a build
/// listing of its chunk manifests).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveCatalog {
    pub game_id: String,
    /// Branch listing of `game_id`, ready to request.
    pub branches_url: String,
    /// Build listing, without its query.
    pub build_url: String,
}

/// `install.version_file`: a file of the game folder that must record the installed version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionFile {
    /// Plain `.ini` file name in the game folder.
    pub path: String,
    /// Contents, with `{version}` to replace.
    pub template: String,
}

impl VersionFile {
    pub fn render(&self, version: &str) -> String {
        self.template.replace("{version}", version)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FpsUnlockSpec {
    pub unlocker_id: String,
    /// Frame rates of the preset list, ascending.
    pub presets: Vec<u32>,
    pub custom_min: u32,
    pub custom_max: u32,
    pub default: u32,
    pub uses_delays: bool,
    /// The game offers the `vsync` setting (see `GameSettings::vsync`).
    pub vsync_toggle: bool,
    /// Where the unlocker runs: `executable_dir` (default) or `install_root`.
    pub game_dir: GameDir,
    pub registry: Option<RegistrySpec>,
}

impl FpsUnlockSpec {
    /// The presets of the list, ascending, limited to what the custom range accepts.
    pub fn presets(&self) -> Vec<u32> {
        let mut presets: Vec<u32> = self
            .presets
            .iter()
            .copied()
            .filter(|fps| (self.custom_min..=self.custom_max).contains(fps))
            .collect();
        presets.sort_unstable();
        presets.dedup();
        presets
    }

    /// `fps` limited to what the game accepts.
    pub fn clamp(&self, fps: u32) -> u32 {
        fps.clamp(self.custom_min, self.custom_max)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameDir {
    ExecutableDir,
    InstallRoot,
}

/// Wine registry value that must carry the FPS before the unlocker starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistrySpec {
    pub key: String,
    pub prefix: String,
    pub fields: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WishSpec {
    pub biz_prefix: String,
    pub screen_label: Localized,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceSpec {
    /// Codes of `vocabulary/audio_languages.json`, in display order.
    pub languages: Vec<String>,
    pub default: Vec<String>,
    /// `(code, file name)`: the file an installed pack leaves in the game folder.
    pub installed_markers: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Features {
    pub fps_unlock: Option<FpsUnlockSpec>,
    pub wish_history: Option<WishSpec>,
    pub voice_packs: Option<VoiceSpec>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionKind {
    Choice,
    Toggle,
    Number,
    Text,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: String,
    pub label: Localized,
    pub launch_args: Vec<String>,
}

/// While `option` equals `equals`, the setting `disable` cannot be changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Constraint {
    pub option: String,
    pub equals: String,
    pub disable: String,
    pub hint: Localized,
}

/// A setting a game adds to the common ones.
#[derive(Debug, Clone, PartialEq)]
pub struct OptionSpec {
    pub id: String,
    pub kind: OptionKind,
    /// Settings group it is drawn in (`graphics`, `compatibility`, `advanced`...).
    pub group: String,
    pub default: String,
    pub label: Localized,
    pub description: Localized,
    pub choices: Vec<Choice>,
    /// `ui: environment`: no widget; the user sets it through an environment variable.
    pub environment_key: Option<String>,
    /// Printed in the diagnostics report.
    pub report: bool,
    pub constraints: Vec<Constraint>,
    pub min: Option<i64>,
    pub max: Option<i64>,
}

/// Everything `games/<id>/game.json` says about one game.
#[derive(Debug, Clone, PartialEq)]
pub struct GameManifest {
    pub id: String,
    pub order: i64,
    pub name: Localized,
    pub developer: String,
    pub publisher: String,
    pub description: Localized,
    pub tags: Vec<String>,
    pub logo_url: String,
    pub poster_url: String,
    /// Id of the store listing the promotional images come from (Google Play).
    pub store_id: String,
    pub folder_name: String,
    pub source: Source,
    pub executables: Vec<String>,
    pub executable_subdirs: Vec<String>,
    pub version_file: Option<VersionFile>,
    pub compat_config: String,
    pub steam_game_id: String,
    /// Programs of the game Wine must not run (`launch.disabled_dlls`).
    pub disabled_dlls: Vec<String>,
    /// What the game expects from its launcher (`launch.launcher_ticket`, see `ticket`).
    pub launcher_ticket: Option<crate::ticket::TicketSpec>,
    pub features: Features,
    pub options: Vec<OptionSpec>,
    /// Default changes of common settings (`{"gamemode": true}`).
    pub overrides: BTreeMap<String, Value>,
}

pub fn parse_game(text: &str, expected_id: &str) -> Result<GameManifest, String> {
    let root = parse_root(text, "game.json")?;
    let id = string(&root, "id").ok_or("`id` is missing")?;
    if id != expected_id {
        return Err(format!("`id` is `{id}`, the catalog lists `{expected_id}`"));
    }
    // The id names folders and files of the launcher: keep it to what is safe in a file name.
    if !id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(format!("`id` `{id}` is not a lowercase slug"));
    }
    let name = localized(root.get("name"));
    if name.is_empty() {
        return Err("`name` has no text".into());
    }
    let source = root.get("source").ok_or("`source` is missing")?;
    let source = parse_source(source)?;
    let media = root.get("media");
    let media_url = |key: &str| {
        media
            .and_then(|m| string(m, key))
            .ok_or(format!("`media.{key}` is missing"))
    };
    let install = root.get("install");
    let executables = install
        .map(|i| strings(i.get("executables")))
        .unwrap_or_default();
    if executables.is_empty() {
        return Err("`install.executables` is empty".into());
    }
    if let Some(bad) = executables.iter().find(|name| name.contains(['/', '\\'])) {
        return Err(format!("executable `{bad}` is not a plain file name"));
    }
    let folder_name = root
        .get("library")
        .and_then(|l| string(l, "folder_name"))
        .ok_or("`library.folder_name` is missing")?;
    if folder_name.is_empty() || folder_name.contains(['/', '\\']) || folder_name.starts_with('.') {
        return Err(format!(
            "`library.folder_name` `{folder_name}` is not a folder name"
        ));
    }
    let launch = root.get("launch");
    let features = parse_features(root.get("features"))?;
    let mut options = Vec::new();
    for option in root
        .get("settings")
        .and_then(|s| s.get("options"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        // One bad or unknown option does not take the game down.
        match parse_option(option) {
            Ok(Some(spec)) => options.push(spec),
            Ok(None) => {}
            Err(error) => tracing::warn!("{id}: option skipped: {error}"),
        }
    }
    Ok(GameManifest {
        order: root.get("order").and_then(Value::as_i64).unwrap_or(0),
        name,
        developer: string(&root, "developer").unwrap_or_default(),
        publisher: string(&root, "publisher").unwrap_or_default(),
        description: localized(root.get("description")),
        tags: strings(root.get("tags")),
        logo_url: media_url("logo")?,
        poster_url: media_url("poster")?,
        store_id: media
            .and_then(|m| m.get("store"))
            .and_then(|s| string(s, "id"))
            .unwrap_or_default(),
        folder_name,
        source,
        executables,
        executable_subdirs: install
            .map(|i| strings(i.get("executable_subdirs")))
            .unwrap_or_default(),
        compat_config: launch
            .and_then(|l| string(l, "compat_config"))
            .unwrap_or_default(),
        steam_game_id: launch
            .and_then(|l| string(l, "steam_game_id"))
            .unwrap_or_else(|| "0".to_owned()),
        version_file: install
            .and_then(|i| i.get("version_file"))
            .and_then(parse_version_file),
        disabled_dlls: launch
            .map(|l| strings(l.get("disabled_dlls")))
            .unwrap_or_default()
            .into_iter()
            // They are joined into `WINEDLLOVERRIDES`: no separator may pass.
            .filter(|name| is_plain_name(name) && !name.contains([';', '=', ',', ' ']))
            .collect(),
        launcher_ticket: crate::ticket::from_launch(&id, launch),
        features,
        options,
        overrides: root
            .get("settings")
            .and_then(|s| s.get("overrides"))
            .and_then(Value::as_object)
            .map(|map| map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default(),
        id,
    })
}

/// A file name with no directory part that cannot be `.` or `..`.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.')
}

fn parse_source(source: &Value) -> Result<Source, String> {
    let https =
        |value: &Value, key: &str| string(value, key).filter(|url| url.starts_with("https://"));
    // An unknown protocol or an incomplete block is ignored: the download manifest still works.
    let live = source.get("live").and_then(|live| {
        if string(live, "protocol")? != "branch-build" {
            return None;
        }
        let game_id = string(source, "game_id")?;
        // The id goes into a URL: refuse anything that could add or change its parameters.
        if !game_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            return None;
        }
        Some(LiveCatalog {
            branches_url: https(live, "branches_url")?.replace("{game_id}", &game_id),
            build_url: https(live, "build_url")?,
            game_id,
        })
    });
    Ok(Source {
        biz: string(source, "biz").ok_or("`source.biz` is missing")?,
        manifest: string(source, "manifest").ok_or("`source.manifest` is missing")?,
        live,
    })
}

/// The portal is remote data that names a file the launcher will write: only a small `.ini`
/// directly in the game folder is accepted.
fn parse_version_file(value: &Value) -> Option<VersionFile> {
    let path = string(value, "path")?;
    let template = string(value, "template")?;
    (is_plain_name(&path)
        && path.ends_with(".ini")
        && template.len() <= 1024
        && template.contains("{version}"))
    .then_some(VersionFile { path, template })
}

fn parse_features(features: Option<&Value>) -> Result<Features, String> {
    let mut out = Features::default();
    let Some(features) = features else {
        return Ok(out);
    };
    // Only the capabilities this launcher knows are read; any other key is somebody else's.
    if let Some(fps) = features.get("fps_unlock").filter(|v| !v.is_null()) {
        let custom = fps.get("custom");
        let number = |value: Option<&Value>, key: &str| {
            value
                .and_then(|v| v.get(key))
                .and_then(Value::as_u64)
                .map(|n| n as u32)
        };
        let presets: Vec<u32> = fps
            .get("presets")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .map(|n| n as u32)
            .collect();
        let custom_min = number(custom, "min").ok_or("`features.fps_unlock.custom.min`")?;
        let custom_max = number(custom, "max").ok_or("`features.fps_unlock.custom.max`")?;
        if custom_min > custom_max {
            return Err("`features.fps_unlock.custom` has min above max".into());
        }
        out.fps_unlock = Some(FpsUnlockSpec {
            unlocker_id: string(fps, "unlocker_id").ok_or("`features.fps_unlock.unlocker_id`")?,
            presets,
            custom_min,
            custom_max,
            default: number(Some(fps), "default")
                .unwrap_or(custom_max)
                .clamp(custom_min, custom_max),
            uses_delays: fps
                .get("uses_delays")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            vsync_toggle: fps
                .get("vsync_toggle")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            game_dir: match string(fps, "game_dir").as_deref() {
                Some("install_root") => GameDir::InstallRoot,
                _ => GameDir::ExecutableDir,
            },
            registry: fps.get("registry").filter(|v| !v.is_null()).and_then(|r| {
                Some(RegistrySpec {
                    key: string(r, "key")?,
                    prefix: string(r, "prefix")?,
                    fields: strings(r.get("fields")),
                })
            }),
        });
    }
    if let Some(wish) = features.get("wish_history").filter(|v| !v.is_null()) {
        out.wish_history = Some(WishSpec {
            biz_prefix: string(wish, "biz_prefix").ok_or("`features.wish_history.biz_prefix`")?,
            screen_label: localized(wish.get("screen_label")),
        });
    }
    if let Some(voice) = features.get("voice_packs").filter(|v| !v.is_null()) {
        let languages = strings(voice.get("languages"));
        let default = strings(voice.get("default"))
            .into_iter()
            .filter(|code| languages.contains(code))
            .collect();
        let installed_markers = languages
            .iter()
            .filter_map(|code| {
                let file = string(voice.get("installed_markers")?, code)?;
                is_plain_name(&file).then(|| (code.clone(), file))
            })
            .collect();
        out.voice_packs = Some(VoiceSpec {
            languages,
            default,
            installed_markers,
        });
    }
    Ok(out)
}

/// `Ok(None)` for an option kind this launcher does not know (ignored by design).
fn parse_option(option: &Value) -> Result<Option<OptionSpec>, String> {
    let id = string(option, "id").ok_or("an option has no `id`")?;
    // The id is a key of the settings file: keep it to characters that need no escaping there.
    if !id
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    {
        return Err(format!("option id `{id}` is not a lowercase slug"));
    }
    let kind = match string(option, "kind").as_deref() {
        Some("choice") => OptionKind::Choice,
        Some("toggle") => OptionKind::Toggle,
        Some("number") => OptionKind::Number,
        Some("text") => OptionKind::Text,
        _ => return Ok(None),
    };
    let mut choices = Vec::new();
    for choice in option
        .get("choices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        choices.push(Choice {
            value: string(choice, "value").ok_or_else(|| format!("{id}: a choice has no value"))?,
            label: localized(choice.get("label")),
            launch_args: strings(choice.get("launch_args")),
        });
    }
    if kind == OptionKind::Choice && choices.is_empty() {
        return Err(format!("{id}: a choice option needs `choices`"));
    }
    let default = match option.get("default") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Bool(flag)) => flag.to_string(),
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    };
    if kind == OptionKind::Choice && !choices.iter().any(|c| c.value == default) {
        return Err(format!(
            "{id}: default `{default}` is not one of the choices"
        ));
    }
    let mut constraints = Vec::new();
    for constraint in option
        .get("constraints")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let when = constraint.get("when");
        let (Some(on), Some(equals), Some(disable)) = (
            when.and_then(|w| string(w, "option")),
            when.and_then(|w| scalar(w.get("equals"))),
            string(constraint, "disable"),
        ) else {
            continue;
        };
        constraints.push(Constraint {
            option: on,
            equals,
            disable,
            hint: localized(constraint.get("hint")),
        });
    }
    Ok(Some(OptionSpec {
        kind,
        group: string(option, "group").unwrap_or_else(|| "advanced".to_owned()),
        default,
        label: localized(option.get("label")),
        description: localized(option.get("description")),
        choices,
        environment_key: (string(option, "ui").as_deref() == Some("environment"))
            .then(|| string(option, "environment_key"))
            .flatten(),
        report: option
            .get("report")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        constraints,
        min: option.get("min").and_then(Value::as_i64),
        max: option.get("max").and_then(Value::as_i64),
        id,
    }))
}

// ---------------------------------------------------------------------------------------------
// small JSON helpers
// ---------------------------------------------------------------------------------------------

fn parse_root(text: &str, what: &str) -> Result<Value, String> {
    let root: Value = serde_json::from_str(text).map_err(|error| format!("{what}: {error}"))?;
    match root.get("schema").and_then(Value::as_u64) {
        Some(SUPPORTED_SCHEMA) => Ok(root),
        other => Err(format!(
            "{what}: schema {other:?} is not supported (this launcher reads {SUPPORTED_SCHEMA})"
        )),
    }
}

fn string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|text| !text.is_empty())
}

fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn localized(value: Option<&Value>) -> Localized {
    value
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(|map| map.iter())
        .filter_map(|(language, text)| Some((language.clone(), text.as_str()?.to_owned())))
        .collect()
}

/// A JSON string, number or boolean as the text the launcher stores it as.
fn scalar(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(text) => Some(text.clone()),
        Value::Bool(flag) => Some(flag.to_string()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_catalogs_revisions_are_read_and_looked_up_by_url() {
        let index = parse_index(
            r#"{"schema":1,"base_url":"https://h/raw","games":[],
               "revisions":{"games/a/logo.avif":"r1","bad":7,"vocabulary/tags.json":"r2"}}"#,
        )
        .unwrap();
        assert_eq!(
            index.revisions.len(),
            2,
            "a revision that is not text is dropped"
        );
        assert_eq!(
            index.revision_of("https://h/raw/games/a/logo.avif"),
            Some("r1")
        );
        assert_eq!(
            index.revision_of("https://h/raw/vocabulary/tags.json"),
            Some("r2")
        );
        assert_eq!(index.revision_of("https://h/raw/games/a/poster.avif"), None);
        // Another host, or the same prefix without the separating slash, is not this repository.
        assert_eq!(
            index.revision_of("https://evil/raw/games/a/logo.avif"),
            None
        );
        assert_eq!(index.revision_of("https://h/rawgames/a/logo.avif"), None);
    }

    #[test]
    fn a_catalog_without_revisions_is_valid_and_has_none() {
        let index = parse_index(r#"{"schema":1,"games":[]}"#).unwrap();
        assert!(index.revisions.is_empty());
        assert_eq!(index.revision_of("https://h/raw/x"), None);
    }

    #[test]
    fn a_game_id_that_is_a_path_is_left_out() {
        let index = parse_index(
            r#"{"schema":1,"games":[
                {"id":"../../etc/x","manifest":"https://h/a"},
                {"id":"a/b","manifest":"https://h/b"},
                {"id":"","manifest":"https://h/c"},
                {"id":"petit-planet","manifest":"https://h/d"}]}"#,
        )
        .unwrap();
        assert_eq!(index.games.len(), 1);
        assert_eq!(index.games[0].id, "petit-planet");
    }

    use super::*;

    fn fixture(id: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/fixtures/games/{id}.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    fn game(id: &str) -> GameManifest {
        parse_game(&fixture(id), id).unwrap()
    }

    #[test]
    fn every_real_manifest_parses() {
        for id in [
            "genshin-impact",
            "honkai-star-rail",
            "zenless-zone-zero",
            "honkai-impact-3rd",
            "wuthering-waves",
            "petit-planet",
        ] {
            let manifest = game(id);
            assert!(!manifest.name.is_empty(), "{id}");
            assert!(manifest.poster_url.starts_with("https://"), "{id}");
        }
    }

    #[test]
    fn wuthering_waves_options_and_constraint() {
        let wuwa = game("wuthering-waves");
        let api = wuwa
            .options
            .iter()
            .find(|o| o.id == "graphics_api")
            .unwrap();
        assert_eq!(api.kind, OptionKind::Choice);
        assert_eq!(api.default, "dx12");
        assert!(api.report);
        assert_eq!(api.choices[1].launch_args, ["-dx11"]);
        assert_eq!(api.constraints[0].disable, "dxvk_hud");
        let tier = wuwa
            .options
            .iter()
            .find(|o| o.id == "resource_tier")
            .unwrap();
        assert_eq!(tier.environment_key.as_deref(), Some("ICHIGO_KRQLV"));
        assert_eq!(wuwa.steam_game_id, "3513350");
    }

    #[test]
    fn fps_unlock_comes_from_the_manifest() {
        let fps = game("honkai-impact-3rd").features.fps_unlock.unwrap();
        assert_eq!(fps.unlocker_id, "bh3_global");
        assert_eq!(fps.registry.unwrap().fields.len(), 2);
        let genshin = game("genshin-impact").features.fps_unlock.unwrap();
        assert!(genshin.uses_delays);
        assert_eq!(genshin.clamp(1000), 480);
        assert!(genshin.vsync_toggle);
        assert!(
            game("petit-planet")
                .features
                .fps_unlock
                .unwrap()
                .vsync_toggle
        );
        assert!(
            !game("wuthering-waves")
                .features
                .fps_unlock
                .unwrap()
                .vsync_toggle
        );
    }

    #[test]
    fn petit_planet_folder_is_its_title() {
        let petit = game("petit-planet");
        assert_eq!(petit.folder_name, "Petit Planet");
        assert_eq!(petit.source.live.unwrap().game_id, "viiywh5G2H");
    }

    #[test]
    fn download_capabilities_are_read_from_data() {
        let manifest = game("genshin-impact");
        let live = manifest.source.live.unwrap();
        assert!(live.branches_url.ends_with("&game_ids[]=gopR6Cufr3"));
        let file = manifest.version_file.unwrap();
        assert_eq!(file.path, "config.ini");
        assert!(file.render("7.1.0").contains("\ngame_version=7.1.0\n"));
        let markers = manifest.features.voice_packs.unwrap().installed_markers;
        assert_eq!(markers.len(), 4);
        assert!(game("wuthering-waves").source.live.is_none());
        assert_eq!(game("wuthering-waves").disabled_dlls, ["KRSDKExternal.exe"]);
    }

    #[test]
    fn unusable_capability_data_is_ignored_not_trusted() {
        let base = fixture("genshin-impact");
        let parse =
            |from: &str, to: &str| parse_game(&base.replace(from, to), "genshin-impact").unwrap();
        assert!(parse("branch-build", "other").source.live.is_none());
        assert!(parse("https://sg-public-api", "http://sg-public-api")
            .source
            .live
            .is_none());
        assert!(parse("gopR6Cufr3", "a&b=c").source.live.is_none());
        assert!(parse("\"config.ini\"", "\"../config.ini\"")
            .version_file
            .is_none());
        assert!(parse("\"config.ini\"", "\"run.sh\"").version_file.is_none());
        assert!(parse(
            "\"compat_config\"",
            "\"disabled_dlls\": [\"a;b=n\"], \"compat_config\""
        )
        .disabled_dlls
        .is_empty());
    }

    #[test]
    fn an_unknown_option_kind_and_unknown_feature_are_ignored() {
        let mut text = fixture("wuthering-waves");
        text = text.replacen(
            "\"options\": [",
            "\"options\": [{\"id\":\"future\",\"kind\":\"hologram\"},",
            1,
        );
        text = text.replacen("\"features\": {", "\"features\": {\"teleport\": {}, ", 1);
        let manifest = parse_game(&text, "wuthering-waves").unwrap();
        assert!(manifest.options.iter().all(|o| o.id != "future"));
        assert!(manifest.options.len() >= 2);
    }

    #[test]
    fn an_invalid_game_is_an_error_not_a_panic() {
        assert!(parse_game("not json", "x").is_err());
        assert!(parse_game("{\"schema\":2}", "x").is_err());
        assert!(parse_game(&fixture("genshin-impact"), "other").is_err());
        let no_exe = fixture("genshin-impact").replace("GenshinImpact.exe", "a/b.exe");
        assert!(parse_game(&no_exe, "genshin-impact").is_err());
    }

    #[test]
    fn index_tags_audio_and_common_settings() {
        let dir = format!("{}/fixtures", env!("CARGO_MANIFEST_DIR"));
        let read = |name: &str| std::fs::read_to_string(format!("{dir}/{name}")).unwrap();
        let index = parse_index(&read("catalog.json")).unwrap();
        assert_eq!(index.games.len(), 7);
        assert!(index.tags_url.is_some() && index.common_settings_url.is_some());
        let tags = parse_tags(&read("tags.json")).unwrap();
        assert!(tags.values().all(|t| t.label.contains_key("en")));
        let audio = parse_audio_languages(&read("audio_languages.json")).unwrap();
        assert!(audio.contains_key("ja-jp"));
        let common = parse_common_settings(&read("common_settings.json")).unwrap();
        assert!(common.iter().any(|s| s.id == "dxvk_hud"));
    }

    #[test]
    fn pick_falls_back_to_the_default_language() {
        let mut texts = Localized::new();
        texts.insert("en".into(), "Hello".into());
        assert_eq!(pick(&texts, "es", "en"), "Hello");
        texts.insert("es".into(), "Hola".into());
        assert_eq!(pick(&texts, "es", "en"), "Hola");
        assert_eq!(pick(&Localized::new(), "es", "en"), "");
    }
}
