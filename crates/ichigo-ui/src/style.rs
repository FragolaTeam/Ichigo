pub(crate) fn install_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        ".ichigo-image { border-radius: 12px; } \
         .ichigo-image-frame { border-radius: 12px; } \
         .ichigo-library-card { border-radius: 18px; } \
         .ichigo-store-card { border-radius: 18px; } \
         .ichigo-library-logo-frame { border-radius: 24px; } \
         .ichigo-library-logo { border-radius: 24px; } \
         .ichigo-library-promo { border-radius: 20px; } \
         .ichigo-library-controls { padding: 0; } \
         .ichigo-tag { background-color: alpha(@accent_bg_color, 0.2); color: @accent_color; \
             border-radius: 999px; padding: 7px 18px 7px 14px; font-weight: 600; } \
         .ichigo-runner-download { color: @success_color; } \
         .ichigo-runner-download:hover { color: @success_color; } \
         .ichigo-library-back-button { background-color: rgba(0, 0, 0, 0.55); color: white; } \
         .ichigo-library-back-button:hover { background-color: rgba(0, 0, 0, 0.72); } \
         .ichigo-library-close-button { background-color: rgba(0, 0, 0, 0.55); color: white; } \
         .ichigo-library-close-button:hover { background-color: rgba(0, 0, 0, 0.72); } \
         .ichigo-library-info-button { background-color: rgba(0, 0, 0, 0.55); color: white; } \
         .ichigo-library-info-button:hover { background-color: rgba(0, 0, 0, 0.72); } \
         .ichigo-library-progress-box { background-color: rgba(0, 0, 0, 0.55); \
             border-radius: 8px; padding: 8px 14px; } \
         .ichigo-progress-label { color: white; font-size: 0.9em; } \
         .ichigo-library-progress-box progressbar { min-height: 6px; } \
         .ichigo-library-progress-box progressbar text { color: white; font-weight: 600; } \
         .ichigo-card-media { border-radius: 16px; } \
         .ichigo-card-image, .ichigo-game-cover, .ichigo-screenshot { border-radius: 16px; } \
         .ichigo-card-locked { filter: grayscale(1); opacity: 0.85; } \
         .ichigo-theme-choice { border-radius: 999px; min-width: 44px; min-height: 44px; \
             padding: 0; border: 2px solid alpha(@window_fg_color, 0.18); box-shadow: none; } \
         .ichigo-theme-choice:checked { border: 3px solid @accent_color; } \
         .ichigo-theme-system { background: linear-gradient(135deg, #f2f2f2 0%, #f2f2f2 50%, \
             #303030 50%, #303030 100%); } \
         .ichigo-theme-light { background: #f2f2f2; } \
         .ichigo-theme-dark { background: #303030; }",
    );
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
