use anyhow::{Context, Result};
use reqwest::blocking::Client;
use serde_json::Value;
use std::sync::OnceLock;
use std::time::Duration;

use ichigo_games::catalog::GameCatalogEntry;
pub(crate) use ichigo_games::manifest::Freshness;

mod live;
mod repository;

use repository::Delivery;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// Content-defined chunks listed by a chunk manifest.
    Chunked,
    /// Files listed by a file index.
    Indexed,
}

#[derive(Debug, Clone)]
pub struct DownloadJob {
    pub label: String,
    pub manifest: String,
    pub base_url: String,
    /// Delta jobs download LDiff patch ranges; chunked jobs download whole content.
    pub protocol: DownloadProtocol,
    /// Installed version key used to select the matching LDiff patch set.
    pub from_version: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadProtocol {
    /// The plan's [`Backend`] downloads the content.
    Full,
    Delta,
}

#[derive(Debug, Clone)]
pub struct InstallPlan {
    pub backend: Backend,
    pub version: String,
    pub jobs: Vec<DownloadJob>,
}

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_ATTEMPTS: u32 = 3;

static CLIENT: OnceLock<Client> = OnceLock::new();

/// One blocking client for all manifest lookups. Every blocking `Client` owns a hidden runtime
/// thread and connection pool, so building one per call (the library checks several games at
/// once) wasted threads and threw away keep-alive connections.
fn client() -> Result<&'static Client> {
    if let Some(client) = CLIENT.get() {
        return Ok(client);
    }
    let built = Client::builder()
        .user_agent(ichigo_core::http::user_agent())
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .build()
        .context("creating HTTP client")?;
    Ok(CLIENT.get_or_init(|| built))
}

fn is_transient(error: &reqwest::Error) -> bool {
    error.is_timeout()
        || error.is_connect()
        || error
            .status()
            .is_some_and(|status| status.is_server_error())
}

/// GET a JSON document, retrying transient network failures (timeouts, resets, 5xx) a couple of
/// times. A `429` is **not** retried: the host is put behind the persistent gate for as long as
/// its `Retry-After` says (see `ichigo_core::net_policy`), and this and every later call to it fail
/// at once, with the wait in the message, instead of making the block longer.
/// Other non-transient errors (4xx, malformed JSON) fail immediately.
pub(super) fn get_json(client: &Client, url: &str) -> Result<Value> {
    let shown = ichigo_core::net_policy::without_query(url);
    let host = ichigo_core::net_policy::host_of(url).unwrap_or_default();
    let mut attempt = 1;
    loop {
        if let Some(wait) = ichigo_core::net_policy::blocked_for(host) {
            anyhow::bail!(
                "{shown}: {host} asked to be left alone, retry in {}s",
                wait.as_secs()
            );
        }
        let result = client.get(url).send().and_then(|r| {
            if r.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
                let after = r
                    .headers()
                    .get(reqwest::header::RETRY_AFTER)
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned);
                let wait = ichigo_core::net_policy::record_limited(host, after.as_deref());
                tracing::warn!(
                    "[sources] {host} answered 429; not asking again for {}s",
                    wait.as_secs()
                );
            } else {
                ichigo_core::net_policy::record_success(host);
            }
            r.error_for_status()
        });
        match result {
            Ok(response) => {
                return response
                    .json()
                    .with_context(|| format!("parsing JSON from {shown}"));
            }
            Err(error) if attempt < MAX_ATTEMPTS && is_transient(&error) => {
                tracing::warn!(
                    "[sources] {shown}: attempt {attempt} failed ({}), retrying",
                    error.without_url()
                );
                std::thread::sleep(Duration::from_millis(500 * u64::from(attempt)));
                attempt += 1;
            }
            Err(error) => {
                return Err(error.without_url()).with_context(|| format!("requesting {shown}"));
            }
        }
    }
}

/// Percent-encode a value for use inside a URL query string (RFC 3986 unreserved characters
/// are kept), so values taken from remote JSON can never add or alter query parameters.
pub(super) fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Download locations announced by remote manifests must use TLS.
pub(super) fn is_https(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

pub(super) fn str_at<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut current = value;
    for key in path {
        current = current.get(*key)?;
    }
    current.as_str()
}

/// Job label of a voice pack. The voice code is read back from it (`operation::voice_code`).
fn voice_label(code: &str) -> String {
    format!("{code} voice pack")
}

fn download_manifest(game: &GameCatalogEntry, freshness: Freshness) -> Result<Value> {
    let biz = game.manifest_biz();
    ichigo_games::manifest::game_manifest(biz, freshness)
        .with_context(|| format!("fetching the {biz} manifest"))
}

/// Plan of a full install. `voices` are the voice-over language codes to include (see
/// [`GameCatalogEntry::voice_packs`]).
pub fn resolve(game: &GameCatalogEntry, voices: &[String]) -> Result<InstallPlan> {
    match game.live_catalog() {
        Some(live) => live::resolve(client()?, live, game.manifest_biz(), voices),
        None => repository::full_plan(&download_manifest(game, Freshness::Revalidate)?, voices),
    }
}

pub(crate) fn resolve_update(
    game: &GameCatalogEntry,
    installed_version: &str,
    voices: &[String],
) -> Result<InstallPlan> {
    resolve_update_with(game, installed_version, voices, Freshness::Revalidate)
}

/// Prefer the LDiff published in the download manifest for a live version transition; otherwise
/// take the full route, which reuses what is already on disk.
fn resolve_update_with(
    game: &GameCatalogEntry,
    installed_version: &str,
    voices: &[String],
    freshness: Freshness,
) -> Result<InstallPlan> {
    let root = download_manifest(game, freshness)?;
    if repository::delivery(&root)? == Delivery::Chunked {
        let biz = game.manifest_biz();
        if let Some(plan) =
            repository::update_plan_from_manifest(&root, biz, installed_version, voices)?
        {
            return Ok(plan);
        }
    }
    match game.live_catalog() {
        Some(live) => live::resolve(client()?, live, game.manifest_biz(), voices),
        None => repository::full_plan(&root, voices),
    }
}

/// Resolve the pre-download published in the download manifest (never the live catalogue, which
/// has no HDiff to offer). Only chunk games have one.
pub fn resolve_preload(
    game: &GameCatalogEntry,
    installed_version: Option<&str>,
    voices: &[String],
) -> Result<Option<InstallPlan>> {
    let root = download_manifest(game, Freshness::Revalidate)?;
    preload_of(game, &root, installed_version, voices)
}

fn preload_of(
    game: &GameCatalogEntry,
    root: &Value,
    installed_version: Option<&str>,
    voices: &[String],
) -> Result<Option<InstallPlan>> {
    if repository::delivery(root)? != Delivery::Chunked {
        return Ok(None);
    }
    repository::preload_plan_from_manifest(root, game.manifest_biz(), installed_version, voices)
}

/// A pre-download is only valid when the game itself is an HDiff for the installed version: there
/// is no full-download fallback for it.
pub(crate) fn is_hdiff_preload(plan: &InstallPlan) -> bool {
    plan.jobs
        .first()
        .is_some_and(|job| job.protocol == DownloadProtocol::Delta && job.from_version.is_some())
}

/// Version of the pre-download that can be applied to `installed_version` right now, or `None`
/// when there is nothing to pre-download. Unlike [`resolve_preload`] this never fails for a
/// published-but-unusable preload (no diff for the installed version, malformed metadata): the
/// button must simply stay hidden then.
pub fn preload_version(game: &GameCatalogEntry, installed_version: &str) -> Result<Option<String>> {
    // A button that appears on its own: a recent copy of the manifest is enough.
    let root = download_manifest(game, Freshness::Passive);
    let plan = match root
        .as_ref()
        .map_err(|error| anyhow::anyhow!("{error:#}"))
        .and_then(|root| preload_of(game, root, Some(installed_version), &[]))
    {
        Ok(Some(plan)) => plan,
        Ok(None) => return Ok(None),
        Err(error) => {
            tracing::debug!("[sources] {}: preload not usable: {error:#}", game.id);
            return Ok(None);
        }
    };
    if !is_hdiff_preload(&plan) {
        return Ok(None);
    }
    // Once the version is live it is a normal update (the update button's job).
    let live_version = match game.live_catalog() {
        Some(live) => live::branch_hint(client()?, live, game.manifest_biz())?.main_version,
        None => str_at(&root?, &["latest_version"])
            .unwrap_or("unknown")
            .to_owned(),
    };
    if !is_pending_preload(&plan.version, installed_version, &live_version) {
        return Ok(None);
    }
    Ok(Some(plan.version))
}

/// A preload is pending only while its version is neither installed nor already the live one.
fn is_pending_preload(preload: &str, installed: &str, live: &str) -> bool {
    preload != installed && preload != live
}

/// Is a newer live version published? Pre-download branches are deliberately excluded.
pub(crate) fn update_available(game: &GameCatalogEntry, installed_version: &str) -> Result<bool> {
    if let Some(live) = game.live_catalog() {
        let hint = live::branch_hint(client()?, live, game.manifest_biz())?;
        if let Some(answer) = decide_from_hint(&hint, installed_version) {
            return Ok(answer);
        }
    }
    // Only the version matters here, so no voice pack is requested.
    let plan = resolve_update_with(game, installed_version, &[], Freshness::Passive)?;
    Ok(plan.version != "unknown" && plan.version != installed_version)
}

/// `None` means the hint is not enough and the full plan must be resolved.
fn decide_from_hint(hint: &live::BranchHint, installed: &str) -> Option<bool> {
    if hint.main_version == "unknown" {
        return None;
    }
    if hint.main_version != installed {
        return Some(true);
    }
    // A pre-download is a separate operation and must not make the live update button appear.
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(protocol: DownloadProtocol, from_version: Option<&str>) -> DownloadJob {
        DownloadJob {
            label: "game data".to_owned(),
            manifest: "https://cdn.example/m".to_owned(),
            base_url: "https://cdn.example".to_owned(),
            protocol,
            from_version: from_version.map(str::to_owned),
        }
    }

    #[test]
    fn a_preload_must_be_an_hdiff_of_the_installed_version() {
        let plan = |jobs| InstallPlan {
            backend: Backend::Chunked,
            version: "7.2.0".to_owned(),
            jobs,
        };
        assert!(is_hdiff_preload(&plan(vec![job(
            DownloadProtocol::Delta,
            Some("7.1.0")
        )])));
        // A full download is never a pre-download.
        assert!(!is_hdiff_preload(&plan(vec![job(
            DownloadProtocol::Full,
            None
        )])));
        assert!(!is_hdiff_preload(&plan(vec![job(
            DownloadProtocol::Delta,
            None
        )])));
        assert!(!is_hdiff_preload(&plan(Vec::new())));
    }

    #[test]
    fn same_live_version_is_not_an_update_even_if_preload_exists() {
        let hint = live::BranchHint {
            main_version: "5.0.0".to_owned(),
        };
        assert_eq!(decide_from_hint(&hint, "5.0.0"), Some(false));
        assert_eq!(decide_from_hint(&hint, "4.9.0"), Some(true));
    }

    #[test]
    fn preload_is_pending_only_before_it_is_installed_or_live() {
        assert!(is_pending_preload("7.2.0", "7.1.0", "7.1.0"));
        // Already applied: the manifest may still list it.
        assert!(!is_pending_preload("7.2.0", "7.2.0", "7.1.0"));
        // Released: now a regular update.
        assert!(!is_pending_preload("7.2.0", "7.1.0", "7.2.0"));
    }
}
