# ichigo-ui

The GTK 4 / libadwaita interface: the main window, the library and store pages, game details and settings, runner management, and the preferences menu.

## Modules

- `labels`: translations for the types of `ichigo-games` (`Labeled`, `CatalogText`).
- `action_button`: `apply_action`, the only code that writes the look of the game page's main button from an `ActionState`.
- `application`: `IchigoApplication`, which is the `adw::Application`. `lib.rs` also exports `MainWindow`.

The root `ichigo` package only holds `main.rs` and the Meson-generated `config.rs`.

## Dependencies

`ichigo-ui` depends on every other `ichigo-*` crate except `ichigo-installer`. No other crate in `crates/` depends on it. Only the root `ichigo` package does.
