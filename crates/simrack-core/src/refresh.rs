//! Adaptive device refresh: filesystem watchers plus visibility-aware polling.
//!
//! The engine is UI-independent. Callers start it with the store and providers
//! they want polled, then drive visibility and stop it through [`Handle`].

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{sleep_until, timeout, Instant};

use crate::domain::{Device, DeviceState};
use crate::provider::DeviceProvider;
use crate::store::Store;

/// Polling and debounce timings. Defaults match the plan: 2 s while a device is
/// booting or booted, 10 s otherwise, 200 ms debounce for watcher bursts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefreshConfig {
    pub active_interval: Duration,
    pub idle_interval: Duration,
    pub debounce: Duration,
}

impl Default for RefreshConfig {
    fn default() -> Self {
        Self {
            active_interval: Duration::from_secs(2),
            idle_interval: Duration::from_secs(10),
            debounce: Duration::from_millis(200),
        }
    }
}

/// A running refresh loop. Dropping the handle also stops the loop.
pub struct Handle {
    visible_tx: watch::Sender<bool>,
    stop_tx: watch::Sender<bool>,
    refresh_tx: mpsc::UnboundedSender<()>,
    task: JoinHandle<()>,
    /// Kept alive for as long as the loop runs.
    _watcher: Option<RecommendedWatcher>,
}

impl Handle {
    /// Pause polling when the window is hidden and resume it when shown.
    pub fn visible(&self, visible: bool) {
        if *self.visible_tx.borrow() != visible {
            let _ = self.visible_tx.send(visible);
        }
    }

    /// Ask for an immediate refresh. Bursts are collapsed by the debounce.
    pub fn request_refresh(&self) {
        let _ = self.refresh_tx.send(());
    }

    /// Stop the loop and wait for it to finish.
    pub async fn stop(self) {
        let _ = self.stop_tx.send(true);
        let _ = self.task.await;
    }
}

/// Builds a refresh loop. Call [`RefreshEngine::start`] inside a tokio runtime.
pub struct RefreshEngine {
    store: Store,
    providers: Vec<Arc<dyn DeviceProvider>>,
    config: RefreshConfig,
}

impl RefreshEngine {
    pub fn new(store: Store, providers: Vec<Arc<dyn DeviceProvider>>) -> Self {
        Self {
            store,
            providers,
            config: RefreshConfig::default(),
        }
    }

    pub fn with_config(mut self, config: RefreshConfig) -> Self {
        self.config = config;
        self
    }

    /// Spawn the loop and install watchers on the iOS simulator plist and the
    /// Android AVD directory. Missing paths are ignored; polling still works.
    pub fn start(self) -> Handle {
        let (visible_tx, visible_rx) = watch::channel(true);
        let (refresh_tx, refresh_rx) = mpsc::unbounded_channel();
        let (stop_tx, stop_rx) = watch::channel(false);

        let watcher = install_watchers(refresh_tx.clone());
        let task = tokio::spawn(run(
            self.providers,
            self.store,
            self.config,
            visible_rx,
            refresh_rx,
            stop_rx,
        ));

        Handle {
            visible_tx,
            stop_tx,
            refresh_tx,
            task,
            _watcher: watcher,
        }
    }
}

async fn run(
    providers: Vec<Arc<dyn DeviceProvider>>,
    store: Store,
    config: RefreshConfig,
    mut visible_rx: watch::Receiver<bool>,
    mut refresh_rx: mpsc::UnboundedReceiver<()>,
    mut stop_rx: watch::Receiver<bool>,
) {
    let mut per_provider = vec![Vec::new(); providers.len()];
    let mut visible = *visible_rx.borrow_and_update();
    let mut tick = if visible {
        refresh(&providers, &store, &mut per_provider).await;
        next_tick(true, store.snapshot().as_slice(), &config)
    } else {
        None
    };

    loop {
        let deadline = async {
            match tick {
                Some(instant) => sleep_until(instant).await,
                None => std::future::pending::<()>().await,
            }
        };

        tokio::select! {
            () = deadline => {
                refresh(&providers, &store, &mut per_provider).await;
                tick = next_tick(visible, store.snapshot().as_slice(), &config);
            }
            Some(()) = refresh_rx.recv() => {
                if visible {
                    debounce(&mut refresh_rx, config.debounce).await;
                    refresh(&providers, &store, &mut per_provider).await;
                    tick = next_tick(visible, store.snapshot().as_slice(), &config);
                }
            }
            changed = visible_rx.changed() => {
                if changed.is_err() {
                    break;
                }
                visible = *visible_rx.borrow_and_update();
                if visible {
                    refresh(&providers, &store, &mut per_provider).await;
                }
                tick = next_tick(visible, store.snapshot().as_slice(), &config);
            }
            _ = stop_rx.changed() => break,
        }
    }
}

/// Refresh every provider. A provider that fails keeps its previous devices so
/// a transient simctl/adb error does not empty the sidebar.
async fn refresh(
    providers: &[Arc<dyn DeviceProvider>],
    store: &Store,
    per_provider: &mut [Vec<Device>],
) {
    for (index, provider) in providers.iter().enumerate() {
        if let Ok(devices) = provider.list().await {
            per_provider[index] = devices;
        }
    }

    let combined: Vec<Device> = per_provider
        .iter()
        .flat_map(|devices| devices.iter().cloned())
        .collect();
    store.apply(combined);
}

fn next_tick(visible: bool, devices: &[Device], config: &RefreshConfig) -> Option<Instant> {
    if !visible {
        return None;
    }

    let active = devices
        .iter()
        .any(|device| matches!(device.state, DeviceState::Booting | DeviceState::Booted));
    let interval = if active {
        config.active_interval
    } else {
        config.idle_interval
    };
    Some(Instant::now() + interval)
}

async fn debounce(refresh_rx: &mut mpsc::UnboundedReceiver<()>, window: Duration) {
    while let Ok(Some(())) = timeout(window, refresh_rx.recv()).await {}
}

fn install_watchers(sender: mpsc::UnboundedSender<()>) -> Option<RecommendedWatcher> {
    let mut watcher =
        notify::recommended_watcher(move |event: Result<notify::Event, notify::Error>| {
            if event.is_ok() {
                let _ = sender.send(());
            }
        })
        .ok()?;

    for (path, mode) in watch_specs() {
        // Missing paths (no Xcode, no AVD directory yet) are not fatal.
        let _ = watcher.watch(&path, mode);
    }
    Some(watcher)
}

fn watch_specs() -> Vec<(PathBuf, RecursiveMode)> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let ios = home.join("Library/Developer/CoreSimulator/Devices/device_set.plist");
    let android = std::env::var_os("ANDROID_AVD_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".android/avd"));

    vec![
        (ios, RecursiveMode::NonRecursive),
        (android, RecursiveMode::Recursive),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    use async_trait::async_trait;

    use crate::domain::{
        BootOptions, Capability, CapabilitySet, CreateOptions, DeviceId, Platform,
    };
    use crate::error::SimError;

    struct StubProvider {
        calls: Arc<AtomicUsize>,
        devices: Arc<Mutex<Vec<Device>>>,
        fail_after: Option<usize>,
    }

    impl StubProvider {
        fn new(devices: Vec<Device>) -> (Self, Arc<AtomicUsize>) {
            let calls = Arc::new(AtomicUsize::new(0));
            (
                Self {
                    calls: Arc::clone(&calls),
                    devices: Arc::new(Mutex::new(devices)),
                    fail_after: None,
                },
                calls,
            )
        }
    }

    #[async_trait]
    impl DeviceProvider for StubProvider {
        fn platform(&self) -> Platform {
            Platform::Android
        }

        async fn list(&self) -> Result<Vec<Device>, SimError> {
            let call = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
            if self.fail_after.is_some_and(|limit| call > limit) {
                return Err(SimError::Timeout);
            }
            Ok(self
                .devices
                .lock()
                .map(|devices| devices.clone())
                .unwrap_or_default())
        }

        fn capabilities(&self, _device: &Device) -> CapabilitySet {
            CapabilitySet::new()
        }

        async fn boot(&self, _id: &DeviceId, _options: BootOptions) -> Result<(), SimError> {
            Err(SimError::Unsupported(Capability::Boot))
        }

        async fn shutdown(&self, _id: &DeviceId) -> Result<(), SimError> {
            Err(SimError::Unsupported(Capability::Shutdown))
        }

        async fn wipe(&self, _id: &DeviceId) -> Result<(), SimError> {
            Err(SimError::Unsupported(Capability::Wipe))
        }

        async fn delete(&self, _id: &DeviceId) -> Result<(), SimError> {
            Err(SimError::Unsupported(Capability::Delete))
        }

        async fn screenshot(&self, _id: &DeviceId, _out: &Path) -> Result<(), SimError> {
            Err(SimError::Unsupported(Capability::Screenshot))
        }

        async fn create(&self, _options: &CreateOptions) -> Result<DeviceId, SimError> {
            Err(SimError::Unsupported(Capability::Boot))
        }
    }

    fn device(name: &str, state: DeviceState) -> Device {
        Device {
            id: DeviceId::android(name).unwrap(),
            platform: Platform::Android,
            name: name.to_string(),
            os_version: "Android 15".to_string(),
            model: "Pixel".to_string(),
            state,
            disk_bytes: None,
            last_used: None,
            pinned: false,
            serial: None,
        }
    }

    async fn settle() {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
    }

    async fn advance(duration: Duration) {
        tokio::time::advance(duration).await;
        settle().await;
    }

    fn call_count(calls: &AtomicUsize) -> usize {
        calls.load(Ordering::SeqCst)
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_polls_booted_devices_every_two_seconds() {
        let store = Store::default();
        let (provider, calls) = StubProvider::new(vec![device("a", DeviceState::Booted)]);
        let handle = RefreshEngine::new(store.clone(), vec![Arc::new(provider)]).start();
        settle().await;

        assert_eq!(call_count(&calls), 1);
        assert_eq!(store.snapshot().len(), 1);

        advance(Duration::from_millis(1_999)).await;
        assert_eq!(call_count(&calls), 1);

        advance(Duration::from_millis(1)).await;
        assert_eq!(call_count(&calls), 2);

        handle.stop().await;
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_polls_idle_devices_every_ten_seconds() {
        let store = Store::default();
        let (provider, calls) = StubProvider::new(vec![device("a", DeviceState::ShutDown)]);
        let handle = RefreshEngine::new(store.clone(), vec![Arc::new(provider)]).start();
        settle().await;

        assert_eq!(call_count(&calls), 1);

        advance(Duration::from_secs(2)).await;
        assert_eq!(
            call_count(&calls),
            1,
            "idle devices wait for the 10 s interval"
        );

        advance(Duration::from_secs(8)).await;
        assert_eq!(call_count(&calls), 2);

        handle.stop().await;
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_pauses_while_hidden_and_resumes_when_visible() {
        let store = Store::default();
        let (provider, calls) = StubProvider::new(vec![device("a", DeviceState::Booted)]);
        let handle = RefreshEngine::new(store.clone(), vec![Arc::new(provider)]).start();
        settle().await;
        assert_eq!(call_count(&calls), 1);

        handle.visible(false);
        settle().await;
        advance(Duration::from_secs(30)).await;
        assert_eq!(call_count(&calls), 1, "hidden windows must not poll");

        handle.visible(true);
        settle().await;
        assert_eq!(
            call_count(&calls),
            2,
            "becoming visible refreshes immediately"
        );

        handle.stop().await;
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_debounce_collapses_bursts() {
        let store = Store::default();
        let (provider, calls) = StubProvider::new(vec![device("a", DeviceState::Booted)]);
        let handle = RefreshEngine::new(store.clone(), vec![Arc::new(provider)]).start();
        settle().await;
        assert_eq!(call_count(&calls), 1);

        for _ in 0..5 {
            handle.request_refresh();
        }
        settle().await;
        assert_eq!(
            call_count(&calls),
            1,
            "requests wait for the debounce window"
        );

        advance(Duration::from_millis(199)).await;
        assert_eq!(call_count(&calls), 1);

        advance(Duration::from_millis(1)).await;
        assert_eq!(
            call_count(&calls),
            2,
            "the whole burst collapses into one refresh"
        );

        handle.stop().await;
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_keeps_devices_when_a_provider_fails() {
        let store = Store::default();
        let (provider, calls) = StubProvider::new(vec![device("a", DeviceState::Booted)]);
        let provider = StubProvider {
            fail_after: Some(1),
            ..provider
        };
        let handle = RefreshEngine::new(store.clone(), vec![Arc::new(provider)]).start();
        settle().await;
        assert_eq!(store.snapshot().len(), 1);

        handle.request_refresh();
        settle().await;
        advance(Duration::from_millis(200)).await;

        assert_eq!(call_count(&calls), 2);
        assert_eq!(
            store.snapshot().len(),
            1,
            "a failed list must not remove the previous devices"
        );

        handle.stop().await;
    }

    #[tokio::test(start_paused = true)]
    async fn refresh_stops_cleanly() {
        let store = Store::default();
        let (provider, calls) = StubProvider::new(vec![device("a", DeviceState::Booted)]);
        let handle = RefreshEngine::new(store.clone(), vec![Arc::new(provider)]).start();
        settle().await;
        assert_eq!(call_count(&calls), 1);

        handle.stop().await;
        advance(Duration::from_secs(30)).await;
        assert_eq!(call_count(&calls), 1, "a stopped engine must not poll");

        assert_eq!(store.snapshot().len(), 1);
    }
}
