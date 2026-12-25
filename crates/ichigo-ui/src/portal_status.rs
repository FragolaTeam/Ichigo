//! What a games page shows while there is nothing to list: loading, a failed first load, or a
//! portal with no games. The page's grid and this status sit side by side; [`sync`] shows
//! whichever applies, so the grids need no knowledge of the portal.

use adw::prelude::*;
use gtk::FlowBox;
use ichigo_games::portal_source::{self, Status};
use ichigo_locale::fl;

/// The status widget; append it right after the page's games grid (see [`sync`]).
pub(crate) fn new() -> adw::StatusPage {
    let page = adw::StatusPage::new();
    page.set_visible(false);
    page.set_vexpand(true);
    page
}

/// Shows the grid when the registry has games, and otherwise the status in the widget that
/// follows it.
pub(crate) fn sync(grid: &FlowBox) {
    let has_games = !ichigo_games::catalog::games().is_empty();
    grid.set_visible(has_games);
    let Some(page) = grid
        .next_sibling()
        .and_then(|sibling| sibling.downcast::<adw::StatusPage>().ok())
    else {
        return;
    };
    page.set_visible(!has_games);
    if has_games {
        return;
    }
    page.set_child(gtk::Widget::NONE);
    match portal_source::status() {
        Status::Loading => {
            page.set_icon_name(None);
            page.set_title(&fl!("portal-loading-title"));
            page.set_description(Some(&fl!("portal-loading-body")));
            let spinner = gtk::Spinner::new();
            spinner.set_spinning(true);
            spinner.set_size_request(32, 32);
            spinner.set_halign(gtk::Align::Center);
            page.set_child(Some(&spinner));
        }
        Status::Failed(error) => {
            page.set_icon_name(Some("network-error-symbolic"));
            page.set_title(&fl!("portal-error-title"));
            page.set_description(Some(&fl!("portal-error-body", error = error)));
            page.set_child(Some(&retry_button()));
        }
        Status::Ready => {
            page.set_icon_name(Some("applications-games-symbolic"));
            page.set_title(&fl!("portal-empty-title"));
            page.set_description(Some(&fl!("portal-empty-body")));
            page.set_child(Some(&retry_button()));
        }
    }
}

fn retry_button() -> gtk::Button {
    let button = gtk::Button::with_label(&fl!("portal-retry"));
    button.add_css_class("suggested-action");
    button.add_css_class("pill");
    button.set_halign(gtk::Align::Center);
    button.connect_clicked(|button| {
        button.set_sensitive(false);
        crate::portal_loader::refresh();
    });
    button
}
