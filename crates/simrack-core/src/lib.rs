//! Shared domain model, provider traits, store, config and environment checks.

mod domain;
mod error;
mod provider;

pub use domain::{BootOptions, Capability, CapabilitySet, Device, DeviceId, DeviceState, Platform};
pub use error::SimError;
pub use provider::DeviceProvider;
