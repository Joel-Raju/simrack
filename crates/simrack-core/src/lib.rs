//! Shared domain model, provider traits, store, config and environment checks.

pub mod appearance;
pub mod env;

mod disk;
mod dispatch;
mod domain;
mod error;
pub mod location;
pub mod media;
pub mod openurl;
mod provider;
pub mod record;
mod refresh;
pub mod resources;
pub mod rotate;
pub mod screenshot;
pub mod selector;
pub mod shell;
mod store;

pub use disk::DiskUsage;
pub use dispatch::{Action, Command, Dispatcher, Event};
pub use domain::{
    BootOptions, Capability, CapabilitySet, CreateOptions, Device, DeviceId, DeviceState, Platform,
};
pub use error::SimError;
pub use provider::DeviceProvider;
pub use refresh::{Handle, RefreshConfig, RefreshEngine};
pub use resources::{DeviceResources, ResourceEdit, ResourceHost, ResourceLimits};
pub use store::{Diff, Store};
