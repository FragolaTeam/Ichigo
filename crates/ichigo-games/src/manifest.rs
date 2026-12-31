//! The download manifests (`<biz>.json`, the big generated ones) as the launcher reads them.
//!
//! Several parts of the launcher need the same manifest: the artwork of a game's page, the
//! update and pre-download checks, an install. Each of them used to download it again. Now they
//! share one copy on disk, asked about with `ETag` and at most once per [`PASSIVE_TTL`] by
//! background checks, and always revalidated (one conditional request) when the person starts an
//! install, an update or a repair. A GitHub Actions workflow rewrites the manifests every three hours, so
//! half an hour never hides a change for long.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use ichigo_core::net_policy::Want;
use serde_json::Value;

use crate::http_cache::{self, Kind, Source, Spec};

/// How long a background check (artwork, "is there an update", "is there a pre-download") trusts
/// the copy it holds.
pub const PASSIVE_TTL: Duration = Duration::from_secs(30 * 60);
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);

/// Who is asking, and so how fresh the manifest must be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// A check the person did not ask for: a recent copy is enough, and an older one is better
    /// than nothing when the network fails.
    Passive,
    /// The person pressed install, update or repair: the plan is built from what the server says
    /// now (a `304` when nothing changed), never from a copy it could not confirm.
    Revalidate,
}

/// A `biz` becomes part of a file name: only the words of the portal's own ids.
fn is_biz(biz: &str) -> bool {
    !biz.is_empty()
        && biz
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

pub fn cache_path(biz: &str) -> PathBuf {
    ichigo_core::settings::data_dir()
        .join("portal")
        .join("manifests")
        .join(format!("{biz}.json"))
}

/// The parsed manifest of `biz` (`<name>_global`, ...), from the shared copy when it is current.
pub fn game_manifest(biz: &str, freshness: Freshness) -> Result<Value> {
    if !is_biz(biz) {
        bail!("`{biz}` is not a manifest name");
    }
    let url = ichigo_core::http::game_manifest_url(biz);
    let path = cache_path(biz);
    let validate = |bytes: &[u8]| {
        serde_json::from_slice::<Value>(bytes)
            .map(|_| ())
            .map_err(|error| error.to_string())
    };
    let source = http_cache::fetch(&Spec {
        url: &url,
        path: &path,
        want: Want::Within(match freshness {
            Freshness::Passive => PASSIVE_TTL,
            Freshness::Revalidate => Duration::ZERO,
        }),
        kind: Kind::Text,
        max_bytes: MAX_BYTES,
        timeout: TIMEOUT,
        validate: Some(&validate),
    })
    .map_err(|error| anyhow!("{error}"))
    .with_context(|| format!("fetching the {biz} manifest from {url}"))?;
    if let (Source::Kept(reason), Freshness::Revalidate) = (&source, freshness) {
        bail!("the {biz} manifest could not be confirmed ({reason})");
    }
    let bytes = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    serde_json::from_slice(&bytes).with_context(|| format!("parsing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_manifest_names_become_file_names() {
        assert!(is_biz("hk4e_global"));
        assert!(is_biz("wuwa_global"));
        for bad in ["", "../x", "a/b", "HK4E", "a b", "a.json"] {
            assert!(!is_biz(bad), "{bad}");
        }
        assert!(game_manifest("../../etc/passwd", Freshness::Passive).is_err());
    }
}
