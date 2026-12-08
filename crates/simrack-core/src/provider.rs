//! The provider contract implemented by the iOS and Android adapters.

use std::path::{Path, PathBuf};

use async_trait::async_trait;

use crate::appearance::{Appearance, RuntimeControls};
use crate::domain::{BootOptions, CapabilitySet, CreateOptions, Device, DeviceId, Platform};
use crate::error::SimError;
use crate::location::Location;
use crate::record::Recording;
use crate::resources::{DeviceResources, ResourceEdit, ResourceHost};
use crate::rotate::Rotation;
use crate::shell::ShellCommand;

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

    async fn start_recording(&self, _id: &DeviceId, _out: &Path) -> Result<Recording, SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::Record))
    }

    async fn stop_recording(&self, _id: &DeviceId, _recording: &Recording) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::Record))
    }

    async fn rotate(&self, _device: &Device, _direction: Rotation) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::Rotate))
    }

    async fn set_location(&self, _id: &DeviceId, _location: Location) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::Location))
    }

    async fn clear_location(&self, _id: &DeviceId) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::Location))
    }

    /// The interactive shell command for a booted device. iOS has no shell.
    async fn shell_command(&self, _id: &DeviceId) -> Result<ShellCommand, SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::OpenShell))
    }

    async fn open_url(&self, _id: &DeviceId, _url: &str) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::OpenUrl))
    }

    async fn push(&self, _id: &DeviceId, _bundle_id: &str, _payload: &str) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::Push))
    }

    async fn set_appearance(
        &self,
        _id: &DeviceId,
        _appearance: Appearance,
    ) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::Appearance))
    }

    async fn set_airplane_mode(&self, _id: &DeviceId, _enabled: bool) -> Result<(), SimError> {
        Err(SimError::Unsupported(
            crate::domain::Capability::AirplaneMode,
        ))
    }

    async fn set_clean_status_bar(&self, _id: &DeviceId, _enabled: bool) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::StatusBar))
    }

    /// Read the controls the platform can report. The default reports nothing.
    async fn runtime_controls(&self, _id: &DeviceId) -> Result<RuntimeControls, SimError> {
        Ok(RuntimeControls::default())
    }

    async fn add_media(&self, _id: &DeviceId, _paths: &[PathBuf]) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::AddMedia))
    }

    async fn install(&self, _id: &DeviceId, _path: &Path) -> Result<(), SimError> {
        Err(SimError::Unsupported(crate::domain::Capability::Install))
    }

    /// Android camera mode: none, emulated, virtualscene or webcam0.
    async fn set_camera_mode(&self, _id: &DeviceId, _mode: &str) -> Result<(), SimError> {
        Err(SimError::Unsupported(
            crate::domain::Capability::CameraConfig,
        ))
    }

    /// Android resources for the console card. Platforms without editable
    /// resources return `None`.
    async fn resources(
        &self,
        _id: &DeviceId,
        _host: ResourceHost,
    ) -> Result<Option<DeviceResources>, SimError> {
        Ok(None)
    }

    /// Apply a partial resource edit. The returned value carries the
    /// needs-cold-boot / needs-wipe flags for the console.
    async fn set_resources(
        &self,
        _id: &DeviceId,
        _edit: ResourceEdit,
        _host: ResourceHost,
    ) -> Result<Option<DeviceResources>, SimError> {
        Err(SimError::Unsupported(
            crate::domain::Capability::ResourceEdit,
        ))
    }

    async fn create(&self, options: &CreateOptions) -> Result<DeviceId, SimError>;
}
