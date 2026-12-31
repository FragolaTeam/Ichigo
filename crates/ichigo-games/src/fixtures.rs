//! A registry for tests, built from copies of the portal's real files (`fixtures/`, taken from
//! FragolaTeam/game-manifests). Compiled for this crate's tests and, through the
//! `test-fixtures` feature, for the tests of crates that need games to exist. Never part of a
//! release build.
//!
//! The copies are refreshed by running `build-aux/sync-fixtures.sh <path to game-manifests>`.

use std::sync::Once;

use crate::portal_source::{assemble, RawPortal};
use crate::{catalog, portal};

const INDEX: &str = include_str!("../fixtures/catalog.json");

macro_rules! game {
    ($id:literal) => {
        (
            $id,
            include_str!(concat!("../fixtures/games/", $id, ".json")),
        )
    };
}

const GAMES: &[(&str, &str)] = &[
    game!("genshin-impact"),
    game!("honkai-star-rail"),
    game!("zenless-zone-zero"),
    game!("honkai-impact-3rd"),
    game!("wuthering-waves"),
    game!("petit-planet"),
    game!("silver-palace"),
];

/// The portal's files as the launcher would have fetched them.
pub fn raw() -> RawPortal {
    RawPortal {
        index: INDEX.to_owned(),
        tags: Some(include_str!("../fixtures/tags.json").to_owned()),
        audio_languages: Some(include_str!("../fixtures/audio_languages.json").to_owned()),
        common_settings: Some(include_str!("../fixtures/common_settings.json").to_owned()),
        games: GAMES
            .iter()
            .map(|(id, text)| ((*id).to_owned(), Ok((*text).to_owned())))
            .collect(),
    }
}

/// Installs the fixture registry (once per process; later calls do nothing).
pub fn install() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        catalog::set_language("en");
        let snapshot = assemble(&raw()).expect("the fixture portal assembles");
        assert!(
            snapshot.skipped.is_empty(),
            "fixtures must be valid: {:?}",
            snapshot.skipped
        );
        catalog::install(snapshot);
        // Keep the parser's view of the index honest: every fixture game is listed.
        let index = portal::parse_index(INDEX).expect("fixture index");
        assert_eq!(index.games.len(), GAMES.len());
    });
}
