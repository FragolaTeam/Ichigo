//! Game registry and per-game library data (settings, library membership, launch options).
//!
//! The registry is filled at runtime from the game portal (see `catalog` and `portal`); this
//! crate names no game. Texts that belong to a game come from its manifest, texts of the
//! launcher itself stay Fluent message ids translated by the application.

pub mod catalog;
pub mod environment;
#[cfg(any(test, feature = "test-fixtures"))]
pub mod fixtures;
pub mod http_cache;
pub mod library;
pub mod manifest;
pub mod options;
pub mod portal;
pub mod portal_source;
pub mod ticket;
pub mod wishes;
