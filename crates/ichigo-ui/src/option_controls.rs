//! Settings controls generated from the options a game's manifest declares
//! (`settings.options` of its `game.json`).
//!
//! The kinds of option (`choice`, `toggle`, `number`, `text`) are the only thing this knows; which
//! games have which options, their labels, values and defaults all come from the manifest. What
//! an option *does* (launch arguments, disabling a common setting) is in `ichigo_games::options`,
//! shared with the launch code so the window and the launch agree.

use adw::prelude::*;
use std::collections::HashMap;
use std::rc::Rc;

use crate::widgets::suffix_row;
use ichigo_games::catalog::{self, GameCatalogEntry};
use ichigo_games::library::GameSettings;
use ichigo_games::options;
use ichigo_games::portal::{OptionKind, OptionSpec};

/// Groups of the settings window the manifest can place an option in.
const GROUPS: [&str; 3] = ["graphics", "compatibility", "advanced"];

enum Input {
    Choice(gtk::DropDown),
    Toggle(gtk::Switch),
    Number(adw::SpinRow),
    Text(adw::EntryRow),
}

struct Control {
    spec: &'static OptionSpec,
    input: Input,
    /// The row to put in a group (a spin or entry row is its own row).
    row: gtk::Widget,
}

type CommonSettingCallback = Box<dyn Fn(Option<&str>)>;
type CommonSettings = Rc<std::cell::RefCell<HashMap<String, CommonSettingCallback>>>;

pub(crate) struct OptionControls {
    game: GameCatalogEntry,
    controls: Vec<Control>,
    /// What a manifest constraint can disable besides the options themselves.
    common: CommonSettings,
}

impl OptionControls {
    /// One control per option that has a widget (`ui: environment` options have none).
    pub(crate) fn build(game: &GameCatalogEntry, settings: &GameSettings) -> Rc<Self> {
        let controls = game
            .options()
            .iter()
            .filter(|spec| spec.environment_key.is_none())
            .map(|spec| control(spec, settings))
            .collect();
        Rc::new(Self {
            game: *game,
            controls,
            common: Rc::default(),
        })
    }

    /// Adds the rows of the options of `group` (`graphics`, `compatibility` or `advanced`) to
    /// `target`. An option whose group is none of those goes to `graphics`.
    pub(crate) fn add_rows(&self, group: &str, target: &adw::PreferencesGroup) {
        for control in &self.controls {
            let wanted = if GROUPS.contains(&control.spec.group.as_str()) {
                control.spec.group.as_str()
            } else {
                "graphics"
            };
            if wanted == group {
                target.add(&control.row);
            }
        }
    }

    /// Makes a common setting (`dxvk_hud`...) obey the manifest's constraints: `apply` is called
    /// with `Some(hint)` while some option disables it and with `None` when it is free.
    pub(crate) fn constrain_common(&self, setting: &str, apply: impl Fn(Option<&str>) + 'static) {
        self.common
            .borrow_mut()
            .insert(setting.to_owned(), Box::new(apply));
    }

    /// Re-evaluates every constraint now and whenever a control changes. Call once, after the
    /// common settings have been registered with [`constrain_common`](Self::constrain_common).
    pub(crate) fn connect_constraints(self: &Rc<Self>) {
        let this = self.clone();
        let refresh = Rc::new(move || this.refresh_constraints());
        for control in &self.controls {
            let refresh = refresh.clone();
            match &control.input {
                Input::Choice(dropdown) => {
                    dropdown.connect_selected_notify(move |_| refresh());
                }
                Input::Toggle(switch) => {
                    switch.connect_active_notify(move |_| refresh());
                }
                Input::Number(_) | Input::Text(_) => {}
            }
        }
        self.refresh_constraints();
    }

    fn refresh_constraints(&self) {
        let mut current = GameSettings::default();
        self.apply(&mut current);
        // Targets: the options of this game and the common settings that were registered.
        for control in &self.controls {
            let hint = options::disabled_by(&self.game, &current, &control.spec.id);
            control.row.set_sensitive(hint.is_none());
        }
        for (setting, apply) in self.common.borrow().iter() {
            let hint = options::disabled_by(&self.game, &current, setting);
            apply(hint.map(catalog::text));
        }
    }

    /// Writes the chosen values into `settings.options`. A value equal to the default is not
    /// stored, so a default the manifest changes later reaches players who never touched it.
    pub(crate) fn apply(&self, settings: &mut GameSettings) {
        for control in &self.controls {
            let value = match &control.input {
                Input::Choice(dropdown) => control
                    .spec
                    .choices
                    .get(dropdown.selected() as usize)
                    .map(|choice| choice.value.clone()),
                Input::Toggle(switch) => Some(switch.is_active().to_string()),
                Input::Number(row) => Some((row.value().round() as i64).to_string()),
                Input::Text(row) => Some(row.text().trim().to_owned()),
            };
            match value {
                Some(value) if value != control.spec.default => {
                    settings.options.insert(control.spec.id.clone(), value);
                }
                _ => {
                    settings.options.remove(&control.spec.id);
                }
            }
        }
    }
}

fn control(spec: &'static OptionSpec, settings: &GameSettings) -> Control {
    let title = match catalog::text(&spec.label) {
        "" => spec.id.as_str(),
        label => label,
    };
    let subtitle = Some(catalog::text(&spec.description)).filter(|text| !text.is_empty());
    let value = options::effective(spec, settings);
    match spec.kind {
        OptionKind::Choice => {
            let labels: Vec<&str> = spec
                .choices
                .iter()
                .map(|choice| match catalog::text(&choice.label) {
                    "" => choice.value.as_str(),
                    label => label,
                })
                .collect();
            let dropdown = gtk::DropDown::from_strings(&labels);
            let selected = spec.choices.iter().position(|choice| choice.value == value);
            dropdown.set_selected(selected.unwrap_or(0) as u32);
            dropdown.set_size_request(220, -1);
            let row = suffix_row(title, subtitle, &dropdown);
            Control {
                spec,
                input: Input::Choice(dropdown),
                row: row.upcast(),
            }
        }
        OptionKind::Toggle => {
            let switch = gtk::Switch::new();
            switch.set_active(value == "true");
            let row = suffix_row(title, subtitle, &switch);
            Control {
                spec,
                input: Input::Toggle(switch),
                row: row.upcast(),
            }
        }
        OptionKind::Number => {
            let min = spec.min.unwrap_or(0) as f64;
            let max = spec.max.unwrap_or(i64::from(i32::MAX)) as f64;
            let row = adw::SpinRow::with_range(min, max, 1.0);
            row.set_title(title);
            if let Some(subtitle) = subtitle {
                row.set_subtitle(subtitle);
            }
            row.set_value(value.parse::<f64>().unwrap_or(min));
            Control {
                spec,
                input: Input::Number(row.clone()),
                row: row.upcast(),
            }
        }
        OptionKind::Text => {
            let row = adw::EntryRow::new();
            row.set_title(title);
            row.set_text(&value);
            Control {
                spec,
                input: Input::Text(row.clone()),
                row: row.upcast(),
            }
        }
    }
}
