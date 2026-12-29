//! Metrolist desktop application entry point.

use metrolist_ui::slint::ComponentHandle;
use metrolist_ui::AppWindow;

fn main() -> Result<(), metrolist_ui::slint::PlatformError> {
    let window = AppWindow::new()?;
    window.run()
}
