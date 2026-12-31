//! Plans built from the game's download manifest (FragolaTeam/game-manifests). Everything here
//! is pure: no network.

use anyhow::{anyhow, bail, Result};
use serde_json::Value;

use super::{is_https, str_at, voice_label};
use super::{Backend, DownloadJob, DownloadProtocol, InstallPlan};

/// How the download manifest delivers a game (`metadata.download_mode` of its latest version).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Delivery {
    /// Chunk manifests (`game.full`), with LDiff patches in `game.diff`.
    Chunked,
    /// A file index (`index_file` + `res_list_url`).
    Indexed,
}

pub(super) fn delivery(manifest_repo: &Value) -> Result<Delivery> {
    let mode = str_at(latest_entry(manifest_repo)?, &["metadata", "download_mode"])
        .ok_or_else(|| anyhow!("the download manifest has no download_mode"))?;
    match mode {
        "DOWNLOAD_MODE_CHUNK" => Ok(Delivery::Chunked),
        "DOWNLOAD_MODE_RAW" => Ok(Delivery::Indexed),
        other => bail!("this launcher cannot download `{other}`; update it"),
    }
}

/// The version entry of `latest_version` (the last one when the manifest does not list it).
fn latest_entry(manifest_repo: &Value) -> Result<&Value> {
    let latest = str_at(manifest_repo, &["latest_version"])
        .ok_or_else(|| anyhow!("the download manifest has no latest_version"))?;
    let versions = manifest_repo["game_versions"]
        .as_array()
        .ok_or_else(|| anyhow!("the download manifest has no game_versions"))?;
    versions
        .iter()
        .find(|entry| str_at(entry, &["metadata", "version"]) == Some(latest))
        .or_else(|| versions.last())
        .ok_or_else(|| anyhow!("the download manifest has no versions"))
}

/// Full plan from the download manifest alone, for games without a live catalogue.
pub(super) fn full_plan(manifest_repo: &Value, voices: &[String]) -> Result<InstallPlan> {
    match delivery(manifest_repo)? {
        Delivery::Indexed => indexed_plan(manifest_repo),
        Delivery::Chunked => chunked_plan(manifest_repo, voices),
    }
}

/// The first region's game package plus the selected voice packs. A manifest with several
/// packages per region does not say which one is the game: that needs a live catalogue, and
/// guessing could install half a game.
fn chunked_plan(manifest_repo: &Value, voices: &[String]) -> Result<InstallPlan> {
    let entry = latest_entry(manifest_repo)?;
    let version = str_at(entry, &["metadata", "version"])
        .unwrap_or("unknown")
        .to_owned();
    let full = entry["game"]["full"]
        .as_array()
        .ok_or_else(|| anyhow!("the download manifest has no full game package"))?;
    let region = full.first().and_then(|item| str_at(item, &["region_code"]));
    let packages: Vec<&Value> = full
        .iter()
        .filter(|item| str_at(item, &["region_code"]) == region)
        .collect();
    let [package] = packages.as_slice() else {
        bail!(
            "the download manifest publishes {} game packages; the game needs `source.live`",
            packages.len()
        );
    };
    let mut jobs = vec![repository_job(
        package,
        "game data",
        DownloadProtocol::Full,
        None,
    )?];
    jobs.extend(voice_jobs(entry.get("audio"), voices, None)?);
    Ok(InstallPlan {
        backend: Backend::Chunked,
        version,
        jobs,
    })
}

/// Full plan of a file-index game: the latest version entry names its index and its base URL.
fn indexed_plan(manifest_repo: &Value) -> Result<InstallPlan> {
    let latest = str_at(manifest_repo, &["latest_version"])
        .ok_or_else(|| anyhow!("download manifest has no latest_version"))?;
    let versions = manifest_repo["game_versions"]
        .as_array()
        .ok_or_else(|| anyhow!("download manifest has no game_versions"))?;
    let version_entry = versions
        .iter()
        .find(|entry| str_at(entry, &["metadata", "version"]) == Some(latest))
        .or_else(|| versions.last())
        .ok_or_else(|| anyhow!("download manifest has no versions"))?;

    let metadata = &version_entry["metadata"];
    let version = str_at(metadata, &["version"]).unwrap_or(latest).to_owned();
    let manifest = str_at(metadata, &["index_file"])
        .ok_or_else(|| anyhow!("download manifest has no index_file"))?
        .to_owned();
    let base_url = str_at(metadata, &["res_list_url"])
        .ok_or_else(|| anyhow!("download manifest has no res_list_url"))?
        .trim_end_matches('/')
        .to_owned();

    if !is_https(&manifest) || !is_https(&base_url) {
        anyhow::bail!("the download manifest points to a non-HTTPS download location");
    }

    Ok(InstallPlan {
        backend: Backend::Indexed,
        version,
        jobs: vec![DownloadJob {
            label: "game data".into(),
            manifest,
            base_url,
            protocol: DownloadProtocol::Full,
            from_version: None,
        }],
    })
}

/// Live update of a chunk game through the LDiff published for the installed version. `None` when
/// there is none, so the caller takes the full route. `extra.preload` is never used here: only
/// `game_versions` / `latest_version` is safe to apply to live files.
pub(super) fn update_plan_from_manifest(
    root: &Value,
    biz: &str,
    installed_version: &str,
    voices: &[String],
) -> Result<Option<InstallPlan>> {
    let Some(latest) = str_at(root, &["latest_version"]) else {
        return Ok(None);
    };
    let Some(version_entry) = root
        .get("game_versions")
        .and_then(Value::as_array)
        .and_then(|versions| {
            versions
                .iter()
                .find(|entry| str_at(entry, &["metadata", "version"]) == Some(latest))
        })
    else {
        return Ok(None);
    };
    let Some(game_diff) = version_entry
        .get("game")
        .and_then(|game| game.get("diff"))
        .and_then(Value::as_array)
        .and_then(|diffs| {
            diffs
                .iter()
                .find(|item| str_at(item, &["original_version"]) == Some(installed_version))
        })
    else {
        return Ok(None);
    };

    tracing::info!("[sources] selected live {biz} LDiff update {latest} from {installed_version}");
    let mut jobs = vec![repository_job(
        game_diff,
        "game data",
        DownloadProtocol::Delta,
        Some(installed_version),
    )?];

    // The voice packs already installed, never switched during an update. Each one is patched with
    // its LDiff when the manifest publishes one for the installed version, and otherwise falls back
    // to its full chunk manifest, which reuses whatever chunks the files on disk already provide.
    jobs.extend(voice_jobs(
        version_entry.get("audio"),
        voices,
        Some(installed_version),
    )?);

    Ok(Some(InstallPlan {
        backend: Backend::Chunked,
        version: latest.to_owned(),
        jobs,
    }))
}

/// `extra.preload` is optional: a manifest with no preload carries no `extra`, `"preload": null`
/// or `"preload": {}` (some publish `{}` while nothing is pre-downloadable).
fn is_blank(value: &Value) -> bool {
    value.is_null() || value.as_object().is_some_and(|object| object.is_empty())
}

/// The pre-download published under `extra.preload`. Its game package must be the `diff` entry of
/// the installed version: a pre-download has no full-download fallback, otherwise it would turn
/// into a scan of the whole game.
///
/// `Ok(None)` means "this manifest publishes no preload"; a preload that is present but
/// incomplete or without a diff for the installed version is an error, so the caller never falls
/// back to the live catalogue, whose build is the full game.
pub(super) fn preload_plan_from_manifest(
    root: &Value,
    biz: &str,
    installed_version: Option<&str>,
    voices: &[String],
) -> Result<Option<InstallPlan>> {
    let Some(preload) = root
        .get("extra")
        .and_then(|extra| extra.get("preload"))
        .filter(|preload| !is_blank(preload))
    else {
        return Ok(None);
    };
    let version = str_at(preload, &["metadata", "version"])
        .unwrap_or("unknown")
        .to_owned();
    // The manifest keeps listing a preload after it has been applied (or released). A game that
    // already runs that version has nothing left to pre-download.
    if installed_version == Some(version.as_str()) {
        return Ok(None);
    }
    let game_diffs = preload
        .get("game")
        .and_then(|v| v.get("diff"))
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow!("preload metadata for {biz} has no game diff list"))?;
    let selected = if let Some(installed) = installed_version {
        game_diffs
            .iter()
            .find(|item| str_at(item, &["original_version"]) == Some(installed))
    } else {
        game_diffs.first()
    };
    let Some(game) = selected else {
        bail!(
            "no preload diff for {biz} matches installed version {:?}",
            installed_version
        );
    };
    tracing::info!(
        "[sources] selected {biz} preload {version} from installed version {}",
        str_at(game, &["original_version"]).unwrap_or("unknown")
    );

    let from_version = str_at(game, &["original_version"])
        .ok_or_else(|| anyhow!("selected preload diff has no original_version"))?;
    let mut jobs = vec![repository_job(
        game,
        "game data",
        DownloadProtocol::Delta,
        Some(from_version),
    )?];
    // Voice packs follow the same rule as the game: LDiff for the installed version when published,
    // the preload's full chunk manifest otherwise.
    jobs.extend(voice_jobs(preload.get("audio"), voices, installed_version)?);
    Ok(Some(InstallPlan {
        backend: Backend::Chunked,
        version,
        jobs,
    }))
}

/// Whether a manifest entry is for voice language `code`. Manifests spell languages `en-us` or
/// `en_us` (as the `diff_list_url` keys do).
fn is_language(item: &Value, code: &str) -> bool {
    ["language", "matching_field"]
        .iter()
        .filter_map(|key| str_at(item, &[*key]))
        .any(|language| language.replace('_', "-").eq_ignore_ascii_case(code))
}

/// One job per selected voice language, in the order of the selection. `audio` is the manifest's
/// `audio` object. A language with an `audio.diff` entry for `installed_version` is patched with
/// LDiff (HDiffPatch through ichigo-patcher); otherwise it uses its `audio.full` chunk manifest, which
/// only fetches the chunks that are missing. A selected language the manifest publishes in neither
/// list is skipped with a warning; an empty selection yields no voice jobs at all (the game then
/// downloads its own default voice-over the first time it starts).
pub(super) fn voice_jobs(
    audio: Option<&Value>,
    voices: &[String],
    installed_version: Option<&str>,
) -> Result<Vec<DownloadJob>> {
    let list = |name: &str| {
        audio
            .and_then(|audio| audio.get(name))
            .and_then(Value::as_array)
    };
    let mut jobs = Vec::new();
    for code in voices {
        if let Some(installed) = installed_version {
            let diff = list("diff").and_then(|items| {
                items.iter().find(|item| {
                    is_language(item, code)
                        && str_at(item, &["original_version"]) == Some(installed)
                })
            });
            if let Some(item) = diff {
                match repository_job(
                    item,
                    &voice_label(code),
                    DownloadProtocol::Delta,
                    Some(installed),
                ) {
                    Ok(job) => {
                        tracing::info!("[sources] {code} voice pack: LDiff from {installed}");
                        jobs.push(job);
                        continue;
                    }
                    Err(error) => tracing::warn!(
                        "[sources] unusable {code} voice LDiff ({error:#}); using the full manifest"
                    ),
                }
            }
        }
        let full = list("full").and_then(|items| items.iter().find(|item| is_language(item, code)));
        match full {
            Some(item) => {
                tracing::info!("[sources] {code} voice pack: full chunk manifest (chunk reuse)");
                jobs.push(repository_job(
                    item,
                    &voice_label(code),
                    DownloadProtocol::Full,
                    None,
                )?)
            }
            None => {
                tracing::warn!("[sources] the manifest publishes no {code} voice pack; skipping it")
            }
        }
    }
    Ok(jobs)
}

fn repository_job(
    item: &Value,
    label: &str,
    protocol: super::DownloadProtocol,
    from_version: Option<&str>,
) -> Result<DownloadJob> {
    let manifest = str_at(item, &["file_url"])
        .ok_or_else(|| anyhow!("preload manifest entry is missing file_url"))?;
    let base_url = str_at(item, &["file_path"])
        .ok_or_else(|| anyhow!("preload manifest entry is missing file_path"))?;
    if !is_https(manifest) || !is_https(base_url) {
        bail!("preload manifest entry contains a non-HTTPS URL");
    }
    Ok(DownloadJob {
        label: label.to_owned(),
        manifest: manifest.to_owned(),
        base_url: base_url.trim_end_matches('/').to_owned(),
        protocol,
        from_version: from_version.map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english() -> Vec<String> {
        vec!["en-us".to_owned()]
    }

    fn codes(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|code| (*code).to_owned()).collect()
    }

    #[test]
    fn repository_preload_game_job_uses_ldiff_and_installed_version() {
        let item = serde_json::json!({
            "file_url": "https://cdn.example/manifest",
            "file_path": "https://cdn.example/diffs/10016",
            "original_version": "7.1.0"
        });
        let job =
            repository_job(&item, "game data", DownloadProtocol::Delta, Some("7.1.0")).unwrap();
        assert_eq!(job.protocol, DownloadProtocol::Delta);
        assert_eq!(job.from_version.as_deref(), Some("7.1.0"));
        assert_eq!(job.base_url, "https://cdn.example/diffs/10016");
    }

    // Same shape as FragolaTeam/game-manifests (and TwintailTeam/game-manifests).
    fn diff_entry(original: &str) -> serde_json::Value {
        serde_json::json!({
            "file_url": format!("https://cdn.example/manifests/{original}"),
            "file_path": format!("https://cdn.example/diffs/{original}/"),
            "original_version": original,
        })
    }

    fn manifest(
        latest: &str,
        diffs: &[&str],
        extra: Option<serde_json::Value>,
    ) -> serde_json::Value {
        let mut root = serde_json::json!({
            "biz": "hk4e_global",
            "latest_version": latest,
            "game_versions": [{
                "metadata": { "version": latest, "download_mode": "DOWNLOAD_MODE_CHUNK" },
                "game": {
                    "full": [],
                    "diff": diffs.iter().map(|v| diff_entry(v)).collect::<Vec<_>>(),
                },
                "audio": {
                    "full": [
                        { "language": "zh-cn", "file_url": "https://cdn.example/a/zh", "file_path": "https://cdn.example/a/zh/" },
                        { "language": "en-us", "file_url": "https://cdn.example/a/en", "file_path": "https://cdn.example/a/en/" },
                    ],
                    "diff": [],
                },
            }],
        });
        if let Some(extra) = extra {
            root["extra"] = extra;
        }
        root
    }

    fn preload(version: &str, diffs: &[&str]) -> serde_json::Value {
        serde_json::json!({ "preload": {
            "metadata": { "version": version },
            "game": { "full": [], "diff": diffs.iter().map(|v| diff_entry(v)).collect::<Vec<_>>() },
            "audio": {
                "full": [{ "language": "en-us", "file_url": "https://cdn.example/p/en", "file_path": "https://cdn.example/p/en/" }],
                "diff": [],
            },
        }})
    }

    #[test]
    fn live_update_uses_the_diff_matching_the_installed_version() {
        let root = manifest("7.1.0", &["7.0.0", "6.7.0"], None);
        let plan = update_plan_from_manifest(&root, "hk4e_global", "6.7.0", &english())
            .unwrap()
            .unwrap();
        assert_eq!(plan.version, "7.1.0");
        assert_eq!(plan.jobs[0].protocol, DownloadProtocol::Delta);
        assert_eq!(plan.jobs[0].from_version.as_deref(), Some("6.7.0"));
        // The English voice pack is a full chunk job, never a diff.
        assert_eq!(plan.jobs[1].label, "en-us voice pack");
        assert_eq!(plan.jobs[1].protocol, DownloadProtocol::Full);
    }

    #[test]
    fn live_update_without_a_matching_diff_falls_back_to_the_caller() {
        // Honkai Impact 3rd publishes no LDiff at all; older installs have no entry either.
        assert!(update_plan_from_manifest(
            &manifest("9.1.0", &[], None),
            "bh3_global",
            "9.0.0",
            &english()
        )
        .unwrap()
        .is_none());
        assert!(update_plan_from_manifest(
            &manifest("7.1.0", &["7.0.0"], None),
            "hk4e_global",
            "5.0.0",
            &english()
        )
        .unwrap()
        .is_none());
    }

    #[test]
    fn manifest_without_preload_means_no_repository_preload() {
        // Manifests of games with nothing to pre-download carry no `extra`, or an empty preload.
        for extra in [
            None,
            Some(serde_json::json!({})),
            Some(serde_json::json!({ "preload": null })),
            // HSR, ZZZ and HI3 publish an empty object while nothing can be pre-downloaded.
            Some(serde_json::json!({ "preload": {} })),
        ] {
            let root = manifest("4.6.0", &["4.5.0"], extra);
            assert!(
                preload_plan_from_manifest(&root, "hkrpg_global", Some("4.6.0"), &english())
                    .unwrap()
                    .is_none()
            );
        }
    }

    #[test]
    fn preload_selects_the_diff_for_the_installed_version() {
        let root = manifest(
            "7.1.0",
            &["7.0.0"],
            Some(preload("7.2.0", &["7.1.0", "7.0.0"])),
        );
        let plan = preload_plan_from_manifest(&root, "hk4e_global", Some("7.0.0"), &english())
            .unwrap()
            .unwrap();
        assert_eq!(plan.version, "7.2.0");
        assert_eq!(plan.jobs[0].protocol, DownloadProtocol::Delta);
        assert_eq!(plan.jobs[0].from_version.as_deref(), Some("7.0.0"));
        assert_eq!(plan.jobs[1].label, "en-us voice pack");
    }

    #[test]
    fn an_already_installed_preload_version_is_no_preload() {
        // After the preload is applied the manifest may keep listing it: nothing is left to do,
        // and that must not be an error either (the UI would keep probing it).
        let root = manifest("7.1.0", &[], Some(preload("7.2.0", &["7.1.0"])));
        assert!(
            preload_plan_from_manifest(&root, "hk4e_global", Some("7.2.0"), &english())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn preload_never_degrades_to_a_full_download() {
        let root = manifest("7.1.0", &[], Some(preload("7.2.0", &["7.1.0"])));
        // No diff for 5.0.0: an error, so the caller does not fall back to getBuild.
        assert!(
            preload_plan_from_manifest(&root, "hk4e_global", Some("5.0.0"), &english()).is_err()
        );
        // Present but incomplete preload (no game diff list) is also an error, not "none".
        let broken = manifest(
            "7.1.0",
            &[],
            Some(serde_json::json!({ "preload": { "metadata": { "version": "7.2.0" } } })),
        );
        assert!(
            preload_plan_from_manifest(&broken, "hk4e_global", Some("7.1.0"), &english()).is_err()
        );
    }

    #[test]
    fn live_update_downloads_every_selected_voice_pack_in_selection_order() {
        let root = manifest("7.1.0", &["7.0.0"], None);
        let plan =
            update_plan_from_manifest(&root, "hk4e_global", "7.0.0", &codes(&["zh-cn", "en-us"]))
                .unwrap()
                .unwrap();
        let labels: Vec<_> = plan.jobs.iter().map(|job| job.label.as_str()).collect();
        assert_eq!(
            labels,
            ["game data", "zh-cn voice pack", "en-us voice pack"]
        );
        assert!(plan.jobs[1..]
            .iter()
            .all(|job| job.protocol == DownloadProtocol::Full));
        assert_eq!(plan.jobs[1].manifest, "https://cdn.example/a/zh");
    }

    #[test]
    fn an_empty_selection_adds_no_voice_pack_so_the_game_picks_its_own() {
        let root = manifest("7.1.0", &["7.0.0"], Some(preload("7.2.0", &["7.0.0"])));
        let update = update_plan_from_manifest(&root, "hk4e_global", "7.0.0", &[])
            .unwrap()
            .unwrap();
        assert_eq!(update.jobs.len(), 1);
        assert_eq!(update.jobs[0].label, "game data");
        let preloaded = preload_plan_from_manifest(&root, "hk4e_global", Some("7.0.0"), &[])
            .unwrap()
            .unwrap();
        assert_eq!(preloaded.jobs.len(), 1);
    }

    #[test]
    fn a_selected_voice_pack_the_manifest_does_not_publish_is_skipped() {
        let root = manifest("7.1.0", &["7.0.0"], None);
        let plan =
            update_plan_from_manifest(&root, "hk4e_global", "7.0.0", &codes(&["ko-kr", "en-us"]))
                .unwrap()
                .unwrap();
        let labels: Vec<_> = plan.jobs.iter().map(|job| job.label.as_str()).collect();
        assert_eq!(labels, ["game data", "en-us voice pack"]);
    }

    fn with_audio_diff(mut root: serde_json::Value, items: serde_json::Value) -> serde_json::Value {
        root["game_versions"][0]["audio"]["diff"] = items;
        root
    }

    fn audio_diff(language: &str, original: &str) -> serde_json::Value {
        serde_json::json!({
            "language": language,
            "original_version": original,
            "file_url": format!("https://cdn.example/ad/{language}/{original}"),
            "file_path": format!("https://cdn.example/ad/{language}/{original}/"),
        })
    }

    #[test]
    fn installed_voice_packs_are_patched_with_ldiff_when_published() {
        let root = with_audio_diff(
            manifest("7.1.0", &["7.0.0"], None),
            serde_json::json!([audio_diff("zh-cn", "7.0.0"), audio_diff("en_us", "7.0.0")]),
        );
        let plan =
            update_plan_from_manifest(&root, "hk4e_global", "7.0.0", &codes(&["zh-cn", "en-us"]))
                .unwrap()
                .unwrap();
        assert_eq!(plan.jobs.len(), 3);
        for job in &plan.jobs {
            assert_eq!(job.protocol, DownloadProtocol::Delta);
            assert_eq!(job.from_version.as_deref(), Some("7.0.0"));
        }
        assert_eq!(plan.jobs[1].label, "zh-cn voice pack");
        assert_eq!(plan.jobs[1].manifest, "https://cdn.example/ad/zh-cn/7.0.0");
        assert_eq!(plan.jobs[2].manifest, "https://cdn.example/ad/en_us/7.0.0");
    }

    #[test]
    fn a_voice_pack_without_a_diff_for_the_installed_version_uses_the_full_manifest() {
        // Only zh-cn has a diff, and only from another version: both end up as full chunk jobs.
        let root = with_audio_diff(
            manifest("7.1.0", &["7.0.0"], None),
            serde_json::json!([audio_diff("zh-cn", "6.0.0")]),
        );
        let plan =
            update_plan_from_manifest(&root, "hk4e_global", "7.0.0", &codes(&["zh-cn", "en-us"]))
                .unwrap()
                .unwrap();
        for job in &plan.jobs[1..] {
            assert_eq!(job.protocol, DownloadProtocol::Full);
        }
        assert_eq!(plan.jobs[1].manifest, "https://cdn.example/a/zh");
    }

    #[test]
    fn preload_patches_installed_voice_packs_too() {
        let mut preloaded = preload("7.2.0", &["7.0.0"]);
        preloaded["preload"]["audio"]["diff"] = serde_json::json!([audio_diff("en-us", "7.0.0")]);
        let root = manifest("7.1.0", &["7.0.0"], Some(preloaded));
        let plan = preload_plan_from_manifest(&root, "hk4e_global", Some("7.0.0"), &english())
            .unwrap()
            .unwrap();
        assert_eq!(plan.jobs[1].protocol, DownloadProtocol::Delta);
        assert_eq!(plan.jobs[1].from_version.as_deref(), Some("7.0.0"));
    }

    #[test]
    fn the_download_mode_picks_the_delivery() {
        let mut root = manifest("7.1.0", &[], None);
        assert_eq!(delivery(&root).unwrap(), Delivery::Chunked);
        root["game_versions"][0]["metadata"]["download_mode"] = "DOWNLOAD_MODE_RAW".into();
        assert_eq!(delivery(&root).unwrap(), Delivery::Indexed);
        root["game_versions"][0]["metadata"]["download_mode"] = "DOWNLOAD_MODE_NEW".into();
        assert!(delivery(&root).is_err());
    }

    #[test]
    fn a_file_index_game_is_planned_from_its_manifest() {
        let root = serde_json::json!({
            "latest_version": "1.0",
            "game_versions": [{ "metadata": {
                "version": "1.0",
                "download_mode": "DOWNLOAD_MODE_RAW",
                "index_file": "https://cdn.example/index.json",
                "res_list_url": "https://cdn.example/files/",
            }}],
        });
        let plan = full_plan(&root, &[]).unwrap();
        assert_eq!(plan.backend, Backend::Indexed);
        assert_eq!(plan.jobs[0].base_url, "https://cdn.example/files");
    }

    #[test]
    fn a_chunk_game_without_a_live_catalogue_needs_one_package_per_region() {
        let package = |region: &str| {
            serde_json::json!({
                "file_url": format!("https://cdn.example/{region}/m"),
                "file_path": format!("https://cdn.example/{region}/c/"),
                "region_code": region,
            })
        };
        let mut root = manifest("7.1.0", &[], None);
        root["game_versions"][0]["game"]["full"] = serde_json::json!([package("a"), package("b")]);
        let plan = full_plan(&root, &english()).unwrap();
        let urls: Vec<_> = plan.jobs.iter().map(|job| job.manifest.as_str()).collect();
        assert_eq!(
            urls,
            ["https://cdn.example/a/m", "https://cdn.example/a/en"]
        );

        root["game_versions"][0]["game"]["full"] = serde_json::json!([package("a"), package("a")]);
        assert!(full_plan(&root, &[]).is_err());
    }
}
