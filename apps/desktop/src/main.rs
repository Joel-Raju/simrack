//! SimRack desktop application: window, tokio bridge, config and theme.

mod config;
mod logging;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use simrack_core::{Device, DeviceProvider, RefreshEngine, SimError, Store};
use simrack_proc::RealRunner;
use simrack_ui::console::{console_capabilities, ConsoleModel};
use simrack_ui::sidebar::{SidebarFilter, SidebarModel};
use simrack_ui::MainWindow;
use slint::ComponentHandle;
use tokio::sync::watch;

use crate::config::{resolve_dark, AppPaths, Config};

thread_local! {
    static SIDEBAR: Rc<RefCell<SidebarModel>> = Rc::new(RefCell::new(SidebarModel::new()));
    static CONSOLE: Rc<RefCell<ConsoleModel>> = Rc::new(RefCell::new(ConsoleModel::new()));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let paths = AppPaths::new();
    if !logging::init(&paths.log_dir) {
        eprintln!(
            "warning: could not initialize logging in {}",
            paths.log_dir.display()
        );
    }

    let config = Config::load(&paths.config_file);
    tracing::debug!(
        theme = ?config.theme,
        terminal = ?config.terminal,
        pinned = config.pinned.len(),
        sdk_path = ?config.sdk_path,
        confirm_destructive = config.confirm_destructive,
        reduce_motion = config.reduce_motion,
        "config loaded"
    );

    let dark = resolve_dark(config.theme, config::os_is_dark());

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;

    let providers = providers()?;
    let store = Store::new(Vec::new());
    let updates = store.subscribe();
    let refresh = runtime.block_on(async { RefreshEngine::new(store, providers).start() });

    let ui = MainWindow::new()?;
    ui.set_dark(dark);
    ui.set_status_text("Loading devices…".into());
    ui.set_device_rows(SIDEBAR.with(|model| model.borrow().model()));
    ui.set_console_keys(CONSOLE.with(|model| model.borrow().model()));
    ui.on_search_changed(|query| {
        SIDEBAR.with(|model| model.borrow_mut().set_query(&query));
    });
    ui.on_filter_changed(|filter| {
        SIDEBAR.with(|model| {
            model
                .borrow_mut()
                .set_filter(SidebarFilter::from_index(filter));
        });
    });
    let weak = ui.as_weak();
    ui.on_device_selected(move |id| {
        SIDEBAR.with(|model| model.borrow_mut().select(&id));
        if let Some(ui) = weak.upgrade() {
            refresh_console(&ui);
        }
    });
    ui.on_new_device(|| {
        tracing::debug!("new device requested (wizard lands in M5)");
    });
    ui.on_console_action(|id| {
        tracing::debug!(action = %id, "console action requested (wired in M3-05)");
    });

    let weak = ui.as_weak();
    runtime.spawn(drive_ui(updates, weak, started));

    ui.run()?;

    runtime.block_on(refresh.stop());
    runtime.shutdown_timeout(Duration::from_secs(1));
    Ok(())
}

fn providers() -> Result<Vec<Arc<dyn DeviceProvider>>, SimError> {
    if std::env::var("SIMRACK_FAKE").as_deref() == Ok("1") {
        let (ios, android) = simrack_fixtures::FakeProvider::load()?;
        return Ok(vec![Arc::new(ios), Arc::new(android)]);
    }

    Ok(vec![
        Arc::new(simrack_ios::IosProvider::new(Arc::new(RealRunner))),
        Arc::new(simrack_android::AndroidProvider::from_env(Arc::new(
            RealRunner,
        ))),
    ])
}

async fn drive_ui(
    mut updates: watch::Receiver<Arc<Vec<Device>>>,
    weak: slint::Weak<MainWindow>,
    started: Instant,
) {
    let mut logged_interactive = false;

    loop {
        let devices = updates.borrow_and_update().clone();
        let log_now = !logged_interactive && !devices.is_empty();
        if log_now {
            logged_interactive = true;
        }

        let (applied_tx, applied_rx) = tokio::sync::oneshot::channel();
        let weak = weak.clone();
        let devices = devices.clone();
        let result = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                update_ui(&ui, &devices);
                let _ = applied_tx.send(());
            }
        });
        if result.is_err() {
            break;
        }

        // Log from the runtime, not the UI thread, once data has been applied.
        if log_now && applied_rx.await.is_ok() {
            tracing::info!(
                elapsed_ms = started.elapsed().as_millis() as u64,
                "interactive"
            );
        }

        if updates.changed().await.is_err() {
            break;
        }
    }
}

fn update_ui(ui: &MainWindow, devices: &[Device]) {
    let count = devices.len();
    ui.set_device_count(i32::try_from(count).unwrap_or(i32::MAX));
    ui.set_status_text(
        match count {
            0 => "No devices yet".to_string(),
            1 => "1 device".to_string(),
            count => format!("{count} devices"),
        }
        .into(),
    );

    SIDEBAR.with(|model| {
        let mut model = model.borrow_mut();
        model.set_devices(devices);
        ui.set_selected_id(model.selected_id().unwrap_or_default().into());
    });
    refresh_console(ui);
}

fn refresh_console(ui: &MainWindow) {
    let selected = SIDEBAR.with(|model| model.borrow().selected_device());
    let capabilities = selected
        .as_ref()
        .map(|device| console_capabilities(device.platform))
        .unwrap_or_default();

    CONSOLE.with(|console| {
        let mut console = console.borrow_mut();
        console.update(selected.as_ref(), &capabilities);
        ui.set_console_eyebrow(console.eyebrow().into());
        ui.set_console_name(console.name().into());
        ui.set_console_caption(console.caption().into());
    });
}
