use anyhow::{bail, Context, Result};
use flate2::read::GzDecoder;
use liblzma::read::XzDecoder;
use reqwest::blocking::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tar::Archive;

use crate::model::{Runner, RunnerProvider, RunnerStage};
use ichigo_core::settings;

#[derive(Debug, Deserialize)]
struct Release {
    assets: Vec<Asset>,
}

#[derive(Debug, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: Option<String>,
    download_url: Option<String>,
}

/// Error returned by [`RunnerService::install_with_progress`] when the installation was stopped
/// through its cancel flag. Everything the attempt created has been deleted by then.
#[derive(Debug)]
pub struct InstallCancelled;

impl std::fmt::Display for InstallCancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("runner installation cancelled")
    }
}

impl std::error::Error for InstallCancelled {}

/// Whether `error` is the result of a cancelled installation rather than a failure.
pub fn is_cancelled(error: &anyhow::Error) -> bool {
    error.downcast_ref::<InstallCancelled>().is_some()
}

/// Upper bound for the release-list requests.
const API_TIMEOUT: Duration = Duration::from_secs(30);
/// Upper bound for a whole runner download: the blocking client's default of 30 s would cut off
/// any archive that takes longer than that to arrive.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(3 * 60 * 60);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// Largest amount of data a runner archive may unpack to; protects the disk from archive bombs.
const MAX_UNPACKED_BYTES: u64 = 32 * 1024 * 1024 * 1024;

/// How often a download reports its progress (and measures its speed).
const STAGE_INTERVAL: Duration = Duration::from_millis(250);

/// Newest release of every provider, as of the last time its list was fetched. Shared by every
/// `RunnerService` of the process: the one that fetches the lists at startup is not the one the
/// game page asks "is there a newer runner?".
static LATEST: OnceLock<Mutex<HashMap<RunnerProvider, Runner>>> = OnceLock::new();

fn latest_cache() -> &'static Mutex<HashMap<RunnerProvider, Runner>> {
    LATEST.get_or_init(|| Mutex::new(HashMap::new()))
}

fn check_cancelled(cancel: &AtomicBool) -> Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(InstallCancelled.into());
    }
    Ok(())
}

pub struct RunnerService {
    /// Short timeouts, for the release lists. Built on first use: every blocking client owns a
    /// background thread, and most services only ever list the installed runners.
    client: OnceLock<Client>,
    /// Long total timeout, for the archives. Built on first use.
    download_client: OnceLock<Client>,
    runners_dir: PathBuf,
}

impl RunnerService {
    pub fn new() -> Result<Arc<Self>> {
        let runners_dir = settings::runners_dir();
        for provider in RunnerProvider::ALL {
            fs::create_dir_all(runners_dir.join(provider.directory_name()))
                .with_context(|| format!("creating runner directory for {provider}"))?;
        }
        Ok(Arc::new(Self {
            client: OnceLock::new(),
            download_client: OnceLock::new(),
            runners_dir,
        }))
    }

    /// Client for the release lists.
    fn api_client(&self) -> Result<&Client> {
        if let Some(client) = self.client.get() {
            return Ok(client);
        }
        let built = Client::builder()
            .user_agent(ichigo_core::http::user_agent())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(API_TIMEOUT)
            .build()
            .context("creating HTTP client")?;
        Ok(self.client.get_or_init(|| built))
    }

    /// Client for the runner archives.
    fn transfer_client(&self) -> Result<&Client> {
        if let Some(client) = self.download_client.get() {
            return Ok(client);
        }
        let built = Client::builder()
            .user_agent(ichigo_core::http::user_agent())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(DOWNLOAD_TIMEOUT)
            .tcp_keepalive(Duration::from_secs(30))
            .build()
            .context("creating HTTP download client")?;
        Ok(self.download_client.get_or_init(|| built))
    }

    pub fn provider_dir(&self, provider: RunnerProvider) -> PathBuf {
        self.runners_dir.join(provider.directory_name())
    }

    pub fn is_installed(&self, provider: RunnerProvider, name: &str) -> bool {
        is_safe_name(name) && self.provider_dir(provider).join(name).is_dir()
    }

    /// The provider an installed runner belongs to, or `None` when no provider has a `proton`
    /// script under that name.
    pub fn provider_for(&self, name: &str) -> Option<RunnerProvider> {
        if !is_safe_name(name) {
            return None;
        }
        RunnerProvider::ALL.into_iter().find(|provider| {
            self.provider_dir(*provider)
                .join(name)
                .join("proton")
                .is_file()
        })
    }

    pub fn proton_path(&self, name: &str) -> Option<PathBuf> {
        let provider = self.provider_for(name)?;
        Some(self.provider_dir(provider).join(name).join("proton"))
    }

    pub fn installed_count(&self) -> usize {
        RunnerProvider::ALL
            .iter()
            .map(|p| self.installed_for(*p).len())
            .sum()
    }

    pub fn default_runner(&self) -> Option<String> {
        for provider in RunnerProvider::ALL {
            let mut installed = self.installed_for(provider);
            installed.sort_by(|a, b| runner_name_cmp(b, a));
            if let Some(name) = installed.into_iter().next() {
                return Some(name);
            }
        }
        None
    }

    /// The newest release `provider` offered the last time [`fetch`](Self::fetch) succeeded for
    /// it, or `None` while nothing was fetched yet (or the lists could not be reached).
    pub fn latest(provider: RunnerProvider) -> Option<Runner> {
        latest_cache().lock().ok()?.get(&provider).cloned()
    }

    /// The release the *updatable runners* mode would update `runner_name` to: the newest one of
    /// its provider, when that is newer than `runner_name`. `None` when `runner_name` is not an
    /// installed runner, is already the newest, or the newest release is not known (offline).
    pub fn pending_update(&self, runner_name: &str) -> Option<Runner> {
        let provider = self.provider_for(runner_name)?;
        newer_release(runner_name, Self::latest(provider))
    }

    pub fn installed_for(&self, provider: RunnerProvider) -> Vec<String> {
        fs::read_dir(self.provider_dir(provider))
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| {
                let e = e.ok()?;
                e.file_type()
                    .ok()?
                    .is_dir()
                    .then(|| e.file_name().to_string_lossy().into_owned())
            })
            .collect()
    }

    pub fn fetch(&self, provider: RunnerProvider) -> Result<Vec<Runner>> {
        let releases: Vec<Release> = self
            .api_client()?
            .get(provider.source_url())
            .header("Accept", "application/json")
            .send()
            .with_context(|| format!("fetching {provider} releases"))?
            .error_for_status()
            .with_context(|| format!("{provider} returned an HTTP error"))?
            .json()
            .with_context(|| format!("parsing {provider} release list"))?;

        let mut runners = Vec::new();
        for release in releases {
            let Some(asset) = release
                .assets
                .into_iter()
                .find(|a| a.name.ends_with("-x86_64.tar.xz") || a.name.ends_with("-x86_64.tar.gz"))
            else {
                continue;
            };
            let Some(url) = asset.browser_download_url.or(asset.download_url) else {
                continue;
            };
            if !is_https(&url) {
                continue;
            }
            let Some(name) = normalize_runner_name(&asset.name) else {
                continue;
            };
            let mut runner = Runner::new(provider, name.clone(), asset.name, url);
            runner.installed = self.is_installed(provider, &name);
            runners.push(runner);
        }
        // The releases come newest first (see `runner_controller`, which relies on it too).
        if let (Some(newest), Ok(mut cache)) = (runners.first(), latest_cache().lock()) {
            cache.insert(provider, newest.clone());
        }
        Ok(runners)
    }

    /// Downloads and installs a runner, reporting the download as a fraction between 0 and 1. `None` means the
    /// size is not known (or the archive is being unpacked) and the progress is indeterminate.
    /// The callback runs on the installing thread and is called only when the percentage changes.
    ///
    /// Setting `cancel` stops the download or the unpacking, whichever is running, and the call
    /// returns an [`InstallCancelled`] error (see [`is_cancelled`]). The staging directory with the
    /// partial archive and the partially unpacked files is deleted, so the runner leaves no trace.
    pub fn install_with_progress(
        &self,
        runner: &Runner,
        cancel: &AtomicBool,
        mut on_progress: impl FnMut(Option<f64>),
    ) -> Result<()> {
        let mut last_percent = None;
        let mut size_unknown_reported = false;
        self.install_staged(runner, cancel, |stage| match stage {
            RunnerStage::Downloading {
                received,
                total: Some(total),
                ..
            } => {
                let percent = (received.min(total) * 100 / total) as u32;
                if last_percent != Some(percent) {
                    last_percent = Some(percent);
                    on_progress(Some(f64::from(percent) / 100.0));
                }
            }
            RunnerStage::Downloading { total: None, .. } => {
                if !size_unknown_reported {
                    size_unknown_reported = true;
                    on_progress(None);
                }
            }
            // Unpacking has no size to report.
            RunnerStage::Extracting => on_progress(None),
            RunnerStage::RemovingOld => {}
        })
    }

    /// Updates to `runner` for the *updatable runners* mode: installs it (unless it is already
    /// installed) and then deletes every other version of its provider, so only the newest
    /// runner of each kind remains. Every step is reported through `on_stage`.
    ///
    /// `cancel` works as in [`install_with_progress`](Self::install_with_progress), but only
    /// until the new runner is installed: the previous versions are never removed unless the
    /// new one is in place, so a cancelled or failed update leaves the old runner usable.
    pub fn update_runner(
        &self,
        runner: &Runner,
        cancel: &AtomicBool,
        mut on_stage: impl FnMut(RunnerStage),
    ) -> Result<()> {
        if !self.is_installed(runner.provider, &runner.name) {
            self.install_staged(runner, cancel, &mut on_stage)?;
        }
        on_stage(RunnerStage::RemovingOld);
        self.remove_other_versions(runner.provider, &runner.name)?;
        Ok(())
    }

    /// Deletes every installed version of `provider` except `keep`, and returns their names.
    /// Nothing is deleted unless `keep` is a complete installed runner of that provider, so the
    /// launcher can never end up with no runner of the kind.
    pub fn remove_other_versions(
        &self,
        provider: RunnerProvider,
        keep: &str,
    ) -> Result<Vec<String>> {
        if !is_safe_name(keep)
            || !self
                .provider_dir(provider)
                .join(keep)
                .join("proton")
                .is_file()
        {
            bail!("runner {keep} is not installed; no other version was removed");
        }
        let mut removed = Vec::new();
        let mut failures = Vec::new();
        for name in self.installed_for(provider) {
            if name == keep || !is_safe_name(&name) {
                continue;
            }
            match fs::remove_dir_all(self.provider_dir(provider).join(&name)) {
                Ok(()) => removed.push(name),
                Err(error) => failures.push(format!("{name}: {error}")),
            }
        }
        if !failures.is_empty() {
            bail!(
                "could not remove the previous runners: {}",
                failures.join("; ")
            );
        }
        Ok(removed)
    }

    /// Downloads and unpacks `runner`, reporting each step through `on_stage`.
    fn install_staged(
        &self,
        runner: &Runner,
        cancel: &AtomicBool,
        mut on_stage: impl FnMut(RunnerStage),
    ) -> Result<()> {
        if !is_safe_name(&runner.name) {
            bail!("invalid runner name");
        }
        if !is_https(&runner.download_url) {
            bail!("runner has no HTTPS download URL");
        }
        if !is_safe_name(&runner.filename) {
            bail!("invalid runner archive name");
        }
        if self.is_installed(runner.provider, &runner.name) {
            bail!("runner {} is already installed", runner.name);
        }

        let provider_dir = self.provider_dir(runner.provider);
        let staging = tempfile::Builder::new()
            .prefix(".install-")
            .tempdir_in(&self.runners_dir)
            .context("creating runner staging directory")?;
        let archive_path = staging.path().join(&runner.filename);

        check_cancelled(cancel)?;
        let mut response = self
            .transfer_client()?
            .get(&runner.download_url)
            .send()
            .with_context(|| format!("downloading {}", runner.name))?
            .error_for_status()
            .with_context(|| format!("download failed for {}", runner.name))?;
        let total = response.content_length().filter(|total| *total > 0);
        let mut file = File::create(&archive_path)?;
        let mut buffer = vec![0u8; 128 * 1024];
        let mut received = 0u64;
        let mut speed = 0u64;
        let mut last_report = Instant::now();
        let mut last_report_bytes = 0u64;
        on_stage(RunnerStage::Downloading {
            received,
            total,
            speed,
        });
        loop {
            check_cancelled(cancel)?;
            let read = response
                .read(&mut buffer)
                .with_context(|| format!("downloading {}", runner.name))?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])?;
            received += read as u64;
            let elapsed = last_report.elapsed();
            if elapsed >= STAGE_INTERVAL {
                speed = (((received - last_report_bytes) as f64) / elapsed.as_secs_f64()) as u64;
                last_report = Instant::now();
                last_report_bytes = received;
                on_stage(RunnerStage::Downloading {
                    received,
                    total,
                    speed,
                });
            }
        }
        file.flush()?;
        drop(file);
        check_cancelled(cancel)?;
        // The last report, so the download ends at its real size.
        on_stage(RunnerStage::Downloading {
            received,
            total,
            speed,
        });
        // The download is over; unpacking has no size to report.
        on_stage(RunnerStage::Extracting);

        let extract_dir = staging.path().join("extracted");
        fs::create_dir(&extract_dir)?;
        extract_archive(&archive_path, &extract_dir, cancel).map_err(|error| {
            if is_cancelled(&error) {
                error
            } else {
                error.context(format!("extracting {}", runner.filename))
            }
        })?;

        // Last chance to stop: after the rename the runner is installed.
        check_cancelled(cancel)?;
        let root = find_extracted_root(&extract_dir)?;
        let final_path = provider_dir.join(&runner.name);
        if final_path.exists() {
            bail!("runner {} is already installed", runner.name);
        }
        fs::rename(&root, &final_path)
            .with_context(|| format!("installing runner {}", runner.name))?;
        Ok(())
    }

    pub fn remove(&self, runner: &Runner) -> Result<()> {
        if !is_safe_name(&runner.name) {
            bail!("invalid runner name");
        }
        if self.installed_count() <= 1 {
            bail!("cannot remove the last installed runner");
        }
        let path = self.provider_dir(runner.provider).join(&runner.name);
        if !path.is_dir() {
            bail!("runner {} is not installed", runner.name);
        }
        fs::remove_dir_all(&path).with_context(|| format!("removing runner {}", runner.name))?;
        Ok(())
    }
}

/// `latest` when it is a release newer than the installed `runner_name`.
fn newer_release(runner_name: &str, latest: Option<Runner>) -> Option<Runner> {
    latest.filter(|latest| {
        latest.name != runner_name
            && runner_name_cmp(&latest.name, runner_name) == std::cmp::Ordering::Greater
    })
}

fn normalize_runner_name(filename: &str) -> Option<String> {
    ["-x86_64.tar.xz", "-x86_64.tar.gz"]
        .iter()
        .find_map(|suffix| filename.strip_suffix(suffix).map(str::to_owned))
}

fn is_https(url: &str) -> bool {
    url.get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
}

fn is_safe_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !Path::new(name).is_absolute()
        && !name.contains('/')
        && !name.contains('\\')
}
fn extract_archive(archive_path: &Path, destination: &Path, cancel: &AtomicBool) -> Result<()> {
    let file = File::open(archive_path)?;
    let reader: Box<dyn Read> = if archive_path.to_string_lossy().ends_with(".tar.xz") {
        Box::new(XzDecoder::new(file))
    } else {
        Box::new(GzDecoder::new(file))
    };
    let mut archive = Archive::new(reader);
    let mut unpacked = 0u64;
    for entry in archive.entries()? {
        check_cancelled(cancel)?;
        let mut entry = entry?;
        unpacked = unpacked.saturating_add(entry.size());
        if unpacked > MAX_UNPACKED_BYTES {
            bail!("archive unpacks to more than the allowed size");
        }
        let path = entry.path()?.into_owned();
        if path.components().any(|c| {
            matches!(
                c,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        }) {
            bail!("archive contains an unsafe path: {}", path.display());
        }
        // `unpack_in` also refuses to write through a symlink that leaves `destination`.
        if !entry.unpack_in(destination)? {
            bail!("archive path escapes staging directory: {}", path.display());
        }
    }
    Ok(())
}
fn find_extracted_root(dir: &Path) -> Result<PathBuf> {
    let mut entries = fs::read_dir(dir)?.collect::<io::Result<Vec<_>>>()?;
    if entries.len() == 1 && entries[0].file_type()?.is_dir() {
        return Ok(entries.remove(0).path());
    }
    Ok(dir.to_path_buf())
}

fn runner_name_cmp(left: &str, right: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let mut left_parts = left
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty());
    let mut right_parts = right
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty());

    loop {
        match (left_parts.next(), right_parts.next()) {
            (Some(l), Some(r)) => {
                let lv = l.parse::<u64>().unwrap_or(0);
                let rv = r.parse::<u64>().unwrap_or(0);
                match lv.cmp(&rv) {
                    Ordering::Equal => continue,
                    other => return other,
                }
            }
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return left.cmp(right),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service_in(dir: &Path) -> RunnerService {
        RunnerService {
            client: OnceLock::new(),
            download_client: OnceLock::new(),
            runners_dir: dir.to_path_buf(),
        }
    }

    #[test]
    fn the_provider_is_found_from_the_installed_runner() {
        let dir = tempfile::tempdir().unwrap();
        let wineland = dir.path().join("proton-wineland").join("wineland-1");
        fs::create_dir_all(&wineland).unwrap();
        fs::write(wineland.join("proton"), "").unwrap();
        // A directory without a `proton` script is not an installed runner.
        fs::create_dir_all(dir.path().join("dwproton").join("broken")).unwrap();
        let service = service_in(dir.path());

        assert_eq!(
            service.provider_for("wineland-1"),
            Some(RunnerProvider::Wineland)
        );
        assert_eq!(
            service.proton_path("wineland-1"),
            Some(wineland.join("proton"))
        );
        assert_eq!(service.provider_for("broken"), None);
        assert_eq!(service.provider_for("missing"), None);
    }

    fn release(provider: RunnerProvider, name: &str) -> Runner {
        Runner::new(
            provider,
            name.to_owned(),
            format!("{name}-x86_64.tar.xz"),
            format!("https://example.invalid/{name}.tar.xz"),
        )
    }

    fn install_fake(dir: &Path, provider: RunnerProvider, name: &str) {
        let root = dir.join(provider.directory_name()).join(name);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("proton"), "").unwrap();
    }

    #[test]
    fn only_a_newer_release_is_an_update() {
        let dw = RunnerProvider::DwProton;
        let latest = |name: &str| Some(release(dw, name));
        assert_eq!(
            newer_release("dwproton-11.15-1", latest("dwproton-11.16-1")).map(|r| r.name),
            Some("dwproton-11.16-1".to_owned())
        );
        // 11.9 -> 11.10 is newer even though "11.10" sorts before "11.9" as text.
        assert!(newer_release("dwproton-11.9-1", latest("dwproton-11.10-1")).is_some());
        assert!(newer_release(
            "GE-Proton10-9",
            Some(release(RunnerProvider::GeProton, "GE-Proton10-25"))
        )
        .is_some());
        // Already the newest, or the installed one is newer than what is published.
        assert!(newer_release("dwproton-11.16-1", latest("dwproton-11.16-1")).is_none());
        assert!(newer_release("dwproton-11.17-1", latest("dwproton-11.16-1")).is_none());
        // Offline: no newest release is known, so there is nothing to update to.
        assert!(newer_release("dwproton-11.15-1", None).is_none());
    }

    #[test]
    fn an_update_is_offered_for_installed_runners_only() {
        let dir = tempfile::tempdir().unwrap();
        install_fake(
            dir.path(),
            RunnerProvider::CachyOs,
            "proton-cachyos-10.0-20250101",
        );
        let service = service_in(dir.path());
        // Nothing was fetched in this process, so there is no newest release to offer.
        assert!(service
            .pending_update("proton-cachyos-10.0-20250101")
            .is_none());
        assert!(service.pending_update("not-installed").is_none());
    }

    #[test]
    fn updating_keeps_only_the_newest_runner_of_its_provider() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["dwproton-11.13-1", "dwproton-11.14-1", "dwproton-11.15-1"] {
            install_fake(dir.path(), RunnerProvider::DwProton, name);
        }
        install_fake(dir.path(), RunnerProvider::GeProton, "GE-Proton10-25");
        let service = service_in(dir.path());

        let mut removed = service
            .remove_other_versions(RunnerProvider::DwProton, "dwproton-11.15-1")
            .unwrap();
        removed.sort();
        assert_eq!(removed, ["dwproton-11.13-1", "dwproton-11.14-1"]);
        assert_eq!(
            service.installed_for(RunnerProvider::DwProton),
            ["dwproton-11.15-1"]
        );
        // The other providers are not touched: there is one runner per kind, not one overall.
        assert_eq!(
            service.installed_for(RunnerProvider::GeProton),
            ["GE-Proton10-25"]
        );
    }

    #[test]
    fn nothing_is_removed_unless_the_runner_to_keep_is_installed() {
        let dir = tempfile::tempdir().unwrap();
        install_fake(dir.path(), RunnerProvider::DwProton, "dwproton-11.15-1");
        // A directory without the `proton` script is not a usable runner.
        fs::create_dir_all(dir.path().join("dwproton").join("dwproton-11.16-1")).unwrap();
        let service = service_in(dir.path());

        for keep in ["dwproton-11.16-1", "missing", "../dwproton-11.15-1", ""] {
            assert!(
                service
                    .remove_other_versions(RunnerProvider::DwProton, keep)
                    .is_err(),
                "{keep:?}"
            );
        }
        assert!(service.is_installed(RunnerProvider::DwProton, "dwproton-11.15-1"));
    }

    #[test]
    fn an_update_to_an_installed_runner_only_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        install_fake(dir.path(), RunnerProvider::DwProton, "dwproton-11.15-1");
        install_fake(dir.path(), RunnerProvider::DwProton, "dwproton-11.16-1");
        let service = service_in(dir.path());
        let mut stages = Vec::new();

        // Already installed: nothing is downloaded (the URL is unreachable), the old one goes.
        service
            .update_runner(
                &release(RunnerProvider::DwProton, "dwproton-11.16-1"),
                &AtomicBool::new(false),
                |stage| stages.push(stage),
            )
            .unwrap();
        assert_eq!(stages, [RunnerStage::RemovingOld]);
        assert_eq!(
            service.installed_for(RunnerProvider::DwProton),
            ["dwproton-11.16-1"]
        );
    }

    #[test]
    fn a_cancelled_update_keeps_the_old_runner() {
        let dir = tempfile::tempdir().unwrap();
        install_fake(dir.path(), RunnerProvider::DwProton, "dwproton-11.15-1");
        let service = service_in(dir.path());
        let cancel = AtomicBool::new(true);

        let error = service
            .update_runner(
                &release(RunnerProvider::DwProton, "dwproton-11.16-1"),
                &cancel,
                |_| {},
            )
            .unwrap_err();
        assert!(is_cancelled(&error));
        assert_eq!(
            service.installed_for(RunnerProvider::DwProton),
            ["dwproton-11.15-1"]
        );
    }

    #[test]
    fn a_runner_name_cannot_climb_out_of_the_runners_directory() {
        let dir = tempfile::tempdir().unwrap();
        // A `proton` script outside the runners directory, reachable through `..`.
        fs::create_dir_all(dir.path().join("outside")).unwrap();
        fs::write(dir.path().join("outside").join("proton"), "").unwrap();
        let runners = dir.path().join("runners");
        fs::create_dir_all(runners.join("dwproton")).unwrap();
        let service = service_in(&runners);

        for name in ["../../outside", "..", "/etc", ""] {
            assert_eq!(service.provider_for(name), None, "{name:?}");
            assert_eq!(service.proton_path(name), None, "{name:?}");
            assert!(
                !service.is_installed(RunnerProvider::DwProton, name),
                "{name:?}"
            );
        }
    }
}
