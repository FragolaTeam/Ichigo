//! Live catalogue, protocol `branch-build`: a branch listing names the live version of a game, and
//! a build listing returns that branch's chunk manifests. Which games have one, and where it
//! answers, comes from `source.live` of the game manifest.

use anyhow::{anyhow, bail, Result};
use reqwest::blocking::Client;
use serde_json::Value;

use ichigo_games::portal::LiveCatalog;

use super::{encode_component, get_json, is_https, str_at, voice_label};
use super::{Backend, DownloadJob, DownloadProtocol, InstallPlan};

pub(super) fn resolve(
    client: &Client,
    live: &LiveCatalog,
    biz: &str,
    voices: &[String],
) -> Result<InstallPlan> {
    let entry = find_branch(client, live, biz)?;
    let main = &entry["main"];
    let package_id =
        str_at(main, &["package_id"]).ok_or_else(|| anyhow!("branch has no package_id"))?;
    let branch = str_at(main, &["branch"]).unwrap_or("main");
    let version = str_at(main, &["tag"]).unwrap_or("unknown").to_owned();
    let build = fetch_build(client, live, main, package_id, branch)?;
    let manifests = build["data"]["manifests"]
        .as_array()
        .ok_or_else(|| anyhow!("the live build has no manifests"))?;
    let jobs = jobs_from_manifests(manifests, true, voices)?;
    if jobs.is_empty() {
        bail!("the live build did not contain a game package");
    }
    Ok(InstallPlan {
        backend: Backend::Chunked,
        version,
        jobs,
    })
}

/// What the branch listing alone says about a game (a single request).
#[derive(Debug, PartialEq, Eq)]
pub(super) struct BranchHint {
    pub main_version: String,
}

pub(super) fn branch_hint(client: &Client, live: &LiveCatalog, biz: &str) -> Result<BranchHint> {
    Ok(hint_from_entry(&find_branch(client, live, biz)?))
}

fn hint_from_entry(entry: &Value) -> BranchHint {
    BranchHint {
        main_version: str_at(&entry["main"], &["tag"])
            .unwrap_or("unknown")
            .to_owned(),
    }
}

fn find_branch(client: &Client, live: &LiveCatalog, biz: &str) -> Result<Value> {
    let branches = get_json(client, &live.branches_url)?;
    branches["data"]["game_branches"]
        .as_array()
        .and_then(|list| list.iter().find(|b| branch_matches(b, &live.game_id, biz)))
        .cloned()
        .ok_or_else(|| anyhow!("the publisher did not return a branch for {biz}"))
}

fn branch_matches(branch: &Value, game_id: &str, biz: &str) -> bool {
    str_at(branch, &["game", "biz"]) == Some(biz)
        || str_at(branch, &["game", "id"]) == Some(game_id)
}

/// Query the build of the live (`main`) branch.
fn fetch_build(
    client: &Client,
    live: &LiveCatalog,
    main: &Value,
    package_id: &str,
    branch: &str,
) -> Result<Value> {
    let password = str_at(main, &["password"]).unwrap_or_default();
    let mut url = format!(
        "{}?branch={}&package_id={}&password={}",
        live.build_url,
        encode_component(branch),
        encode_component(package_id),
        encode_component(password)
    );
    if let Some(plat_app) = str_at(main, &["plat_app"]).filter(|v| !v.is_empty()) {
        url.push_str("&plat_app=");
        url.push_str(&encode_component(plat_app));
    }
    get_json(client, &url)
}

/// Turn the manifest list of a live build into download jobs (game data first).
/// `strict` reports malformed wanted entries as errors; otherwise they are skipped. Besides the game
/// data, only the voice packs listed in `voices` are kept.
fn jobs_from_manifests(
    manifests: &[Value],
    strict: bool,
    voices: &[String],
) -> Result<Vec<DownloadJob>> {
    let mut jobs = Vec::new();
    for item in manifests {
        let field = str_at(item, &["matching_field"])
            .or_else(|| str_at(item, &["category_name"]))
            .unwrap_or_default();
        if field != "game" && !voices.iter().any(|code| code == field) {
            continue;
        }
        let parts = (
            str_at(item, &["manifest", "id"]),
            str_at(item, &["manifest_download", "url_prefix"]),
            str_at(item, &["chunk_download", "url_prefix"]),
        );
        let (Some(id), Some(manifest_prefix), Some(chunk_prefix)) = parts else {
            if strict {
                bail!("manifest entry for {field} is missing its id or download prefixes");
            }
            continue;
        };
        if !is_https(manifest_prefix) || !is_https(chunk_prefix) {
            if strict {
                bail!("manifest entry for {field} points to a non-HTTPS download location");
            }
            continue;
        }
        jobs.push(DownloadJob {
            label: if field == "game" {
                "game data".into()
            } else {
                voice_label(field)
            },
            manifest: format!("{}/{id}", manifest_prefix.trim_end_matches('/')),
            base_url: chunk_prefix.trim_end_matches('/').to_owned(),
            protocol: DownloadProtocol::Full,
            from_version: None,
        });
    }
    // Game data first, then the voice packs in the order they were selected.
    let rank = |job: &DownloadJob| {
        voices
            .iter()
            .position(|code| voice_label(code) == job.label)
            .map_or(0, |index| index + 1)
    };
    jobs.sort_by_key(rank);
    Ok(jobs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|code| (*code).to_owned()).collect()
    }

    fn build_entry(field: &str) -> serde_json::Value {
        serde_json::json!({
            "matching_field": field,
            "manifest": { "id": format!("m-{field}") },
            "manifest_download": { "url_prefix": "https://cdn.example/manifest" },
            "chunk_download": { "url_prefix": "https://cdn.example/chunks" },
        })
    }

    #[test]
    fn fresh_install_keeps_the_game_and_only_the_selected_voice_packs() {
        let manifests: Vec<_> = ["en-us", "game", "ja-jp", "ko-kr", "zh-cn"]
            .into_iter()
            .map(build_entry)
            .collect();
        let jobs = jobs_from_manifests(&manifests, true, &codes(&["ko-kr", "en-us"])).unwrap();
        let labels: Vec<_> = jobs.iter().map(|job| job.label.as_str()).collect();
        assert_eq!(
            labels,
            ["game data", "ko-kr voice pack", "en-us voice pack"]
        );

        let only_game = jobs_from_manifests(&manifests, true, &[]).unwrap();
        assert_eq!(only_game.len(), 1);
        assert_eq!(only_game[0].label, "game data");
    }
}
