//! Commands, events and the provider dispatcher skeleton.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;

use crate::domain::{BootOptions, DeviceId, Platform};
use crate::error::SimError;
use crate::provider::DeviceProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Boot,
    Shutdown,
    Restart,
    Wipe,
    Delete,
    Screenshot,
}

impl fmt::Display for Action {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Boot => "Boot",
            Self::Shutdown => "Shut down",
            Self::Restart => "Restart",
            Self::Wipe => "Wipe",
            Self::Delete => "Delete",
            Self::Screenshot => "Screenshot",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Boot { id: DeviceId, options: BootOptions },
    Shutdown { id: DeviceId },
    Restart { id: DeviceId, options: BootOptions },
    Wipe { id: DeviceId },
    Delete { id: DeviceId },
    Screenshot { id: DeviceId, out: PathBuf },
}

impl Command {
    pub fn id(&self) -> &DeviceId {
        match self {
            Self::Boot { id, .. }
            | Self::Shutdown { id }
            | Self::Restart { id, .. }
            | Self::Wipe { id }
            | Self::Delete { id }
            | Self::Screenshot { id, .. } => id,
        }
    }

    pub fn action(&self) -> Action {
        match self {
            Self::Boot { .. } => Action::Boot,
            Self::Shutdown { .. } => Action::Shutdown,
            Self::Restart { .. } => Action::Restart,
            Self::Wipe { .. } => Action::Wipe,
            Self::Delete { .. } => Action::Delete,
            Self::Screenshot { .. } => Action::Screenshot,
        }
    }
}

#[derive(Debug)]
pub enum Event {
    Started {
        id: DeviceId,
        action: Action,
    },
    Succeeded {
        id: DeviceId,
        action: Action,
    },
    Failed {
        id: DeviceId,
        action: Action,
        error: SimError,
    },
}

/// Routes a command to the provider for the device's platform.
#[derive(Clone)]
pub struct Dispatcher {
    ios: Arc<dyn DeviceProvider>,
    android: Arc<dyn DeviceProvider>,
}

impl Dispatcher {
    pub fn new(ios: Arc<dyn DeviceProvider>, android: Arc<dyn DeviceProvider>) -> Self {
        Self { ios, android }
    }

    /// Execute one command and return its started/result events.
    pub async fn dispatch(&self, command: Command) -> Vec<Event> {
        let id = command.id().clone();
        let action = command.action();
        let provider: &Arc<dyn DeviceProvider> = match id.platform() {
            Platform::Ios => &self.ios,
            Platform::Android => &self.android,
        };

        let started = Event::Started {
            id: id.clone(),
            action,
        };

        let result = match command {
            Command::Boot { options, .. } => provider.boot(&id, options).await,
            Command::Shutdown { .. } => provider.shutdown(&id).await,
            Command::Restart { options, .. } => provider.restart(&id, options).await,
            Command::Wipe { .. } => provider.wipe(&id).await,
            Command::Delete { .. } => provider.delete(&id).await,
            Command::Screenshot { out, .. } => provider.screenshot(&id, &out).await,
        };

        let finished = match result {
            Ok(()) => Event::Succeeded { id, action },
            Err(error) => Event::Failed { id, action, error },
        };

        vec![started, finished]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{Capability, CapabilitySet, Device};
    use async_trait::async_trait;
    use std::path::Path;
    use std::sync::Mutex;

    #[derive(Clone)]
    struct FakeProvider {
        platform: Platform,
        calls: Arc<Mutex<Vec<String>>>,
        fail: bool,
    }

    impl FakeProvider {
        fn new(platform: Platform) -> Self {
            Self {
                platform,
                calls: Arc::new(Mutex::new(Vec::new())),
                fail: false,
            }
        }

        fn record(&self, call: String) {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(call);
            }
        }

        fn result(&self) -> Result<(), SimError> {
            if self.fail {
                Err(SimError::State("fake failure".to_string()))
            } else {
                Ok(())
            }
        }
    }

    #[async_trait]
    impl DeviceProvider for FakeProvider {
        fn platform(&self) -> Platform {
            self.platform
        }

        async fn list(&self) -> Result<Vec<Device>, SimError> {
            Ok(Vec::new())
        }

        fn capabilities(&self, _device: &Device) -> CapabilitySet {
            CapabilitySet::new()
        }

        async fn boot(&self, id: &DeviceId, _options: BootOptions) -> Result<(), SimError> {
            self.record(format!("boot:{id}"));
            self.result()
        }

        async fn shutdown(&self, id: &DeviceId) -> Result<(), SimError> {
            self.record(format!("shutdown:{id}"));
            self.result()
        }

        async fn wipe(&self, id: &DeviceId) -> Result<(), SimError> {
            self.record(format!("wipe:{id}"));
            self.result()
        }

        async fn delete(&self, id: &DeviceId) -> Result<(), SimError> {
            self.record(format!("delete:{id}"));
            self.result()
        }

        async fn screenshot(&self, id: &DeviceId, out: &Path) -> Result<(), SimError> {
            self.record(format!("screenshot:{id}:{}", out.display()));
            self.result()
        }

        async fn create(
            &self,
            _options: &crate::domain::CreateOptions,
        ) -> Result<DeviceId, SimError> {
            Err(SimError::Unsupported(Capability::Boot))
        }
    }

    #[tokio::test]
    async fn routes_to_the_right_provider() {
        let ios = Arc::new(FakeProvider::new(Platform::Ios));
        let android = Arc::new(FakeProvider::new(Platform::Android));
        let dispatcher = Dispatcher::new(ios.clone(), android.clone());

        let id = DeviceId::ios("123E4567-E89B-12D3-A456-426614174000").unwrap();
        let events = dispatcher
            .dispatch(Command::Boot {
                id: id.clone(),
                options: BootOptions::default(),
            })
            .await;

        assert!(matches!(
            events.as_slice(),
            [
                Event::Started {
                    action: Action::Boot,
                    ..
                },
                Event::Succeeded {
                    action: Action::Boot,
                    ..
                }
            ]
        ));
        assert_eq!(ios.calls.lock().unwrap().as_slice(), [format!("boot:{id}")]);
        assert!(android.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn failure_becomes_a_failed_event() {
        let ios = Arc::new(FakeProvider {
            fail: true,
            ..FakeProvider::new(Platform::Ios)
        });
        let android = Arc::new(FakeProvider::new(Platform::Android));
        let dispatcher = Dispatcher::new(ios, android);

        let id = DeviceId::ios("123E4567-E89B-12D3-A456-426614174000").unwrap();
        let events = dispatcher.dispatch(Command::Wipe { id }).await;

        assert!(matches!(
            events.as_slice(),
            [
                Event::Started {
                    action: Action::Wipe,
                    ..
                },
                Event::Failed {
                    action: Action::Wipe,
                    ..
                }
            ]
        ));
    }
}
