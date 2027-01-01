//! Metrolist desktop application entry point.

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
    window.run()
}
