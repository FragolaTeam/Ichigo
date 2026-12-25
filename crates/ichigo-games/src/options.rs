//! What the options a manifest declares *mean* for a game's settings: their effective values,
//! the launch arguments they add and the common settings they disable.
//!
//! Generic on purpose: it knows the option kinds of `docs/GAME_FORMAT.md` and nothing about any
//! game. Interface and launch code both call it, so what the settings window shows and what the
//! launch does cannot drift apart.

use crate::catalog::GameCatalogEntry;
use crate::library::GameSettings;
use crate::portal::{Localized, OptionKind, OptionSpec};

/// The value `spec` has for `settings`: what the user chose when that is valid, the default
/// otherwise. Choices are returned as the manifest writes them (`uhd`, never `UHD`).
///
/// An option declared `ui: environment` has no widget; its value is whatever the user typed
/// into the game's environment under `environment_key`.
pub fn effective(spec: &OptionSpec, settings: &GameSettings) -> String {
    let stored = match &spec.environment_key {
        Some(key) => settings.environment.get(key),
        None => settings.options.get(&spec.id),
    };
    let Some(stored) = stored.map(|value| value.trim()) else {
        return spec.default.clone();
    };
    match spec.kind {
        OptionKind::Choice => spec
            .choices
            .iter()
            .find(|choice| choice.value.eq_ignore_ascii_case(stored))
            .map_or_else(|| spec.default.clone(), |choice| choice.value.clone()),
        OptionKind::Toggle => match stored.to_ascii_lowercase().as_str() {
            "true" | "1" | "on" => "true".to_owned(),
            "false" | "0" | "off" => "false".to_owned(),
            _ => spec.default.clone(),
        },
        OptionKind::Number => match stored.parse::<i64>() {
            Ok(number) => clamp(spec, number).to_string(),
            Err(_) => spec.default.clone(),
        },
        OptionKind::Text => stored.to_owned(),
    }
}

/// `number` limited to the option's `min` / `max`, when it has them.
pub fn clamp(spec: &OptionSpec, number: i64) -> i64 {
    let number = spec.min.map_or(number, |min| number.max(min));
    spec.max.map_or(number, |max| number.min(max))
}

/// Launch arguments the game's options add, in the order the manifest declares the options.
/// The user's own arguments are appended after these by the caller, so they can override them.
pub fn launch_args(game: &GameCatalogEntry, settings: &GameSettings) -> Vec<String> {
    game.options()
        .iter()
        .filter(|spec| spec.kind == OptionKind::Choice)
        .flat_map(|spec| {
            let value = effective(spec, settings);
            spec.choices
                .iter()
                .find(|choice| choice.value == value)
                .map(|choice| choice.launch_args.clone())
                .unwrap_or_default()
        })
        .collect()
}

/// Why `target` (a common setting such as `dxvk_hud`, or another option) cannot be changed right
/// now: the translated hint of the first constraint that applies, `None` when it is free.
pub fn disabled_by(
    game: &GameCatalogEntry,
    settings: &GameSettings,
    target: &str,
) -> Option<&'static Localized> {
    game.options().iter().find_map(|spec| {
        spec.constraints
            .iter()
            .filter(|constraint| constraint.disable == target)
            .find(|constraint| {
                game.options()
                    .iter()
                    .find(|other| other.id == constraint.option)
                    .is_some_and(|other| effective(other, settings) == constraint.equals)
            })
            .map(|constraint| &constraint.hint)
    })
}

/// `(name, value)` pairs of the options the manifest wants in the diagnostics report.
pub fn report_lines(game: &GameCatalogEntry, settings: &GameSettings) -> Vec<(String, String)> {
    game.options()
        .iter()
        .filter(|spec| spec.report)
        .map(|spec| {
            let name = crate::portal::pick(&spec.label, "en", "en");
            let name = if name.is_empty() {
                spec.id.as_str()
            } else {
                name
            };
            (name.to_owned(), effective(spec, settings))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::by_id;
    use crate::fixtures;

    fn wuwa() -> &'static GameCatalogEntry {
        fixtures::install();
        by_id("wuthering-waves").unwrap()
    }

    fn with(pairs: &[(&str, &str)], env: &[(&str, &str)]) -> GameSettings {
        let mut settings = GameSettings::default();
        for (k, v) in pairs {
            settings.options.insert((*k).into(), (*v).into());
        }
        for (k, v) in env {
            settings.environment.insert((*k).into(), (*v).into());
        }
        settings
    }

    #[test]
    fn defaults_give_dx12_and_uhd() {
        assert_eq!(
            launch_args(wuwa(), &GameSettings::default()),
            ["-dx12", "-krqlv=uhd"]
        );
    }

    #[test]
    fn a_stored_choice_and_an_environment_value_are_used() {
        let settings = with(&[("graphics_api", "DX11")], &[("ICHIGO_KRQLV", " hd ")]);
        assert_eq!(launch_args(wuwa(), &settings), ["-dx11", "-krqlv=hd"]);
    }

    #[test]
    fn invalid_values_fall_back_to_the_default() {
        let settings = with(&[("graphics_api", "vulkan")], &[("ICHIGO_KRQLV", "8k")]);
        assert_eq!(launch_args(wuwa(), &settings), ["-dx12", "-krqlv=uhd"]);
    }

    #[test]
    fn the_option_stored_for_an_environment_option_is_ignored() {
        // `resource_tier` has no widget: only the environment variable counts.
        let settings = with(&[("resource_tier", "sd")], &[]);
        assert_eq!(launch_args(wuwa(), &settings)[1], "-krqlv=uhd");
    }

    #[test]
    fn dxvk_hud_is_disabled_only_under_dx12() {
        let hint = disabled_by(wuwa(), &GameSettings::default(), "dxvk_hud").unwrap();
        assert!(crate::catalog::text(hint).contains("DirectX 11"));
        assert!(disabled_by(wuwa(), &with(&[("graphics_api", "dx11")], &[]), "dxvk_hud").is_none());
        assert!(disabled_by(wuwa(), &GameSettings::default(), "gamemode").is_none());
    }

    #[test]
    fn games_without_options_add_nothing() {
        fixtures::install();
        let game = by_id("genshin-impact").unwrap();
        assert!(launch_args(game, &GameSettings::default()).is_empty());
        assert!(disabled_by(game, &GameSettings::default(), "dxvk_hud").is_none());
    }

    #[test]
    fn the_report_lists_the_options_marked_for_it() {
        let lines = report_lines(wuwa(), &GameSettings::default());
        assert_eq!(
            lines,
            [
                ("Graphics API".to_owned(), "dx12".to_owned()),
                ("resource_tier".to_owned(), "uhd".to_owned())
            ]
        );
    }
}
