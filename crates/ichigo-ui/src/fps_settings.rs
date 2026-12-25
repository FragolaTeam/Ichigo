//! FPS unlocker rows of the game settings: VSync (games that offer it), target FPS (presets or a
//! custom value; hidden while VSync is on) and, for the games that read them, the unlocker's
//! refresh / initial delays.

use adw::prelude::*;

use crate::widgets::suffix_row;
use ichigo_games::library::GameSettings;
use ichigo_games::portal::FpsUnlockSpec;
use ichigo_locale::fl;

pub(crate) struct FpsControls {
    presets: Vec<u32>,
    dropdown: gtk::DropDown,
    custom: adw::SpinRow,
    vsync: Option<adw::SwitchRow>,
    refresh: Option<adw::SpinRow>,
    init: Option<adw::SpinRow>,
}

fn spin_row(
    title: String,
    subtitle: String,
    min: f64,
    max: f64,
    step: f64,
    value: f64,
) -> adw::SpinRow {
    let row = adw::SpinRow::with_range(min, max, step);
    row.set_title(&title);
    row.set_subtitle(&subtitle);
    row.set_value(value);
    row
}

impl FpsControls {
    /// Adds the target FPS rows to `group`. The list holds the presets the game can use (up to
    /// its maximum) and "Custom" last; the custom input starts at the last selected preset.
    pub(crate) fn build(
        support: &FpsUnlockSpec,
        settings: &GameSettings,
        group: &adw::PreferencesGroup,
    ) -> Self {
        let presets = support.presets();
        let mut labels: Vec<String> = presets.iter().map(u32::to_string).collect();
        labels.push(fl!("settings-fps-custom"));
        let label_refs = labels.iter().map(String::as_str).collect::<Vec<_>>();
        let dropdown = gtk::DropDown::from_strings(&label_refs);
        dropdown.set_size_request(140, -1);

        // A stored value that is not a preset (a custom one, or one from an older version of the
        // list) is shown as custom, keeping its value.
        let preset_index = presets.iter().position(|fps| *fps == settings.fps);
        let custom_index = presets.len() as u32;
        dropdown.set_selected(preset_index.map_or(custom_index, |index| index as u32));
        let vsync = support.vsync_toggle.then(|| {
            let row = adw::SwitchRow::new();
            row.set_title(&fl!("settings-fps-vsync-title"));
            row.set_subtitle(&fl!("settings-fps-vsync-subtitle"));
            row.set_active(settings.vsync);
            group.add(&row);
            row
        });
        let target = suffix_row(
            &fl!("settings-fps-target-title"),
            Some(&fl!("settings-fps-target-subtitle")),
            &dropdown,
        );
        group.add(&target);

        let custom = spin_row(
            fl!("settings-fps-custom-title"),
            fl!("settings-fps-custom-subtitle"),
            f64::from(support.custom_min),
            f64::from(support.custom_max),
            1.0,
            f64::from(support.clamp(settings.fps)),
        );
        group.add(&custom);
        let vsync_on = vsync.as_ref().is_some_and(|row| row.is_active());
        target.set_visible(!vsync_on);
        custom.set_visible(!vsync_on && preset_index.is_none());

        let (refresh, init) = if support.uses_delays {
            let refresh = spin_row(
                fl!("settings-fps-refresh-title"),
                fl!("settings-fps-refresh-subtitle"),
                100.0,
                60_000.0,
                100.0,
                f64::from(settings.fps_interval_ms),
            );
            let init = spin_row(
                fl!("settings-fps-init-title"),
                fl!("settings-fps-init-subtitle"),
                0.0,
                600_000.0,
                100.0,
                f64::from(settings.fps_init_delay_ms),
            );
            group.add(&refresh);
            group.add(&init);
            (Some(refresh), Some(init))
        } else {
            (None, None)
        };

        // Picking a preset makes it the custom input's value, so "Custom" starts from the last
        // preset that was selected.
        let preset_values = presets.clone();
        let custom_row = custom.clone();
        dropdown.connect_selected_notify(move |dropdown| {
            match preset_values.get(dropdown.selected() as usize) {
                Some(fps) => {
                    custom_row.set_value(f64::from(*fps));
                    custom_row.set_visible(false);
                }
                None => custom_row.set_visible(true),
            }
        });

        if let Some(row) = &vsync {
            let (target, custom, dropdown) = (target.clone(), custom.clone(), dropdown.clone());
            let preset_count = presets.len() as u32;
            row.connect_active_notify(move |row| {
                let on = row.is_active();
                target.set_visible(!on);
                custom.set_visible(!on && dropdown.selected() >= preset_count);
            });
        }

        Self {
            vsync,
            presets,
            dropdown,
            custom,
            refresh,
            init,
        }
    }

    /// Writes the chosen values into `settings`.
    pub(crate) fn apply(&self, settings: &mut GameSettings) {
        settings.fps = match self.presets.get(self.dropdown.selected() as usize) {
            Some(fps) => *fps,
            None => self.custom.value().round() as u32,
        };
        if let Some(row) = &self.vsync {
            settings.vsync = row.is_active();
        }
        if let Some(row) = &self.refresh {
            settings.fps_interval_ms = row.value().round() as u32;
        }
        if let Some(row) = &self.init {
            settings.fps_init_delay_ms = row.value().round() as u32;
        }
    }
}
