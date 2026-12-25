//! User-agent strings and shared addresses for every HTTP client in the launcher.

pub fn user_agent() -> String {
    format!("Ichigo/{}", env!("CARGO_PKG_VERSION"))
}

pub const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Ichigo's game manifests (FragolaTeam/game-manifests), split over two branches. `main` holds the
/// game portal (`catalog.json`, `games/`, artwork); `manifests` holds only the generated
/// `<biz>.json` download manifests (same structure as TwintailTeam/game-manifests:
/// `latest_version`, `game_versions[]`, optional `extra.preload`).
const PORTAL_RAW: &str = "https://raw.githubusercontent.com/FragolaTeam/game-manifests/main";
const MANIFESTS_RAW: &str =
    "https://raw.githubusercontent.com/FragolaTeam/game-manifests/manifests";

/// URL of the manifest of `biz` (`hk4e_global`, `wuwa_global`, ...). The only place that builds it.
pub fn game_manifest_url(biz: &str) -> String {
    format!("{MANIFESTS_RAW}/{biz}.json")
}

/// URL of the game portal's index (`catalog.json`): the entry point from which the launcher finds
/// every game, image and option (see game-manifests' `docs/GAME_FORMAT.md`).
pub fn portal_catalog_url() -> String {
    format!("{PORTAL_RAW}/catalog.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portal_comes_from_main_and_the_manifests_from_their_branch() {
        assert_eq!(
            portal_catalog_url(),
            "https://raw.githubusercontent.com/FragolaTeam/game-manifests/main/catalog.json"
        );
        assert_eq!(
            game_manifest_url("hyg_global"),
            "https://raw.githubusercontent.com/FragolaTeam/game-manifests/manifests/hyg_global.json"
        );
    }
}
