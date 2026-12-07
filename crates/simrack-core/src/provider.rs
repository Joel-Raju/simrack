//! The provider contract implemented by the iOS and Android adapters.

use std::path::Path;

use async_trait::async_trait;

use crate::domain::{BootOptions, CapabilitySet, CreateOptions, Device, DeviceId, Platform};
use crate::error::SimError;

#[async_trait]
pub trait DeviceProvider: Send + Sync {
    fn platform(&self) -> Platform;

    async fn list(&self) -> Result<Vec<Device>, SimError>;

    fn capabilities(&self, device: &Device) -> CapabilitySet;

    async fn boot(&self, id: &DeviceId, options: BootOptions) -> Result<(), SimError>;

    async fn shutdown(&self, id: &DeviceId) -> Result<(), SimError>;

    /// Default restart: shut down, then boot. Providers may override this with
    /// a state-wait loop.
    async fn restart(&self, id: &DeviceId, options: BootOptions) -> Result<(), SimError> {
        self.shutdown(id).await?;
        self.boot(id, options).await
    }

    async fn wipe(&self, id: &DeviceId) -> Result<(), SimError>;

    async fn delete(&self, id: &DeviceId) -> Result<(), SimError>;

    async fn screenshot(&self, id: &DeviceId, out: &Path) -> Result<(), SimError>;

    async fn create(&self, options: &CreateOptions) -> Result<DeviceId, SimError>;
}
