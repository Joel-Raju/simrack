//! SimRack desktop application: window, tokio bridge, config and theme.

mod actions;
mod config;
mod logging;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use simrack_core::appearance::{Appearance, RuntimeControls};
use simrack_core::location::{Location, SavedSpot};
use simrack_core::media::{self, FileKind};
use simrack_core::openurl;
use simrack_core::record::{self, RecordMachine, Recording};
use simrack_core::rotate::{
    rotation_from_action, Rotation, ACCESSIBILITY_EXPLAINER, FOCUS_WARNING,
};
use simrack_core::screenshot;
use simrack_core::shell::Terminal;
use simrack_core::{
    Command, Device, DeviceId, DeviceProvider, DeviceState, Dispatcher, Handle as RefreshHandle,
    Platform, RefreshEngine, SimError, Store,
};
use simrack_proc::{RealRunner, ToolCommand, ToolRunner};
use simrack_ui::console::{console_capabilities, ConsoleModel};
use simrack_ui::palette::PaletteModel;
use simrack_ui::sidebar::{SidebarFilter, SidebarModel};
use simrack_ui::{MainWindow, SavedSpotRow};
use slint::ComponentHandle;
use tokio::runtime::Handle;
use tokio::sync::watch;

use crate::actions::{command_for_action, ActionController};
use crate::config::{resolve_dark, AppPaths, Config};

thread_local! {
    static SIDEBAR: Rc<RefCell<SidebarModel>> = Rc::new(RefCell::new(SidebarModel::new()));
    static CONSOLE: Rc<RefCell<ConsoleModel>> = Rc::new(RefCell::new(ConsoleModel::new()));
    static PALETTE: Rc<RefCell<PaletteModel>> = Rc::new(RefCell::new(PaletteModel::new()));
    static ACTIONS: RefCell<Option<ActionController>> = const { RefCell::new(None) };
    static REFRESH: RefCell<Option<RefreshHandle>> = const { RefCell::new(None) };
    static LAST_SCREENSHOT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static PROVIDERS: RefCell<Option<Providers>> = const { RefCell::new(None) };
    static RECORDINGS: RefCell<HashMap<DeviceId, ActiveRecording>> = RefCell::new(HashMap::new());
    static IOS_ROTATE_OPT_IN: Cell<bool> = const { Cell::new(false) };
    static DIALOG_INTENT: RefCell<Option<DialogIntent>> = const { RefCell::new(None) };
    static CONFIG: RefCell<Option<Config>> = const { RefCell::new(None) };
    static CONFIG_PATH: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static RUNTIME_STATE: RefCell<HashMap<DeviceId, RuntimeControls>> =
        RefCell::new(HashMap::new());
    static CAMERA_STATE: RefCell<HashMap<DeviceId, String>> = RefCell::new(HashMap::new());
}

enum DialogIntent {
    EnableIosRotate(Device, Rotation),
    OpenAccessibility,
}

/// Slint's `Window.icon` is a no-op on macOS; set the Dock icon through AppKit.
#[cfg(target_os = "macos")]
fn set_macos_dock_icon() {
    use objc2::AnyThread;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(include_bytes!(
        "../../../crates/simrack-ui/ui/assets/app-icon.png"
    ));
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        tracing::warn!("could not decode the app icon");
        return;
    };
    let app = NSApplication::sharedApplication(main_thread);
    // SAFETY: AppKit runs on the main thread and this runs before the event loop.
    unsafe { app.setApplicationIconImage(Some(&image)) };
}

#[cfg(not(target_os = "macos"))]
fn set_macos_dock_icon() {}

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
    CONFIG.with(|slot| *slot.borrow_mut() = Some(config.clone()));
    CONFIG_PATH.with(|slot| *slot.borrow_mut() = Some(paths.config_file.clone()));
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
    let reduce_motion = config
        .reduce_motion
        .unwrap_or_else(config::os_reduce_motion);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;

    let providers = Providers::from_env()?;
    PROVIDERS.with(|slot| *slot.borrow_mut() = Some(providers.clone()));
    let dispatcher = Dispatcher::new(providers.ios.clone(), providers.android.clone());
    ACTIONS.with(|slot| {
        *slot.borrow_mut() = Some(ActionController::new(
            dispatcher,
            config.confirm_destructive,
        ));
    });

    let store = Store::new(Vec::new());
    let updates = store.subscribe();
    let refresh = runtime.block_on(async { RefreshEngine::new(store, providers.all()).start() });
    REFRESH.with(|slot| *slot.borrow_mut() = Some(refresh));
    let handle = runtime.handle().clone();

    let ui = MainWindow::new()?;
    set_macos_dock_icon();
    ui.set_dark(dark);
    ui.set_reduced_motion(reduce_motion);
    ui.set_status_text("Loading devices…".into());
    ui.set_device_rows(SIDEBAR.with(|model| model.borrow().model()));
    ui.set_console_keys(CONSOLE.with(|model| model.borrow().model()));
    ui.set_palette_rows(PALETTE.with(|model| model.borrow().model()));
    ui.set_location_spots(saved_spot_model(&config.saved_spots));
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
    let load_handle = handle.clone();
    ui.on_device_selected(move |id| {
        SIDEBAR.with(|model| model.borrow_mut().select(&id));
        if let Some(ui) = weak.upgrade() {
            apply_sidebar_selection(&ui);
            load_runtime_controls_for_selection(&ui, &load_handle);
        }
    });

    let weak = ui.as_weak();
    let load_handle = handle.clone();
    ui.on_next_device(move || {
        SIDEBAR.with(|model| {
            let _ = model.borrow_mut().select_next();
        });
        if let Some(ui) = weak.upgrade() {
            apply_sidebar_selection(&ui);
            load_runtime_controls_for_selection(&ui, &load_handle);
        }
    });

    let weak = ui.as_weak();
    let load_handle = handle.clone();
    ui.on_previous_device(move || {
        SIDEBAR.with(|model| {
            let _ = model.borrow_mut().select_previous();
        });
        if let Some(ui) = weak.upgrade() {
            apply_sidebar_selection(&ui);
            load_runtime_controls_for_selection(&ui, &load_handle);
        }
    });
    ui.on_new_device(|| {
        tracing::debug!("new device requested (wizard lands in M5)");
    });

    let weak = ui.as_weak();
    ui.on_palette_opened(move || {
        PALETTE.with(|palette| palette.borrow_mut().set_query(""));
        if let Some(ui) = weak.upgrade() {
            ui.set_palette_query("".into());
            ui.set_palette_index(0);
        }
    });

    let weak = ui.as_weak();
    ui.on_palette_query_changed(move |query| {
        PALETTE.with(|palette| palette.borrow_mut().set_query(&query));
        if let Some(ui) = weak.upgrade() {
            ui.set_palette_index(0);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_palette_item_chosen(move |key| {
        PALETTE.with(|palette| palette.borrow_mut().record_recent(&key));

        if let Some(id) = key.strip_prefix("device:") {
            SIDEBAR.with(|model| model.borrow_mut().select(id));
            if let Some(ui) = weak.upgrade() {
                apply_sidebar_selection(&ui);
                load_runtime_controls_for_selection(&ui, &action_handle);
                ui.set_palette_query("".into());
                ui.set_palette_index(0);
            }
        } else if let Some(action) = key.strip_prefix("action:") {
            if let Some(ui) = weak.upgrade() {
                handle_action(&ui, action, &action_handle);
            }
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_console_action(move |action| {
        if let Some(ui) = weak.upgrade() {
            handle_action(&ui, action.as_str(), &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_location_set(move |latitude, longitude| {
        if let Some(ui) = weak.upgrade() {
            execute_location(&ui, latitude.as_str(), longitude.as_str(), &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_location_clear(move || {
        if let Some(ui) = weak.upgrade() {
            execute_clear_location(&ui, &action_handle);
        }
    });

    let weak = ui.as_weak();
    ui.on_location_spot_chosen(move |name| {
        if let Some(ui) = weak.upgrade() {
            choose_saved_spot(&ui, name.as_str());
        }
    });

    let weak = ui.as_weak();
    let config_handle = handle.clone();
    ui.on_location_spot_remove(move |name| {
        if let Some(ui) = weak.upgrade() {
            remove_saved_spot(&ui, name.as_str(), &config_handle);
        }
    });

    let weak = ui.as_weak();
    let config_handle = handle.clone();
    ui.on_location_spot_save(move |name, latitude, longitude| {
        if let Some(ui) = weak.upgrade() {
            save_saved_spot(
                &ui,
                name.as_str(),
                latitude.as_str(),
                longitude.as_str(),
                &config_handle,
            );
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_open_url(move |url| {
        if let Some(ui) = weak.upgrade() {
            execute_open_url(&ui, url.as_str(), &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_send_push(move |bundle_id, payload| {
        if let Some(ui) = weak.upgrade() {
            execute_push(&ui, bundle_id.as_str(), payload.as_str(), &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_set_dark_mode(move |dark| {
        if let Some(ui) = weak.upgrade() {
            execute_appearance(&ui, dark, &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_set_airplane_mode(move |enabled| {
        if let Some(ui) = weak.upgrade() {
            execute_airplane_mode(&ui, enabled, &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_set_clean_status_bar(move |enabled| {
        if let Some(ui) = weak.upgrade() {
            execute_clean_status_bar(&ui, enabled, &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_choose_file(move || {
        if let Some(ui) = weak.upgrade() {
            execute_choose_file(&ui, &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_set_camera_mode(move |mode| {
        if let Some(ui) = weak.upgrade() {
            execute_camera_mode(&ui, mode.as_str(), &action_handle);
        }
    });

    let weak = ui.as_weak();
    let action_handle = handle.clone();
    ui.on_dialog_confirmed(move || {
        let intent = DIALOG_INTENT.with(|slot| slot.borrow_mut().take());
        if let Some(intent) = intent {
            match intent {
                DialogIntent::EnableIosRotate(device, direction) => {
                    IOS_ROTATE_OPT_IN.with(|flag| flag.set(true));
                    if let Some(ui) = weak.upgrade() {
                        PALETTE.with(|palette| palette.borrow_mut().set_ios_rotate(true));
                        refresh_console(&ui);
                        execute_rotate(&ui, device, direction, &action_handle);
                    }
                }
                DialogIntent::OpenAccessibility => {
                    let handle = action_handle.clone();
                    handle.spawn(async move {
                        let _ = RealRunner
                            .run(ToolCommand::new("open").arg(
                                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                            ))
                            .await;
                    });
                }
            }
            return;
        }

        let pending = ACTIONS.with(|slot| {
            slot.borrow_mut()
                .as_mut()
                .and_then(|controller| controller.take_pending())
        });
        if let (Some(ui), Some((id, action))) = (weak.upgrade(), pending) {
            if let Some(device) = SIDEBAR
                .with(|model| model.borrow().selected_device())
                .filter(|device| device.id == id)
            {
                execute_action(&ui, device, &action, &action_handle);
            }
        }
    });
    ui.on_dialog_cancelled(|| {
        DIALOG_INTENT.with(|slot| {
            *slot.borrow_mut() = None;
        });
        ACTIONS.with(|slot| {
            if let Some(controller) = slot.borrow_mut().as_mut() {
                controller.take_pending();
            }
        });
    });

    let reveal_handle = handle.clone();
    ui.on_toast_reveal(move || {
        let path = LAST_SCREENSHOT.with(|slot| slot.borrow().clone());
        if let Some(path) = path {
            let handle = reveal_handle.clone();
            handle.spawn(async move {
                let _ = RealRunner
                    .run(ToolCommand::new("open").arg("-R").arg(path))
                    .await;
            });
        }
    });

    let weak = ui.as_weak();
    ui.on_toast_details_open(move || {
        if let Some(ui) = weak.upgrade() {
            ui.set_details_text(ui.get_toast_details());
            ui.set_details_open(true);
        }
    });

    let weak = ui.as_weak();
    runtime.spawn(drive_ui(updates, weak, started));

    slint::Timer::single_shot(Duration::from_millis(150), set_macos_dock_icon);
    ui.run()?;

    let recordings: Vec<_> = RECORDINGS.with(|slot| slot.borrow_mut().drain().collect());
    for (id, mut active) in recordings {
        active.active.store(false, Ordering::SeqCst);
        if let Ok(true) = active.machine.quit() {
            if let Some(provider) = PROVIDERS.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .map(|providers| providers.for_id(&id).clone())
            }) {
                let _ = runtime.block_on(provider.stop_recording(&id, &active.recording));
            }
        }
    }

    if let Some(refresh) = REFRESH.with(|slot| slot.borrow_mut().take()) {
        runtime.block_on(refresh.stop());
    }
    runtime.shutdown_timeout(Duration::from_secs(1));
    Ok(())
}

struct ActiveRecording {
    recording: Recording,
    machine: RecordMachine,
    started: Instant,
    active: Arc<AtomicBool>,
}

#[derive(Clone)]
struct Providers {
    ios: Arc<dyn DeviceProvider>,
    android: Arc<dyn DeviceProvider>,
}

impl Providers {
    fn from_env() -> Result<Self, SimError> {
        if std::env::var("SIMRACK_FAKE").as_deref() == Ok("1") {
            let (ios, android) = simrack_fixtures::FakeProvider::load()?;
            return Ok(Self {
                ios: Arc::new(ios),
                android: Arc::new(android),
            });
        }

        Ok(Self {
            ios: Arc::new(simrack_ios::IosProvider::new(Arc::new(RealRunner))),
            android: Arc::new(simrack_android::AndroidProvider::from_env(Arc::new(
                RealRunner,
            ))),
        })
    }

    fn all(&self) -> Vec<Arc<dyn DeviceProvider>> {
        vec![self.ios.clone(), self.android.clone()]
    }

    fn for_id(&self, id: &DeviceId) -> &Arc<dyn DeviceProvider> {
        match id.platform() {
            simrack_core::Platform::Ios => &self.ios,
            simrack_core::Platform::Android => &self.android,
        }
    }
}

fn handle_action(ui: &MainWindow, action: &str, handle: &Handle) {
    let Some(device) = SIDEBAR.with(|model| model.borrow().selected_device()) else {
        return;
    };

    tracing::info!(action, id = %device.id, state = ?device.state, "console action");

    if ACTIONS.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|controller| controller.is_busy(&device.id))
    }) {
        tracing::warn!("console action ignored: device already busy");
        return;
    }

    if action == "record" {
        toggle_recording(ui, device, handle);
        return;
    }

    if action == "screenshot" {
        execute_screenshot(ui, device, handle);
        return;
    }

    if let Some(direction) = rotation_from_action(action) {
        request_rotate(ui, device, direction, handle);
        return;
    }

    if action == "shell" {
        open_shell(ui, device, handle);
        return;
    }

    if command_for_action(&device.id, action).is_none() {
        show_toast(
            ui,
            format!("{action} arrives in M4"),
            "Runtime controls are the next milestone.",
            "",
        );
        return;
    }

    let confirm_destructive = ACTIONS.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_some_and(|controller| controller.confirm_destructive())
    });
    let needs_confirmation = action == "delete" || (action == "wipe" && confirm_destructive);

    if needs_confirmation {
        open_confirm_dialog(ui, &device, action);
    } else {
        execute_action(ui, device, action, handle);
    }
}

fn open_confirm_dialog(ui: &MainWindow, device: &Device, action: &str) {
    let wipe = action == "wipe";
    let disk = device
        .disk_bytes
        .map(|bytes| format!(" · {}", format_disk(bytes)))
        .unwrap_or_default();
    let consequence = if wipe {
        "This erases app data and cannot be undone."
    } else {
        "This removes the device and its data."
    };

    ui.set_dialog_title(
        format!("{} {}?", if wipe { "Wipe" } else { "Delete" }, device.name).into(),
    );
    ui.set_dialog_message(format!("{}{}\n\n{consequence}", device.os_version, disk).into());
    ui.set_dialog_confirm_label((if wipe { "Wipe" } else { "Delete" }).into());
    ui.set_dialog_destructive(true);
    ui.set_dialog_open(true);
    ACTIONS.with(|slot| {
        if let Some(controller) = slot.borrow_mut().as_mut() {
            controller.set_pending(device.id.clone(), action.to_string());
        }
    });
}

fn execute_action(ui: &MainWindow, device: Device, action: &str, handle: &Handle) {
    let id = device.id.clone();
    let dispatcher = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller
            .try_start(&id)
            .then(|| controller.dispatcher().clone())
    });
    let Some(dispatcher) = dispatcher else {
        return;
    };
    let Some(command) = command_for_action(&id, action) else {
        ACTIONS.with(|slot| {
            if let Some(controller) = slot.borrow_mut().as_mut() {
                controller.finish(&id);
            }
        });
        return;
    };

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some(action)));
    let weak = ui.as_weak();
    let name = device.name.clone();
    let action = action.to_string();

    handle.spawn(async move {
        let events = dispatcher.dispatch(command).await;
        let result = match events.into_iter().last() {
            Some(simrack_core::Event::Succeeded { .. }) => Ok(()),
            Some(simrack_core::Event::Failed { error, .. }) => Err(error),
            _ => Err(SimError::State(
                "the provider returned no command result".to_string(),
            )),
        };

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));
                REFRESH.with(|slot| {
                    if let Some(refresh) = slot.borrow().as_ref() {
                        refresh.request_refresh();
                    }
                });

                match result {
                    Ok(()) => show_toast(&ui, format!("{} {}", past_tense(&action), name), "", ""),
                    Err(error) => {
                        tracing::warn!(%error, "screenshot failed");
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn show_toast(ui: &MainWindow, message: String, fix: &str, details: &str) {
    ui.set_toast_message(message.into());
    ui.set_toast_fix(fix.into());
    ui.set_toast_details(details.into());
    ui.set_toast_can_reveal(false);
    ui.set_toast_visible(true);
}

fn toggle_recording(ui: &MainWindow, device: Device, handle: &Handle) {
    let id = device.id.clone();

    if let Some(active) = RECORDINGS.with(|slot| slot.borrow_mut().remove(&id)) {
        active.active.store(false, Ordering::SeqCst);
        let mut machine = active.machine;
        let _ = machine.stop();
        let provider = PROVIDERS.with(|slot| {
            slot.borrow()
                .as_ref()
                .map(|providers| providers.for_id(&id).clone())
        });
        let Some(provider) = provider else {
            return;
        };

        CONSOLE.with(|console| {
            console
                .borrow_mut()
                .set_recording(Some(active.started.elapsed()));
        });
        let weak = ui.as_weak();
        let recording = active.recording.clone();
        let stop_id = id.clone();
        handle.spawn(async move {
            let result = provider.stop_recording(&stop_id, &recording).await;
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    CONSOLE.with(|console| console.borrow_mut().set_recording(None));
                    match result {
                        Ok(()) => {
                            LAST_SCREENSHOT
                                .with(|slot| *slot.borrow_mut() = Some(recording.out.clone()));
                            show_toast(&ui, "Recording saved".to_string(), "", "");
                            ui.set_toast_can_reveal(true);
                        }
                        Err(error) => {
                            let details = match &error {
                                SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                                _ => error.to_string(),
                            };
                            show_toast(
                                &ui,
                                error.user_message(),
                                &error.fix_hint().unwrap_or_default(),
                                &details,
                            );
                        }
                    }
                }
            });
        });
        return;
    }

    if device.state != DeviceState::Booted {
        show_toast(ui, "Boot the device before recording".to_string(), "", "");
        return;
    }

    let path = match recording_path(&device.name) {
        Ok(path) => path,
        Err(error) => {
            show_toast(ui, error, "", "");
            return;
        }
    };
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&device.id).clone())
    });
    let Some(provider) = provider else {
        return;
    };
    if !ACTIONS.with(|slot| {
        slot.borrow_mut()
            .as_mut()
            .is_some_and(|controller| controller.try_start(&id))
    }) {
        return;
    }

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some("record")));
    let weak = ui.as_weak();
    let ticker_handle = handle.clone();
    let ticker_active = Arc::new(AtomicBool::new(true));
    let ticker_flag = Arc::clone(&ticker_active);
    let started = Instant::now();
    let start_id = id.clone();

    handle.spawn(async move {
        let result = provider.start_recording(&start_id, &path).await;
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&start_id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));

                match result {
                    Ok(recording) => {
                        let mut machine = RecordMachine::new();
                        let _ = machine.start();
                        RECORDINGS.with(|slot| {
                            slot.borrow_mut().insert(
                                start_id.clone(),
                                ActiveRecording {
                                    recording,
                                    machine,
                                    started,
                                    active: Arc::clone(&ticker_flag),
                                },
                            );
                        });
                        CONSOLE.with(|console| {
                            console.borrow_mut().set_recording(Some(Duration::ZERO));
                        });
                        show_toast(&ui, "Recording started".to_string(), "", "");
                        let weak = ui.as_weak();
                        ticker_handle.spawn(record_ticker(start_id, ticker_flag, weak));
                    }
                    Err(error) => {
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

async fn record_ticker(id: DeviceId, active: Arc<AtomicBool>, weak: slint::Weak<MainWindow>) {
    let mut interval = tokio::time::interval(Duration::from_secs(1));
    let mut warned = false;
    loop {
        interval.tick().await;
        if !active.load(Ordering::SeqCst) {
            break;
        }
        let elapsed = RECORDINGS.with(|slot| {
            slot.borrow()
                .get(&id)
                .map(|recording| recording.started.elapsed())
        });
        let Some(elapsed) = elapsed else {
            break;
        };
        let warn = !warned
            && id.platform() == simrack_core::Platform::Android
            && elapsed >= Duration::from_secs(170);
        if warn {
            warned = true;
        }
        let weak = weak.clone();
        if slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                CONSOLE.with(|console| {
                    console.borrow_mut().set_recording(Some(elapsed));
                });
                if warn {
                    show_toast(
                        &ui,
                        "Android recordings stop at 3 minutes".to_string(),
                        "Stop now to finalize the file.",
                        "",
                    );
                }
            }
        })
        .is_err()
        {
            break;
        }
    }
}

fn recording_path(device_name: &str) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_string())?;
    let directory = record::default_directory(&home);
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create recording directory: {error}"))?;
    Ok(record::output_path(
        &directory,
        device_name,
        screenshot::now(),
    ))
}

fn request_rotate(ui: &MainWindow, device: Device, direction: Rotation, handle: &Handle) {
    if device.state != DeviceState::Booted {
        show_toast(ui, "Boot the device before rotating".to_string(), "", "");
        return;
    }

    if device.platform == Platform::Ios {
        if !simrack_ios::accessibility_trusted() {
            open_accessibility_dialog(ui);
            return;
        }
        if !IOS_ROTATE_OPT_IN.with(|flag| flag.get()) {
            open_rotate_optin_dialog(ui, device, direction);
            return;
        }
    }

    execute_rotate(ui, device, direction, handle);
}

fn open_rotate_optin_dialog(ui: &MainWindow, device: Device, direction: Rotation) {
    DIALOG_INTENT.with(|slot| {
        *slot.borrow_mut() = Some(DialogIntent::EnableIosRotate(device, direction));
    });
    ui.set_dialog_title("Enable iOS rotation?".into());
    ui.set_dialog_message(
        format!(
            "{FOCUS_WARNING}\n\n\
             Rotation selects the simulator in DeviceHub and sends a rotation keystroke \
             using macOS Accessibility. This opt-in lasts until SimRack is relaunched."
        )
        .into(),
    );
    ui.set_dialog_confirm_label("Enable & rotate".into());
    ui.set_dialog_destructive(false);
    ui.set_dialog_open(true);
}

fn open_accessibility_dialog(ui: &MainWindow) {
    DIALOG_INTENT.with(|slot| {
        *slot.borrow_mut() = Some(DialogIntent::OpenAccessibility);
    });
    ui.set_dialog_title("Accessibility permission required".into());
    ui.set_dialog_message(ACCESSIBILITY_EXPLAINER.into());
    ui.set_dialog_confirm_label("Open Settings".into());
    ui.set_dialog_destructive(false);
    ui.set_dialog_open(true);
}

fn saved_spot_model(spots: &[SavedSpot]) -> slint::ModelRc<SavedSpotRow> {
    let rows: Vec<SavedSpotRow> = spots
        .iter()
        .map(|spot| SavedSpotRow {
            name: spot.name.clone().into(),
            latitude: format!("{:.4}", spot.latitude).into(),
            longitude: format!("{:.4}", spot.longitude).into(),
        })
        .collect();
    slint::ModelRc::from(Rc::new(slint::VecModel::from(rows)))
}

fn parse_location(latitude: &str, longitude: &str) -> Result<Location, String> {
    let latitude = latitude.trim();
    let longitude = longitude.trim();
    let lat = latitude
        .parse::<f64>()
        .map_err(|_| format!("Invalid latitude: {latitude}"))?;
    let lon = longitude
        .parse::<f64>()
        .map_err(|_| format!("Invalid longitude: {longitude}"))?;
    Location::new(lat, lon).map_err(|error| error.user_message())
}

fn selected_device() -> Option<Device> {
    SIDEBAR.with(|model| model.borrow().selected_device())
}

fn refresh_saved_spots(ui: &MainWindow) {
    let spots = CONFIG.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|config| config.saved_spots.clone())
            .unwrap_or_default()
    });
    ui.set_location_spots(saved_spot_model(&spots));
}

fn persist_config(handle: &Handle) {
    let config = CONFIG.with(|slot| slot.borrow().clone());
    let path = CONFIG_PATH.with(|slot| slot.borrow().clone());
    if let (Some(config), Some(path)) = (config, path) {
        handle.spawn_blocking(move || {
            if let Err(error) = config.save(&path) {
                tracing::warn!(%error, "could not save config");
            }
        });
    }
}

fn execute_location(ui: &MainWindow, latitude: &str, longitude: &str, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.state != DeviceState::Booted {
        show_toast(
            ui,
            "Boot the device before setting a location".to_string(),
            "",
            "",
        );
        return;
    }
    let location = match parse_location(latitude, longitude) {
        Ok(location) => location,
        Err(message) => {
            show_toast(
                ui,
                message,
                "Use decimal degrees, e.g. 37.8199, -122.4783.",
                "",
            );
            return;
        }
    };

    let id = device.id.clone();
    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some("location")));
    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = provider.set_location(&id, location).await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));
                REFRESH.with(|slot| {
                    if let Some(refresh) = slot.borrow().as_ref() {
                        refresh.request_refresh();
                    }
                });

                match result {
                    Ok(()) => show_toast(&ui, format!("Location set to {location}"), "", ""),
                    Err(error) => {
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn execute_clear_location(ui: &MainWindow, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.state != DeviceState::Booted {
        show_toast(
            ui,
            "Boot the device before clearing its location".to_string(),
            "",
            "",
        );
        return;
    }

    let id = device.id.clone();
    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some("location")));
    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = provider.clear_location(&id).await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));
                REFRESH.with(|slot| {
                    if let Some(refresh) = slot.borrow().as_ref() {
                        refresh.request_refresh();
                    }
                });

                match result {
                    Ok(()) => show_toast(&ui, "Location cleared".to_string(), "", ""),
                    Err(error) => {
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn choose_saved_spot(ui: &MainWindow, name: &str) {
    let spot = CONFIG.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|config| config.saved_spots.iter().find(|spot| spot.name == name))
            .cloned()
    });
    if let Some(spot) = spot {
        ui.set_location_latitude(spot.latitude.to_string().into());
        ui.set_location_longitude(spot.longitude.to_string().into());
        show_toast(
            ui,
            format!("Loaded {}", spot.name),
            "Press Set location to apply it.",
            "",
        );
    }
}

fn remove_saved_spot(ui: &MainWindow, name: &str, handle: &Handle) {
    let removed = CONFIG.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(config) = slot.as_mut() else {
            return false;
        };
        let before = config.saved_spots.len();
        config.saved_spots.retain(|spot| spot.name != name);
        config.saved_spots.len() != before
    });

    if removed {
        refresh_saved_spots(ui);
        persist_config(handle);
        show_toast(ui, format!("Removed {name}"), "", "");
    }
}

fn save_saved_spot(ui: &MainWindow, name: &str, latitude: &str, longitude: &str, handle: &Handle) {
    let name = name.trim();
    if name.is_empty() {
        show_toast(
            ui,
            "Name the spot first".to_string(),
            "Enter a name, then press Save spot.",
            "",
        );
        return;
    }
    let location = match parse_location(latitude, longitude) {
        Ok(location) => location,
        Err(message) => {
            show_toast(
                ui,
                message,
                "Use decimal degrees, e.g. 37.8199, -122.4783.",
                "",
            );
            return;
        }
    };

    CONFIG.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(config) = slot.as_mut() else {
            return;
        };
        if let Some(existing) = config.saved_spots.iter_mut().find(|spot| spot.name == name) {
            existing.latitude = location.latitude;
            existing.longitude = location.longitude;
        } else {
            config
                .saved_spots
                .push(SavedSpot::new(name, location.latitude, location.longitude));
        }
    });
    refresh_saved_spots(ui);
    persist_config(handle);
    show_toast(ui, format!("Saved {name}"), "", "");
}

fn execute_appearance(ui: &MainWindow, dark: bool, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.state != DeviceState::Booted {
        ui.set_appearance_dark(!dark);
        show_toast(
            ui,
            "Boot the device before changing appearance".to_string(),
            "",
            "",
        );
        return;
    }

    let id = device.id.clone();
    let previous = RUNTIME_STATE.with(|map| {
        map.borrow()
            .get(&id)
            .and_then(|controls| controls.dark)
            .unwrap_or(!dark)
    });
    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = provider
            .set_appearance(&id, Appearance::from_dark(dark))
            .await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                match result {
                    Ok(()) => {
                        RUNTIME_STATE.with(|map| {
                            map.borrow_mut().entry(id.clone()).or_default().dark = Some(dark);
                        });
                        show_toast(
                            &ui,
                            format!("Dark mode {}", if dark { "on" } else { "off" }),
                            "",
                            "",
                        );
                    }
                    Err(error) => {
                        ui.set_appearance_dark(previous);
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            "",
                        );
                    }
                }
            }
        });
    });
}

fn execute_airplane_mode(ui: &MainWindow, enabled: bool, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.state != DeviceState::Booted {
        ui.set_airplane_mode(!enabled);
        show_toast(
            ui,
            "Boot the device before changing airplane mode".to_string(),
            "",
            "",
        );
        return;
    }

    let id = device.id.clone();
    let previous = RUNTIME_STATE.with(|map| {
        map.borrow()
            .get(&id)
            .and_then(|controls| controls.airplane)
            .unwrap_or(!enabled)
    });
    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = provider.set_airplane_mode(&id, enabled).await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                match result {
                    Ok(()) => {
                        RUNTIME_STATE.with(|map| {
                            map.borrow_mut().entry(id.clone()).or_default().airplane =
                                Some(enabled);
                        });
                        show_toast(
                            &ui,
                            format!("Airplane mode {}", if enabled { "on" } else { "off" }),
                            "",
                            "",
                        );
                    }
                    Err(error) => {
                        ui.set_airplane_mode(previous);
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            "",
                        );
                    }
                }
            }
        });
    });
}

fn execute_clean_status_bar(ui: &MainWindow, enabled: bool, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.state != DeviceState::Booted {
        ui.set_clean_status_bar(!enabled);
        show_toast(
            ui,
            "Boot the device before changing the status bar".to_string(),
            "",
            "",
        );
        return;
    }

    let id = device.id.clone();
    let previous = RUNTIME_STATE.with(|map| {
        map.borrow()
            .get(&id)
            .and_then(|controls| controls.clean_status_bar)
            .unwrap_or(!enabled)
    });
    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = provider.set_clean_status_bar(&id, enabled).await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                match result {
                    Ok(()) => {
                        RUNTIME_STATE.with(|map| {
                            map.borrow_mut()
                                .entry(id.clone())
                                .or_default()
                                .clean_status_bar = Some(enabled);
                        });
                        show_toast(
                            &ui,
                            format!("Clean status bar {}", if enabled { "on" } else { "off" }),
                            "",
                            "",
                        );
                    }
                    Err(error) => {
                        ui.set_clean_status_bar(previous);
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            "",
                        );
                    }
                }
            }
        });
    });
}

fn load_runtime_controls_for_selection(ui: &MainWindow, handle: &Handle) {
    let id = SIDEBAR.with(|model| model.borrow().selected_device().map(|device| device.id));
    if let Some(id) = id {
        load_runtime_controls(ui, &id, handle);
    }
}

fn load_runtime_controls(ui: &MainWindow, id: &DeviceId, handle: &Handle) {
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    let id = id.clone();
    let weak = ui.as_weak();
    handle.spawn(async move {
        if let Ok(controls) = provider.runtime_controls(&id).await {
            RUNTIME_STATE.with(|map| {
                map.borrow_mut().insert(id.clone(), controls);
            });
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    let still_selected = SIDEBAR.with(|model| {
                        model
                            .borrow()
                            .selected_device()
                            .is_some_and(|device| device.id == id)
                    });
                    if still_selected {
                        apply_runtime_controls(&ui, &controls);
                    }
                }
            });
        }
    });
}

fn apply_runtime_controls(ui: &MainWindow, controls: &RuntimeControls) {
    if let Some(dark) = controls.dark {
        ui.set_appearance_dark(dark);
    }
    if let Some(airplane) = controls.airplane {
        ui.set_airplane_mode(airplane);
    }
    if let Some(clean) = controls.clean_status_bar {
        ui.set_clean_status_bar(clean);
    }
}

fn execute_choose_file(ui: &MainWindow, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.state != DeviceState::Booted {
        show_toast(
            ui,
            "Boot the device before adding a file".to_string(),
            "",
            "",
        );
        return;
    }

    let id = device.id.clone();
    let platform = device.platform;
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    let weak = ui.as_weak();
    handle.spawn(async move {
        let picked = RealRunner
            .run(ToolCommand::new("osascript").args([
                "-e",
                "POSIX path of (choose file with prompt \"Choose an image, video, .app or .apk\")",
            ]))
            .await;
        let path = match picked {
            Ok(output) if output.success() => PathBuf::from(output.stdout_lossy().trim()),
            _ => return,
        };
        if path.as_os_str().is_empty() {
            return;
        }

        let kind = match media::classify(&path) {
            Ok(kind) => kind,
            Err(error) => {
                let message = error.user_message();
                let fix = error.fix_hint().unwrap_or_default();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = weak.upgrade() {
                        show_toast(&ui, message, &fix, "");
                    }
                });
                return;
            }
        };

        let started = ACTIONS.with(|slot| {
            let mut slot = slot.borrow_mut();
            let controller = slot.as_mut()?;
            controller.try_start(&id).then_some(())
        });
        if started.is_none() {
            return;
        }

        CONSOLE.with(|console| console.borrow_mut().set_busy(Some("media")));
        let result = match (platform, kind) {
            (Platform::Ios, FileKind::Media) => {
                provider.add_media(&id, std::slice::from_ref(&path)).await
            }
            (Platform::Ios, FileKind::IosApp) => provider.install(&id, &path).await,
            (Platform::Android, FileKind::Media) => {
                provider.add_media(&id, std::slice::from_ref(&path)).await
            }
            (Platform::Android, FileKind::AndroidApp) => provider.install(&id, &path).await,
            (Platform::Ios, FileKind::AndroidApp) => Err(SimError::InvalidInput(
                ".apk cannot be installed on an iOS simulator".to_string(),
            )),
            (Platform::Android, FileKind::IosApp) => Err(SimError::InvalidInput(
                ".app cannot be installed on an Android emulator".to_string(),
            )),
        };
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("file")
            .to_string();

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));
                match result {
                    Ok(()) => {
                        let verb = if kind == FileKind::Media {
                            "Added"
                        } else {
                            "Installed"
                        };
                        show_toast(&ui, format!("{verb} {file_name}"), "", "");
                    }
                    Err(error) => {
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn execute_camera_mode(ui: &MainWindow, mode: &str, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.platform != Platform::Android {
        show_toast(ui, "Camera mode is Android-only".to_string(), "", "");
        return;
    }

    let id = device.id.clone();
    let previous = CAMERA_STATE.with(|map| {
        map.borrow()
            .get(&id)
            .cloned()
            .unwrap_or_else(|| "emulated".to_string())
    });
    let mode = mode.to_string();
    ui.set_camera_mode(mode.clone().into());

    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = provider.set_camera_mode(&id, &mode).await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                match result {
                    Ok(()) => {
                        CAMERA_STATE.with(|map| {
                            map.borrow_mut().insert(id.clone(), mode.clone());
                        });
                        show_toast(
                            &ui,
                            format!("Camera mode set to {mode}"),
                            "Cold boot the device to apply.",
                            "",
                        );
                    }
                    Err(error) => {
                        ui.set_camera_mode(previous.into());
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            "",
                        );
                    }
                }
            }
        });
    });
}

fn execute_open_url(ui: &MainWindow, url: &str, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.state != DeviceState::Booted {
        show_toast(
            ui,
            "Boot the device before opening a URL".to_string(),
            "",
            "",
        );
        return;
    }
    let url = match openurl::validate_url(url) {
        Ok(url) => url,
        Err(error) => {
            show_toast(
                ui,
                error.user_message(),
                &error.fix_hint().unwrap_or_default(),
                "",
            );
            return;
        }
    };

    let id = device.id.clone();
    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some("open-url")));
    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = provider.open_url(&id, &url).await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));
                REFRESH.with(|slot| {
                    if let Some(refresh) = slot.borrow().as_ref() {
                        refresh.request_refresh();
                    }
                });

                match result {
                    Ok(()) => show_toast(&ui, format!("Opened {url}"), "", ""),
                    Err(error) => {
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn execute_push(ui: &MainWindow, bundle_id: &str, payload: &str, handle: &Handle) {
    let Some(device) = selected_device() else {
        return;
    };
    if device.state != DeviceState::Booted {
        show_toast(
            ui,
            "Boot the device before sending a push".to_string(),
            "",
            "",
        );
        return;
    }
    if device.platform != Platform::Ios {
        show_toast(ui, "Push notifications are iOS-only".to_string(), "", "");
        return;
    }

    let id = device.id.clone();
    let bundle_id = bundle_id.trim().to_string();
    let payload = payload.to_string();
    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some("push")));
    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = provider.push(&id, &bundle_id, &payload).await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));
                REFRESH.with(|slot| {
                    if let Some(refresh) = slot.borrow().as_ref() {
                        refresh.request_refresh();
                    }
                });

                match result {
                    Ok(()) => show_toast(&ui, format!("Sent a push to {bundle_id}"), "", ""),
                    Err(error) => {
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn open_shell(ui: &MainWindow, device: Device, handle: &Handle) {
    if device.state != DeviceState::Booted {
        show_toast(
            ui,
            "Boot the device before opening a shell".to_string(),
            "",
            "",
        );
        return;
    }

    let id = device.id.clone();
    let name = device.name.clone();
    let terminal = CONFIG.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|config| config.terminal.clone())
    });
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some("shell")));
    let weak = ui.as_weak();
    handle.spawn(async move {
        let result = async {
            let command = provider.shell_command(&id).await?;
            let script = Terminal::parse(terminal.as_deref()).script();
            let output = RealRunner
                .run(
                    ToolCommand::new("osascript")
                        .arg("-e")
                        .arg(script)
                        .arg(command.command_line()),
                )
                .await?;
            if !output.success() {
                return Err(SimError::NonZeroExit {
                    code: output.status,
                    stderr: output.stderr_lossy(),
                });
            }
            Ok(())
        }
        .await;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));

                match result {
                    Ok(()) => show_toast(
                        &ui,
                        format!("Opened shell for {name}"),
                        "The terminal is in front.",
                        "",
                    ),
                    Err(error) => {
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn execute_rotate(ui: &MainWindow, device: Device, direction: Rotation, handle: &Handle) {
    let id = device.id.clone();
    let started = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller.try_start(&id).then_some(())
    });
    if started.is_none() {
        return;
    }

    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some("rotate")));
    let weak = ui.as_weak();
    let name = device.name.clone();
    let task_device = device.clone();
    let ios = device.platform == Platform::Ios;

    handle.spawn(async move {
        let began = Instant::now();
        let result = provider.rotate(&task_device, direction).await;
        let elapsed_ms = began.elapsed().as_millis() as u64;

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));
                REFRESH.with(|slot| {
                    if let Some(refresh) = slot.borrow().as_ref() {
                        refresh.request_refresh();
                    }
                });
                tracing::info!(elapsed_ms, "rotate");

                match result {
                    Ok(()) => {
                        let fix = if ios { FOCUS_WARNING } else { "" };
                        show_toast(&ui, format!("Rotated {name}"), fix, "");
                    }
                    Err(error) => {
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn execute_screenshot(ui: &MainWindow, device: Device, handle: &Handle) {
    tracing::info!(id = %device.id, "starting screenshot");
    if device.state != DeviceState::Booted {
        show_toast(
            ui,
            "Boot the device before taking a screenshot".to_string(),
            "",
            "",
        );
        return;
    }

    let path = match screenshot_path(&device.name) {
        Ok(path) => path,
        Err(error) => {
            tracing::warn!(%error, "screenshot path failed");
            show_toast(ui, error, "", "");
            return;
        }
    };
    tracing::info!(path = %path.display(), "screenshot path ready");
    let id = device.id.clone();
    let dispatcher = ACTIONS.with(|slot| {
        let mut slot = slot.borrow_mut();
        let controller = slot.as_mut()?;
        controller
            .try_start(&id)
            .then(|| controller.dispatcher().clone())
    });
    let Some(dispatcher) = dispatcher else {
        return;
    };

    CONSOLE.with(|console| console.borrow_mut().set_busy(Some("screenshot")));
    let weak = ui.as_weak();
    let task_path = path.clone();
    let reveal_path = path.clone();

    handle.spawn(async move {
        let events = dispatcher
            .dispatch(Command::Screenshot {
                id: id.clone(),
                out: task_path.clone(),
            })
            .await;
        let result = match events.into_iter().last() {
            Some(simrack_core::Event::Succeeded { .. }) => Ok(()),
            Some(simrack_core::Event::Failed { error, .. }) => Err(error),
            _ => Err(SimError::State(
                "the provider returned no command result".to_string(),
            )),
        };

        let clipboard_error = if result.is_ok() {
            tokio::task::spawn_blocking({
                let path = task_path.clone();
                move || copy_image(&path)
            })
            .await
            .ok()
            .and_then(Result::err)
        } else {
            None
        };

        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = weak.upgrade() {
                ACTIONS.with(|slot| {
                    if let Some(controller) = slot.borrow_mut().as_mut() {
                        controller.finish(&id);
                    }
                });
                CONSOLE.with(|console| console.borrow_mut().set_busy(None));

                match result {
                    Ok(()) => {
                        tracing::info!(path = %reveal_path.display(), "screenshot succeeded");
                        LAST_SCREENSHOT.with(|slot| *slot.borrow_mut() = Some(reveal_path));
                        show_toast(
                            &ui,
                            "Screenshot saved".to_string(),
                            clipboard_error.as_deref().unwrap_or(""),
                            "",
                        );
                        ui.set_toast_can_reveal(true);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "screenshot failed");
                        let details = match &error {
                            SimError::NonZeroExit { stderr, .. } => stderr.clone(),
                            _ => error.to_string(),
                        };
                        show_toast(
                            &ui,
                            error.user_message(),
                            &error.fix_hint().unwrap_or_default(),
                            &details,
                        );
                    }
                }
            }
        });
    });
}

fn screenshot_path(device_name: &str) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_string())?;
    let directory = screenshot::default_directory(&home);
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create screenshot directory: {error}"))?;
    Ok(screenshot::output_path(
        &directory,
        device_name,
        screenshot::now(),
    ))
}

fn copy_image(path: &std::path::Path) -> Result<(), String> {
    let image = image::open(path)
        .map_err(|error| format!("could not open the screenshot: {error}"))?
        .to_rgba8();
    let (width, height) = image.dimensions();
    let data = arboard::ImageData {
        width: width as usize,
        height: height as usize,
        bytes: std::borrow::Cow::Owned(image.into_raw()),
    };
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|error| format!("could not open the clipboard: {error}"))?;
    clipboard
        .set_image(data)
        .map_err(|error| format!("could not copy the screenshot: {error}"))?;
    Ok(())
}

fn past_tense(action: &str) -> &'static str {
    match action {
        "boot" => "Booted",
        "shutdown" => "Shut down",
        "restart" => "Restarted",
        "wipe" => "Wiped",
        "delete" => "Deleted",
        _ => "Done",
    }
}

fn format_disk(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * MIB;

    if bytes as f64 >= GIB {
        format!("{:.0} GB", bytes as f64 / GIB)
    } else {
        format!("{:.0} MB", bytes as f64 / MIB)
    }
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

    let selected = SIDEBAR.with(|model| {
        let mut model = model.borrow_mut();
        model.set_devices(devices);
        ui.set_selected_id(model.selected_id().unwrap_or_default().into());
        model.selected_device()
    });
    PALETTE.with(|palette| {
        let mut palette = palette.borrow_mut();
        palette.set_devices(devices);
        palette.set_selected(selected.as_ref().map(|device| &device.id));
    });
    refresh_console(ui);
}

fn apply_sidebar_selection(ui: &MainWindow) {
    let selected = SIDEBAR.with(|model| model.borrow().selected_device());
    PALETTE.with(|palette| {
        palette
            .borrow_mut()
            .set_selected(selected.as_ref().map(|device| &device.id));
    });
    ui.set_selected_id(
        selected
            .as_ref()
            .map(|device| device.id.to_string())
            .unwrap_or_default()
            .into(),
    );
    refresh_console(ui);
}

fn refresh_console(ui: &MainWindow) {
    let selected = SIDEBAR.with(|model| model.borrow().selected_device());
    let ios_rotate = IOS_ROTATE_OPT_IN.with(|flag| flag.get());
    let capabilities = selected
        .as_ref()
        .map(|device| console_capabilities(device.platform, ios_rotate))
        .unwrap_or_default();

    CONSOLE.with(|console| {
        let mut console = console.borrow_mut();
        console.update(selected.as_ref(), &capabilities);
        ui.set_console_eyebrow(console.eyebrow().into());
        ui.set_console_name(console.name().into());
        ui.set_console_caption(console.caption().into());
    });

    ui.set_location_enabled(
        selected
            .as_ref()
            .is_some_and(|device| device.state == DeviceState::Booted),
    );
    ui.set_location_can_clear(
        selected
            .as_ref()
            .is_some_and(|device| device.platform == Platform::Ios),
    );
    let booted = selected
        .as_ref()
        .is_some_and(|device| device.state == DeviceState::Booted);
    ui.set_open_url_enabled(booted);
    ui.set_push_visible(
        selected
            .as_ref()
            .is_some_and(|device| device.platform == Platform::Ios),
    );
    ui.set_push_enabled(
        booted
            && selected
                .as_ref()
                .is_some_and(|device| device.platform == Platform::Ios),
    );

    let controls = selected
        .as_ref()
        .and_then(|device| RUNTIME_STATE.with(|map| map.borrow().get(&device.id).copied()))
        .unwrap_or_default();
    ui.set_appearance_dark(controls.dark.unwrap_or(false));
    ui.set_airplane_mode(controls.airplane.unwrap_or(false));
    ui.set_clean_status_bar(controls.clean_status_bar.unwrap_or(false));
    let android = selected
        .as_ref()
        .is_some_and(|device| device.platform == Platform::Android);
    let ios = selected
        .as_ref()
        .is_some_and(|device| device.platform == Platform::Ios);
    ui.set_appearance_enabled(booted);
    ui.set_airplane_visible(android);
    ui.set_clean_status_visible(ios);
    ui.set_media_enabled(booted);
    ui.set_camera_visible(android);
    ui.set_camera_enabled(android);
    let camera_mode = selected
        .as_ref()
        .and_then(|device| CAMERA_STATE.with(|map| map.borrow().get(&device.id).cloned()))
        .unwrap_or_else(|| "emulated".to_string());
    ui.set_camera_mode(camera_mode.into());
}
