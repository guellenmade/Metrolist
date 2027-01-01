//! Metrolist desktop application entry point.

use metrolist_ui::home::load_home;
use metrolist_ui::player_bar::{play_demo, stop_playback};
use metrolist_ui::search::load_search;
use metrolist_ui::shell::apply_theme;
use metrolist_ui::slint::ComponentHandle;
use metrolist_ui::theme::{Color, ThemePaletteStyle, DEFAULT_THEME_COLOR};
use metrolist_ui::AppWindow;

fn main() -> Result<(), metrolist_ui::slint::PlatformError> {
    let window = AppWindow::new()?;
    // Dark default like the original skeleton; following the system
    // light/dark preference lands with the settings slice.
    apply_theme(
        &window,
        Color::from_argb(DEFAULT_THEME_COLOR.argb),
        true,
        ThemePaletteStyle::TonalSpot,
    );
    // Anonymous home feed on a background thread (Home tab is the default).
    load_home(&window);
    // Search requests from the top bar load results on a background thread.
    let weak = window.as_weak();
    window.on_search_requested(move |query| {
        if let Some(window) = weak.upgrade() {
            load_search(&window, query.to_string());
        }
    });
    // Bottom player bar: demo playback only on an explicit user click.
    let weak = window.as_weak();
    window.on_play_requested(move || {
        if let Some(window) = weak.upgrade() {
            play_demo(&window);
        }
    });
    let weak = window.as_weak();
    window.on_stop_requested(move || {
        if let Some(window) = weak.upgrade() {
            stop_playback(&window);
        }
    });
    window.run()
}
