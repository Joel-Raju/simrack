//! Component gallery: `cargo run -p simrack-ui --example gallery`.

use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    let gallery = simrack_ui::GalleryWindow::new()?;
    gallery.run()
}
