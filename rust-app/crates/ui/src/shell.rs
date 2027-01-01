//! App shell glue: desktop tab metadata (navigation.md inventory) and theme
//! application through the ported Dynamic Color pipeline.
//!
//! The tab order follows the Kotlin original's default sidebar order; the
//! persisted/reorderable `sidebarNavItems` settings and the
//! `listenTogetherEnabled` visibility rule are settings-slice concerns and
//! are not wired yet. Icon glyphs are geometric placeholders in
//! `app-window.slint` until the icons slice ports the Material Symbol paths;
//! the icon names below are the original's metadata for that slice.

use crate::theme::{theme_color_scheme, Color, Role, ThemePaletteStyle};
use crate::AppWindow;

/// Metadata of one desktop top-level tab (navigation.md "Desktop-Navigation").
pub struct TabInfo {
    /// Stable navigation id (`navigationId` in the original).
    pub id: &'static str,
    /// String resource key of the tab label (localization slice).
    pub label_key: &'static str,
    /// Material Symbol name when the tab is not selected.
    pub icon_outlined: &'static str,
    /// Material Symbol name when the tab is selected.
    pub icon_selected: &'static str,
}

/// The 5 desktop top-level tabs in the original's default order.
pub const DESKTOP_TABS: [TabInfo; 5] = [
    TabInfo {
        id: "HOME",
        label_key: "home",
        icon_outlined: "Outlined.Home",
        icon_selected: "Default.Home",
    },
    TabInfo {
        id: "LIBRARY",
        label_key: "filter_library",
        icon_outlined: "Outlined.LibraryMusic",
        icon_selected: "Default.LibraryMusic",
    },
    TabInfo {
        id: "HISTORY",
        label_key: "menu_history",
        icon_outlined: "Outlined.MusicHistory",
        icon_selected: "Filled.MusicHistory",
    },
    TabInfo {
        id: "STATISTICS",
        label_key: "statistics",
        icon_outlined: "Outlined.SsidChart",
        icon_selected: "Filled.SsidChart",
    },
    TabInfo {
        id: "LISTEN_TOGETHER",
        label_key: "desktop_navigation_together",
        icon_outlined: "Outlined.Group",
        icon_selected: "Filled.Groups",
    },
];

/// Converts a ported ARGB role color into a Slint color.
fn slint_color(argb: u32) -> slint::Color {
    let alpha = (argb >> 24) as u8;
    let red = (argb >> 16) as u8;
    let green = (argb >> 8) as u8;
    let blue = argb as u8;
    slint::Color::from_argb_u8(alpha, red, green, blue)
}

/// Generates the color scheme for `seed`/`is_dark`/`palette_style` through
/// the ported `theme_color_scheme` pipeline (including the legibility
/// fallback) and applies the shell's colors to the window.
pub fn apply_theme(
    window: &AppWindow,
    seed: Color,
    is_dark: bool,
    palette_style: ThemePaletteStyle,
) {
    let scheme = theme_color_scheme(seed, is_dark, palette_style, 0.0, false);
    let color = |role: Role| slint_color(scheme.role_argb(role));
    window.set_color_background(color(Role::Background));
    window.set_color_surface_container(color(Role::SurfaceContainer));
    window.set_color_secondary_container(color(Role::SecondaryContainer));
    window.set_color_on_secondary_container(color(Role::OnSecondaryContainer));
    window.set_color_on_surface(color(Role::OnSurface));
    window.set_color_on_surface_variant(color(Role::OnSurfaceVariant));
    window.set_color_outline_variant(color(Role::OutlineVariant));
    window.set_color_primary(color(Role::Primary));
    window.set_color_on_primary(color(Role::OnPrimary));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::DEFAULT_THEME_COLOR;

    #[test]
    fn desktop_tabs_match_the_navigation_inventory() {
        assert_eq!(DESKTOP_TABS.len(), 5);
        assert_eq!(DESKTOP_TABS[0].id, "HOME");
        assert_eq!(DESKTOP_TABS[1].id, "LIBRARY");
        assert_eq!(DESKTOP_TABS[2].id, "HISTORY");
        assert_eq!(DESKTOP_TABS[3].id, "STATISTICS");
        assert_eq!(DESKTOP_TABS[4].id, "LISTEN_TOGETHER");
        // String keys from the original's resources (navigation.md).
        assert_eq!(DESKTOP_TABS[0].label_key, "home");
        assert_eq!(DESKTOP_TABS[1].label_key, "filter_library");
        assert_eq!(DESKTOP_TABS[2].label_key, "menu_history");
        assert_eq!(DESKTOP_TABS[3].label_key, "statistics");
        assert_eq!(DESKTOP_TABS[4].label_key, "desktop_navigation_together");
        // Outlined/selected icon pairs from the inventory.
        assert_eq!(DESKTOP_TABS[0].icon_outlined, "Outlined.Home");
        assert_eq!(DESKTOP_TABS[0].icon_selected, "Default.Home");
        assert_eq!(DESKTOP_TABS[4].icon_outlined, "Outlined.Group");
        assert_eq!(DESKTOP_TABS[4].icon_selected, "Filled.Groups");
    }

    #[test]
    fn slint_color_channel_order_is_argb() {
        let c = slint_color(0x80412233);
        assert_eq!(c.alpha(), 0x80);
        assert_eq!(c.red(), 0x41);
        assert_eq!(c.green(), 0x22);
        assert_eq!(c.blue(), 0x33);
    }

    #[test]
    fn default_seed_is_the_original_default() {
        assert_eq!(DEFAULT_THEME_COLOR.argb, 0xFF6750A4);
    }
}
