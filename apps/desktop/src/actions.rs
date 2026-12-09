//! Lifecycle action controller: one in-flight action per device.

use std::collections::HashSet;

use simrack_core::{BootOptions, Command, DeviceId, Dispatcher};

#[cfg(test)]
use simrack_core::{Event, SimError};

pub struct ActionController {
    dispatcher: Dispatcher,
    confirm_destructive: bool,
    in_flight: HashSet<DeviceId>,
    pending: Option<(DeviceId, String)>,
}

impl ActionController {
    pub fn new(dispatcher: Dispatcher, confirm_destructive: bool) -> Self {
        Self {
            dispatcher,
            confirm_destructive,
            in_flight: HashSet::new(),
            pending: None,
        }
    }

    pub fn dispatcher(&self) -> &Dispatcher {
        &self.dispatcher
    }

    pub fn confirm_destructive(&self) -> bool {
        self.confirm_destructive
    }

    pub fn set_confirm_destructive(&mut self, confirm: bool) {
        self.confirm_destructive = confirm;
    }

    pub fn is_busy(&self, id: &DeviceId) -> bool {
        self.in_flight.contains(id)
    }

    /// Returns false when the device already has an action in flight.
    pub fn try_start(&mut self, id: &DeviceId) -> bool {
        self.in_flight.insert(id.clone())
    }

    pub fn finish(&mut self, id: &DeviceId) {
        self.in_flight.remove(id);
    }

    pub fn set_pending(&mut self, id: DeviceId, action: String) {
        self.pending = Some((id, action));
    }

    pub fn take_pending(&mut self) -> Option<(DeviceId, String)> {
        self.pending.take()
    }

    #[cfg(test)]
    pub async fn run(&self, command: Command) -> Result<(), SimError> {
        let events = self.dispatcher.dispatch(command).await;
        match events.into_iter().last() {
            Some(Event::Succeeded { .. }) => Ok(()),
            Some(Event::Failed { error, .. }) => Err(error),
            _ => Err(SimError::State(
                "the provider returned no command result".to_string(),
            )),
        }
    }
}

/// Map a console key id to a lifecycle command. M4 actions return `None`.
pub fn command_for_action(id: &DeviceId, action: &str) -> Option<Command> {
    let id = id.clone();
    match action {
        "boot" => Some(Command::Boot {
            id,
            options: BootOptions::default(),
        }),
        "cold-boot" => Some(Command::Boot {
            id,
            options: BootOptions {
                cold: true,
                ..BootOptions::default()
            },
        }),
        "shutdown" => Some(Command::Shutdown { id }),
        "restart" => Some(Command::Restart {
            id,
            options: BootOptions::default(),
        }),
        "wipe" => Some(Command::Wipe { id }),
        "delete" => Some(Command::Delete { id }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::Arc;

    use async_trait::async_trait;
    use simrack_core::{
        Capability, CapabilitySet, CreateOptions, Device, DeviceProvider, Platform,
    };
    use slint::ComponentHandle;

    struct TestProvider {
        platform: Platform,
        fail: bool,
    }

    #[async_trait]
    impl DeviceProvider for TestProvider {
        fn platform(&self) -> Platform {
            self.platform
        }

        async fn list(&self) -> Result<Vec<Device>, SimError> {
            Ok(Vec::new())
        }

        fn capabilities(&self, _device: &Device) -> CapabilitySet {
            CapabilitySet::new()
        }

        async fn boot(&self, _id: &DeviceId, _options: BootOptions) -> Result<(), SimError> {
            self.result()
        }

        async fn shutdown(&self, _id: &DeviceId) -> Result<(), SimError> {
            self.result()
        }

        async fn wipe(&self, _id: &DeviceId) -> Result<(), SimError> {
            self.result()
        }

        async fn delete(&self, _id: &DeviceId) -> Result<(), SimError> {
            self.result()
        }

        async fn screenshot(&self, _id: &DeviceId, _out: &Path) -> Result<(), SimError> {
            self.result()
        }

        async fn create(&self, _options: &CreateOptions) -> Result<DeviceId, SimError> {
            Err(SimError::Unsupported(Capability::Boot))
        }
    }

    impl TestProvider {
        fn result(&self) -> Result<(), SimError> {
            if self.fail {
                Err(SimError::State("fake failure".to_string()))
            } else {
                Ok(())
            }
        }
    }

    fn controller(fail: bool) -> ActionController {
        let ios = Arc::new(TestProvider {
            platform: Platform::Ios,
            fail,
        });
        let android = Arc::new(TestProvider {
            platform: Platform::Android,
            fail,
        });
        ActionController::new(Dispatcher::new(ios, android), true)
    }

    fn ios_id() -> DeviceId {
        DeviceId::ios("123E4567-E89B-12D3-A456-426614174000").unwrap()
    }

    #[tokio::test]
    async fn actions_dispatch_success_and_failure() {
        let controller = controller(false);
        controller
            .run(Command::Boot {
                id: ios_id(),
                options: BootOptions::default(),
            })
            .await
            .unwrap();

        let failing = self::controller(true);
        let error = failing
            .run(Command::Wipe { id: ios_id() })
            .await
            .unwrap_err();
        assert!(matches!(error, SimError::State(_)));
    }

    #[test]
    fn actions_double_submit_ignored_until_finish() {
        let mut controller = controller(false);
        let id = ios_id();

        assert!(controller.try_start(&id));
        assert!(!controller.try_start(&id));
        assert!(controller.is_busy(&id));

        controller.finish(&id);
        assert!(!controller.is_busy(&id));
        assert!(controller.try_start(&id));
    }

    #[tokio::test]
    async fn actions_busy_flag_lifecycle() {
        let mut controller = controller(false);
        let id = ios_id();
        assert!(!controller.is_busy(&id));

        assert!(controller.try_start(&id));
        assert!(controller.is_busy(&id));
        controller
            .run(Command::Restart {
                id: id.clone(),
                options: BootOptions::default(),
            })
            .await
            .unwrap();
        controller.finish(&id);
        assert!(!controller.is_busy(&id));
    }

    #[test]
    fn actions_dialog_defaults_to_cancel() {
        i_slint_backend_testing::init_no_event_loop();
        let probe = simrack_ui::DialogProbe::new().unwrap();
        probe.show().unwrap();
        assert!(
            probe.get_cancel_focused(),
            "the dialog must focus Cancel by default"
        );
    }

    #[test]
    fn actions_only_map_lifecycle_ids() {
        for action in ["boot", "cold-boot", "shutdown", "restart", "wipe", "delete"] {
            assert!(command_for_action(&ios_id(), action).is_some(), "{action}");
        }
        for action in ["screenshot", "record", "rotate"] {
            assert!(command_for_action(&ios_id(), action).is_none(), "{action}");
        }
    }

    #[test]
    fn cold_boot_sets_the_cold_flag() {
        let command = command_for_action(&ios_id(), "cold-boot").expect("cold boot command");
        match command {
            Command::Boot { options, .. } => assert!(options.cold),
            other => panic!("expected Boot, got {other:?}"),
        }
    }
}
