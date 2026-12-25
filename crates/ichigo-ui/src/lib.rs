//! GTK/libadwaita user interface.

mod action_button;
mod application;
mod cards;
mod download_details;
mod fps_settings;
mod gallery;
mod game_details;
mod game_settings;
mod gamescope_settings;
mod hero_layout;
mod labels;
mod layout;
mod library_game;
mod location;
mod media;
mod menu;
mod navigation;
mod option_controls;
mod pages;
mod portal_loader;
mod portal_status;
mod ratio_layout;
mod runner_controller;
mod runner_update;
mod screenshot_service;
mod screenshot_settings;
mod sorting;
mod style;
mod voice_packs_dialog;
mod widgets;
mod window;
mod window_state;
mod wish_settings;

pub use application::IchigoApplication;
pub use window::MainWindow;
