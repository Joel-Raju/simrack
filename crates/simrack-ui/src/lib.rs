//! Slint components, screens and view-models.

mod ui {
    #![allow(clippy::all, clippy::unwrap_used, clippy::expect_used)]
    slint::include_modules!();
}

pub mod console;
pub mod env;
pub mod motion;
pub mod palette;
pub mod resources;
pub mod shortcuts;
pub mod sidebar;
pub mod tray;
pub mod wizard;

pub use ui::*;
