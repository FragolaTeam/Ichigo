use anyhow::{bail, Context, Result};
use reqwest::blocking::Client;
use reqwest::header::CONTENT_TYPE;
use serde_json::Value;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use ichigo_games::catalog::GameCatalogEntry;
use ichigo_games::manifest::Freshness;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Whole-transfer limit of the shared client; videos take far longer than a JSON answer.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_IMAGE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_VIDEO_BYTES: u64 = 1024 * 1024 * 1024;
/// Language of the manifest's `assets` used when the launcher's own language has no entry there.
const FALLBACK_LANGUAGE: &str = "en";

/// One client (and connection pool) for every artwork download: each blocking client owns a
/// hidden runtime thread, so building one per update wasted threads and connections.
fn http_client() -> Result<&'static Client> {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let built = Client::builder()
        .user_agent(ichigo_core::http::user_agent())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(TRANSFER_TIMEOUT)
        .build()
        .context("creating HTTP client")?;
    Ok(CLIENT.get_or_init(|| built))
}

// The window prefetches backgrounds while a newly opened library page may request the same
// assets. Keep at most one updater per game active: concurrent downloads can otherwise race while
// replacing the same files and needlessly duplicate HTTP requests. This lock is only held while
// checking/updating the set; never hold it during network or filesystem work.
static ACTIVE_UPDATES: OnceLock<(Mutex<HashSet<String>>, Condvar)> = OnceLock::new();

struct UpdateLease(String);

impl UpdateLease {
    /// Returns whether another caller completed the update while this caller was waiting.
    fn acquire(game_id: &str) -> (Option<Self>, bool) {
        let (active, changed) =
            ACTIVE_UPDATES.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()));
        let mut active = active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if active.contains(game_id) {
            while active.contains(game_id) {
                active = changed
                    .wait(active)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
            }
            // The previous updater has completed. Reuse its cache instead of issuing a second
            // metadata request or racing another replacement of the same files.
            return (None, true);
        }

        active.insert(game_id.to_owned());
        (Some(Self(game_id.to_owned())), false)
    }
}

impl Drop for UpdateLease {
    fn drop(&mut self) {
        let (active, changed) =
            ACTIVE_UPDATES.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()));
        let mut active = active
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        active.remove(&self.0);
        changed.notify_all();
    }
}

#[derive(Debug, Clone, Default)]
pub struct BackgroundAssets {
    pub static_path: Option<PathBuf>,
    pub video_path: Option<PathBuf>,
    pub overlay_path: Option<PathBuf>,
}

/// Addresses of one game's artwork in one language, as the game manifest publishes them.
#[derive(Debug, Default, PartialEq, Eq)]
struct ArtworkUrls {
    background: Option<String>,
    live_background: Option<String>,
    overlay: Option<String>,
}

pub(crate) fn background_dir(game_id: &str) -> PathBuf {
    ichigo_core::settings::data_dir()
        .join("resources")
        .join(game_id)
}

pub fn background_path(game_id: &str) -> PathBuf {
    background_dir(game_id).join("background.webp")
}

pub fn video_path(game_id: &str) -> PathBuf {
    background_dir(game_id).join("background.mp4")
}

pub fn overlay_path(game_id: &str) -> PathBuf {
    background_dir(game_id).join("background-overlay.webp")
}

fn metadata_path(game_id: &str) -> PathBuf {
    background_dir(game_id).join("background.url")
}

fn video_metadata_path(game_id: &str) -> PathBuf {
    background_dir(game_id).join("background.video.url")
}

fn overlay_metadata_path(game_id: &str) -> PathBuf {
    background_dir(game_id).join("background-overlay.url")
}

/// The version entry the launcher shows: the one named by `latest_version`, else the last one.
fn current_version_entry(manifest: &Value) -> Option<&Value> {
    let versions = manifest.get("game_versions")?.as_array()?;
    let latest = manifest.get("latest_version").and_then(Value::as_str);
    versions
        .iter()
        .find(|entry| {
            latest.is_some() && entry.pointer("/metadata/version").and_then(Value::as_str) == latest
        })
        .or_else(|| versions.last())
}

/// Reads `assets.<language>.{game_background, game_live_background, background_overlay}` of the
/// manifest's current version. A language the manifest does not publish falls back to English.
/// Pure: no network, so the shapes of real manifests are covered by tests.
fn artwork_urls(manifest: &Value, language: &str) -> ArtworkUrls {
    let Some(assets) = current_version_entry(manifest).and_then(|entry| entry.get("assets")) else {
        return ArtworkUrls::default();
    };
    let Some(localized) = [language, FALLBACK_LANGUAGE]
        .iter()
        .find_map(|key| assets.get(*key).filter(|value| value.is_object()))
    else {
        return ArtworkUrls::default();
    };
    let url = |key: &str| {
        localized
            .get(key)
            .and_then(Value::as_str)
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
    };
    ArtworkUrls {
        background: url("game_background"),
        live_background: url("game_live_background"),
        overlay: url("background_overlay"),
    }
}

fn current_metadata(path: &Path) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// Whether what was stored next to a file says it was downloaded from `url`. Older versions
/// stored `<language>\n<url>`; the address is the last line of both formats, so files from those
/// versions are not downloaded again.
fn stored_url_matches(stored: &str, url: &str) -> bool {
    stored.lines().last() == Some(url)
}

fn metadata_matches(path: &Path, url: &str) -> bool {
    current_metadata(path).is_some_and(|stored| stored_url_matches(&stored, url))
}

/// Downloads `url` to `path` through a temporary file, refusing anything that is not HTTPS or
/// that is larger than `max_bytes`.
fn download_file(client: &Client, url: &str, path: &Path, max_bytes: u64) -> Result<()> {
    if !url.starts_with("https://") {
        bail!("refusing to download {url}: not an HTTPS address");
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }

    let mut response = client.get(url).send()?.error_for_status()?;
    let is_html = response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.to_ascii_lowercase().contains("text/html"));
    if is_html {
        bail!("{url} returned HTML instead of the expected file");
    }
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes)
    {
        bail!("{url} is larger than the {max_bytes} bytes allowed");
    }
    let temp = path.with_extension("download");
    let file = File::create(&temp).with_context(|| format!("creating {}", temp.display()))?;
    // The buffered writer's capacity doubles as the copy chunk size.
    let mut file = BufWriter::with_capacity(256 * 1024, file);
    // One byte over the limit tells a file that is exactly `max_bytes` from one that exceeds it.
    let copied = std::io::copy(&mut (&mut response).take(max_bytes + 1), &mut file);
    let outcome = match copied {
        Ok(copied) if copied > max_bytes => Err(anyhow::anyhow!("{url} exceeds {max_bytes} bytes")),
        Ok(_) => file
            .flush()
            .with_context(|| format!("writing {}", temp.display())),
        Err(error) => Err(error).with_context(|| format!("downloading {url}")),
    };
    drop(file);
    if let Err(error) = outcome {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    fs::rename(&temp, path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

fn download_if_needed(
    client: &Client,
    url: Option<&str>,
    path: &Path,
    metadata: &Path,
    max_bytes: u64,
) -> Result<()> {
    let Some(url) = url else {
        return Ok(());
    };
    if path.is_file() && metadata_matches(metadata, url) {
        return Ok(());
    }

    download_file(client, url, path, max_bytes)?;
    fs::write(metadata, url).with_context(|| format!("writing {}", metadata.display()))?;
    Ok(())
}

pub fn cached_backgrounds(game_id: &str) -> BackgroundAssets {
    BackgroundAssets {
        static_path: background_path(game_id)
            .is_file()
            .then(|| background_path(game_id)),
        video_path: video_path(game_id).is_file().then(|| video_path(game_id)),
        overlay_path: overlay_path(game_id)
            .is_file()
            .then(|| overlay_path(game_id)),
    }
}

pub fn update_background(game: GameCatalogEntry) -> Result<BackgroundAssets> {
    // A startup prefetch and a page-level refresh can target the same game. The second caller
    // should use the current cache rather than race the first caller's writes.
    let (lease, another_update_finished) = UpdateLease::acquire(game.id);
    if another_update_finished {
        return Ok(cached_backgrounds(game.id));
    }
    let _lease = lease.expect("a game without an active update must acquire its lease");

    let biz = game.manifest_biz();
    // The same copy of the manifest serves every page and every check: it is asked about at most
    // once per `PASSIVE_TTL`, not once per call.
    let manifest = ichigo_games::manifest::game_manifest(biz, Freshness::Passive)?;
    let urls = artwork_urls(&manifest, &ichigo_locale::background_language());

    let client = http_client()?;
    download_if_needed(
        client,
        urls.background.as_deref(),
        &background_path(game.id),
        &metadata_path(game.id),
        MAX_IMAGE_BYTES,
    )?;

    let use_video = ichigo_core::settings::load_preferences().animated_background;
    if use_video {
        // A failed update keeps the video that is already cached.
        if let Err(error) = download_if_needed(
            client,
            urls.live_background.as_deref(),
            &video_path(game.id),
            &video_metadata_path(game.id),
            MAX_VIDEO_BYTES,
        ) {
            tracing::warn!(
                "[background] video download failed for {}: {error:#}",
                game.id
            );
        }
    } else {
        let _ = fs::remove_file(video_path(game.id));
        let _ = fs::remove_file(video_metadata_path(game.id));
    }

    download_if_needed(
        client,
        urls.overlay.as_deref(),
        &overlay_path(game.id),
        &overlay_metadata_path(game.id),
        MAX_IMAGE_BYTES,
    )?;

    if !use_video || urls.live_background.is_none() {
        let _ = fs::remove_file(video_path(game.id));
        let _ = fs::remove_file(video_metadata_path(game.id));
        let _ = fs::remove_file(background_dir(game.id).join("background.webm"));
    }
    if urls.overlay.is_none() {
        let _ = fs::remove_file(overlay_path(game.id));
        let _ = fs::remove_file(overlay_metadata_path(game.id));
    }

    Ok(cached_backgrounds(game.id))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shape of a real manifest (Petit Planet): `game_icon` sits next to the language objects.
    const MANIFEST: &str = r#"{
        "latest_version": "1.0.0",
        "game_versions": [
            {
                "metadata": { "version": "0.9.0" },
                "assets": { "en": { "game_background": "https://old/bg.webp" } }
            },
            {
                "metadata": { "version": "1.0.0" },
                "assets": {
                    "game_icon": "https://cdn/icon.png",
                    "en": {
                        "game_background": "https://cdn/en-bg.webp",
                        "game_live_background": "https://cdn/en-live.webm",
                        "background_overlay": "https://cdn/en-overlay.webp"
                    },
                    "es": {
                        "game_background": "https://cdn/es-bg.webp",
                        "game_live_background": "https://cdn/es-live.webm",
                        "background_overlay": "https://cdn/es-overlay.webp"
                    }
                }
            }
        ]
    }"#;

    fn manifest() -> Value {
        serde_json::from_str(MANIFEST).expect("the test manifest is valid JSON")
    }

    fn urls(background: &str, live: &str, overlay: &str) -> ArtworkUrls {
        ArtworkUrls {
            background: Some(background.to_owned()),
            live_background: Some(live.to_owned()),
            overlay: Some(overlay.to_owned()),
        }
    }

    #[test]
    fn each_language_reads_its_own_keys() {
        assert_eq!(
            artwork_urls(&manifest(), "es"),
            urls(
                "https://cdn/es-bg.webp",
                "https://cdn/es-live.webm",
                "https://cdn/es-overlay.webp"
            )
        );
        assert_eq!(
            artwork_urls(&manifest(), "en"),
            urls(
                "https://cdn/en-bg.webp",
                "https://cdn/en-live.webm",
                "https://cdn/en-overlay.webp"
            )
        );
    }

    #[test]
    fn a_language_the_manifest_does_not_publish_falls_back_to_english() {
        assert_eq!(
            artwork_urls(&manifest(), "fr"),
            artwork_urls(&manifest(), "en")
        );
        // `game_icon` is a string, not a language: it is never taken for one.
        assert_eq!(
            artwork_urls(&manifest(), "game_icon"),
            artwork_urls(&manifest(), "en")
        );
    }

    #[test]
    fn the_version_named_by_latest_version_wins_and_the_last_one_is_the_default() {
        let mut manifest = manifest();
        manifest["latest_version"] = Value::String("0.9.0".into());
        assert_eq!(
            artwork_urls(&manifest, "en").background.as_deref(),
            Some("https://old/bg.webp")
        );
        manifest["latest_version"] = Value::String("2.0.0".into());
        assert_eq!(
            artwork_urls(&manifest, "en").background.as_deref(),
            Some("https://cdn/en-bg.webp")
        );
        manifest["latest_version"] = Value::Null;
        assert_eq!(
            artwork_urls(&manifest, "en").background.as_deref(),
            Some("https://cdn/en-bg.webp")
        );
    }

    #[test]
    fn missing_or_empty_keys_are_none() {
        let manifest: Value = serde_json::from_str(
            r#"{"game_versions":[{"assets":{"en":{"game_background":"","background_overlay":"https://cdn/o.webp"}}}]}"#,
        )
        .expect("valid JSON");
        let found = artwork_urls(&manifest, "en");
        assert_eq!(found.background, None);
        assert_eq!(found.live_background, None);
        assert_eq!(found.overlay.as_deref(), Some("https://cdn/o.webp"));

        for text in [
            "{}",
            r#"{"game_versions":[]}"#,
            r#"{"game_versions":[{"metadata":{}}]}"#,
            r#"{"game_versions":[{"assets":{"game_icon":"https://cdn/i.png"}}]}"#,
        ] {
            let manifest: Value = serde_json::from_str(text).expect("valid JSON");
            assert_eq!(
                artwork_urls(&manifest, "en"),
                ArtworkUrls::default(),
                "{text}"
            );
        }
    }

    #[test]
    fn stored_address_matches_in_the_current_and_the_old_format() {
        let url = "https://cdn/en-bg.webp";
        assert!(stored_url_matches(url, url));
        assert!(
            stored_url_matches(&format!("en-us\n{url}"), url),
            "earlier versions"
        );
        assert!(!stored_url_matches("https://cdn/other.webp", url));
        assert!(!stored_url_matches("", url));
    }
}
