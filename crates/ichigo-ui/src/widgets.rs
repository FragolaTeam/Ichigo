use adw::prelude::*;
use gtk::glib;
use gtk::{
    Align, AspectFrame, Box, Button, CenterBox, Image, Label, Orientation, Picture, ScrolledWindow,
};

// Icon + label inside a button.
//
// Layout: [icon][  label  ][spacer]. The label is the CenterBox's center child, so it sits at the
// middle of the whole button, and the spacer on the right balances the icon on the left. The
// spacer is `LABEL_SHIFT` px narrower than the icon slot, which nudges the label slightly to the
// right (by half of `LABEL_SHIFT`) so it looks centered in the space that remains next to the
// icon. Use 0 for a mathematically centered label; larger values move it further right.
const ICON_SIZE: i32 = 16;
const ICON_GAP: i32 = 8;
const LABEL_SHIFT: i32 = 8;

fn set_icon_label(button: &Button, label: &str, icon_name: &str, icon_halign: Option<Align>) {
    let content = CenterBox::new();
    content.set_hexpand(true);

    let icon = symbolic_image(icon_name);
    icon.set_pixel_size(ICON_SIZE);
    icon.set_valign(Align::Center);
    icon.set_halign(icon_halign.unwrap_or(Align::Start));
    icon.set_margin_end(ICON_GAP);
    content.set_start_widget(Some(&icon));

    let text = Label::new(Some(label));
    text.set_halign(Align::Center);
    text.set_valign(Align::Center);
    text.set_justify(gtk::Justification::Center);
    content.set_center_widget(Some(&text));

    let spacer = Box::new(Orientation::Horizontal, 0);
    spacer.set_size_request((ICON_SIZE + ICON_GAP - LABEL_SHIFT).max(0), 1);
    content.set_end_widget(Some(&spacer));

    button.set_child(Some(&content));
}

pub(crate) fn set_game_action_button(button: &Button, label: &str, icon_name: &str) {
    set_icon_label(button, label, icon_name, Some(Align::Start));
}

pub(crate) fn page_scroller() -> (ScrolledWindow, Box) {
    let scroll = ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    let content = Box::new(Orientation::Vertical, 18);
    content.set_margin_top(28);
    content.set_margin_bottom(36);
    crate::layout::apply_page_padding(&content);
    scroll.set_child(Some(&content));
    (scroll, content)
}

pub(crate) fn styled_picture() -> Picture {
    let picture = Picture::new();
    picture.add_css_class("ichigo-image");
    picture.set_overflow(gtk::Overflow::Hidden);
    picture
}

/// A picture that fills all the space it is given, cropping to cover it.
pub(crate) fn cover_picture() -> Picture {
    let picture = styled_picture();
    picture.set_can_shrink(true);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    picture.set_halign(Align::Fill);
    picture.set_valign(Align::Fill);
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture
}

/// A picture of the image the game portal publishes at `url`. It shows as soon as the copy in the
/// media cache can be decoded: at once when it is already on disk, otherwise after a background
/// download (a failed download leaves the frame empty; nothing else depends on it).
pub(crate) fn url_picture(url: &str) -> Picture {
    let picture = styled_picture();
    picture.set_can_shrink(true);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    load_url_into(&picture, url);
    picture
}

fn load_url_into(picture: &Picture, url: &str) {
    if let Some(paintable) = ichigo_media::images::url_paintable(url) {
        picture.set_paintable(Some(&paintable));
        return;
    }
    let (sender, receiver) = async_channel::bounded::<bool>(1);
    let owned = url.to_owned();
    std::thread::spawn(move || {
        let ok = match ichigo_media::portal_media::fetch(&owned) {
            Ok(_) => true,
            Err(error) => {
                tracing::warn!("portal image unavailable: {error}");
                false
            }
        };
        let _ = sender.send_blocking(ok);
    });
    let picture = picture.downgrade();
    let owned = url.to_owned();
    glib::spawn_future_local(async move {
        if receiver.recv().await == Ok(true) {
            if let (Some(picture), Some(paintable)) = (
                picture.upgrade(),
                ichigo_media::images::url_paintable(&owned),
            ) {
                picture.set_paintable(Some(&paintable));
            }
        }
    });
}

/// A 16 px symbolic icon the portal publishes at `url` (a tag's icon). Recoloured like any
/// symbolic icon because its cached file name ends in `-symbolic.svg`. Empty until the file has
/// been downloaded.
pub(crate) fn url_symbolic_image(url: &str) -> Image {
    let image = Image::new();
    image.set_pixel_size(16);
    let show = |image: &Image, path: &std::path::Path| {
        let icon = gtk::gio::FileIcon::new(&gtk::gio::File::for_path(path));
        image.set_from_gicon(&icon);
    };
    if let Some(path) = ichigo_media::portal_media::cached(url) {
        show(&image, &path);
        return image;
    }
    let (sender, receiver) = async_channel::bounded::<bool>(1);
    let owned = url.to_owned();
    std::thread::spawn(move || {
        let _ = sender.send_blocking(ichigo_media::portal_media::fetch(&owned).is_ok());
    });
    let weak = image.downgrade();
    let owned = url.to_owned();
    glib::spawn_future_local(async move {
        if receiver.recv().await == Ok(true) {
            if let (Some(image), Some(path)) =
                (weak.upgrade(), ichigo_media::portal_media::cached(&owned))
            {
                show(&image, &path);
            }
        }
    });
    image
}

pub(crate) fn symbolic_image(icon_name: &str) -> Image {
    let image = Image::from_icon_name(icon_name);
    image.set_pixel_size(16);
    image
}

pub(crate) fn rounded_card_picture(url: &str, width: i32, height: i32) -> AspectFrame {
    let frame = AspectFrame::new(0.5, 0.5, width as f32 / height as f32, false);
    frame.add_css_class("ichigo-card-media");
    frame.set_size_request(width, height);
    frame.set_overflow(gtk::Overflow::Hidden);

    let picture = url_picture(url);
    picture.set_content_fit(gtk::ContentFit::Cover);
    frame.set_child(Some(&picture));
    frame
}

pub(crate) fn set_library_action_button(
    button: &Button,
    label: &str,
    icon_name: &str,
    destructive: bool,
) {
    set_icon_label(button, label, icon_name, None);
    button.remove_css_class("suggested-action");
    button.remove_css_class("destructive-action");
    button.add_css_class(if destructive {
        "destructive-action"
    } else {
        "suggested-action"
    });
}

pub(crate) fn library_action_button(label: &str, icon_name: &str, destructive: bool) -> Button {
    let button = Button::new();
    set_library_action_button(&button, label, icon_name, destructive);
    button
}

/// A poster picture in a frame of `ratio` (width / height) that reports its height to the parent.
pub(crate) fn url_picture_in_aspect_frame(url: &str, ratio: f64) -> Box {
    crate::ratio_layout::ratio_frame(&url_picture(url), ratio)
}

pub(crate) fn selected_string(dropdown: &gtk::DropDown) -> Option<String> {
    dropdown
        .selected_item()
        .and_then(|item| item.downcast::<gtk::StringObject>().ok())
        .map(|item| item.string().to_string())
}

/// A preferences row with one control at its end, vertically centered and not stretched.
pub(crate) fn suffix_row(
    title: &str,
    subtitle: Option<&str>,
    suffix: &impl IsA<gtk::Widget>,
) -> adw::ActionRow {
    suffix.set_valign(Align::Center);
    suffix.set_hexpand(false);
    let row = adw::ActionRow::new();
    row.set_title(title);
    if let Some(subtitle) = subtitle {
        row.set_subtitle(subtitle);
    }
    row.add_suffix(suffix);
    row
}

/// Show an informational or error message in an alert with a visible "Close" button.
pub(crate) fn present_notice(parent: &impl IsA<gtk::Widget>, heading: &str, body: Option<&str>) {
    let dialog = adw::AlertDialog::new(Some(heading), body);
    dialog.add_response("close", &ichigo_locale::fl!("common-close"));
    dialog.set_default_response(Some("close"));
    dialog.set_close_response("close");
    dialog.present(Some(parent));
}
