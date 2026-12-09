//! SimRack desktop application: window, tokio bridge, config and theme.

mod actions;
mod app_menu;
mod config;
mod logging;
mod onboarding;
mod settings;
mod url_scheme;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use simrack_android::HostResources;
use simrack_core::appearance::{Appearance, RuntimeControls};
use simrack_core::env::{
    self, AccessibilityProbe, AccessibilityStatus, EnvCheck, EnvCommand, EnvInputs, EnvOutput,
    EnvRunner,
};
use simrack_core::location::{Location, SavedSpot};
use simrack_core::media::{self, FileKind};
use simrack_core::openurl;
use simrack_core::record::{self, RecordMachine, Recording};
use simrack_core::rotate::{
    rotation_from_action, Rotation, ACCESSIBILITY_EXPLAINER, FOCUS_WARNING,
};
use simrack_core::screenshot;
use simrack_core::selector;
use simrack_core::shell::Terminal;
use simrack_core::{
    BootOptions, Command, CreateOptions, Device, DeviceId, DeviceProvider, DeviceState, Dispatcher,
    Handle as RefreshHandle, Platform, RefreshEngine, ResourceEdit, ResourceHost, SimError, Store,
};
use simrack_proc::{RealRunner, ToolCommand, ToolRunner};
use simrack_sdk::{
    parse_df_available, Download, DownloadEvent, DownloadManager, DownloadState,
    IosRuntimeDownload, LicenseChoice,
};
use simrack_ui::console::{console_capabilities, ConsoleModel};
use simrack_ui::env::EnvModel;
use simrack_ui::palette::PaletteModel;
use simrack_ui::resources::ResourceModel;
use simrack_ui::shortcuts::SHORTCUTS;
use simrack_ui::sidebar::{SidebarFilter, SidebarModel};
use simrack_ui::tray::{TrayAction, TrayMenu};
use simrack_ui::wizard::{
    CreateRequest, ImageOption, ProfileOption, WizardCatalog, WizardLimits, WizardModel,
};
use simrack_ui::{AppTray, MainWindow, SavedSpotRow, ShortcutRow, TrayEntry};
use slint::ComponentHandle;
use tokio::runtime::Handle;
use tokio::sync::{watch, Notify};

use crate::actions::{command_for_action, ActionController};
use crate::config::{resolve_dark, AppPaths, Config};
use crate::onboarding::StartScreen;
use crate::settings::{LaunchAgent, SettingsPage};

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
    static WIZARD: RefCell<Option<WizardModel>> = const { RefCell::new(None) };
    static WIZARD_HOST: RefCell<Option<simrack_android::HostResources>> = const { RefCell::new(None) };
    static WIZARD_CANCEL: RefCell<Option<Arc<Notify>>> = const { RefCell::new(None) };
    static WIZARD_BUSY: Cell<bool> = const { Cell::new(false) };
    static PENDING_SELECT: RefCell<Option<String>> = const { RefCell::new(None) };
    static ENV: RefCell<Option<EnvModel>> = const { RefCell::new(None) };
    static FIRST_DEVICE_HINT: Cell<bool> = const { Cell::new(false) };
    static STORE_READY: Cell<bool> = const { Cell::new(false) };
    static RESOURCES: RefCell<Option<ResourceModel>> = const { RefCell::new(None) };
    static RESOURCE_HOST: RefCell<Option<ResourceHost>> = const { RefCell::new(None) };
    static SETTINGS_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
    static TRAY: RefCell<Option<slint::Weak<AppTray>>> = const { RefCell::new(None) };
    static TRAY_SIGNATURE: RefCell<String> = const { RefCell::new(String::new()) };
}

enum DialogIntent {
    EnableIosRotate(Device, Rotation),
    OpenAccessibility,
    AcceptWizardLicense,
    ResizeStorage {
        id: DeviceId,
        bytes: u64,
        host: ResourceHost,
    },
}

#[cfg(target_os = "macos")]
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
}

struct MacAccessibility;

#[cfg(target_os = "macos")]
impl AccessibilityProbe for MacAccessibility {
    fn status(&self) -> AccessibilityStatus {
        // Reading the permission does not prompt.
        if unsafe { AXIsProcessTrusted() } != 0 {
            AccessibilityStatus::Trusted
        } else {
            AccessibilityStatus::NotTrusted
        }
    }
}

#[cfg(not(target_os = "macos"))]
impl AccessibilityProbe for MacAccessibility {
    fn status(&self) -> AccessibilityStatus {
        AccessibilityStatus::Unknown
    }
}

struct DesktopEnvRunner;

#[async_trait::async_trait]
impl EnvRunner for DesktopEnvRunner {
    async fn run(&self, command: EnvCommand) -> Option<EnvOutput> {
        let mut tool = ToolCommand::new(command.program);
        tool = tool.args(command.args);
        match RealRunner.run(tool).await {
            Ok(output) => Some(EnvOutput {
                success: output.success(),
                stdout: output.stdout_lossy(),
                stderr: output.stderr_lossy(),
            }),
            Err(_) => None,
        }
    }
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

/// Match the native title bar to the app theme.
#[cfg(target_os = "macos")]
fn apply_native_appearance(dark: bool) {
    use objc2::msg_send;
    use objc2_app_kit::{
        NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
    };
    use objc2_foundation::MainThreadMarker;

    let Some(main_thread) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(main_thread);
    let Some(window) = app.keyWindow().or_else(|| app.mainWindow()) else {
        return;
    };
    let name = unsafe {
        if dark {
            NSAppearanceNameDarkAqua
        } else {
            NSAppearanceNameAqua
        }
    };
    let Some(appearance) = NSAppearance::appearanceNamed(name) else {
        return;
    };
    // SAFETY: AppKit runs on the main thread; NSWindow conforms to
    // NSAppearanceCustomization.
    unsafe {
        let _: () = msg_send![&*window, setAppearance: &*appearance];
    }
}

#[cfg(not(target_os = "macos"))]
fn apply_native_appearance(_dark: bool) {}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let paths = AppPaths::new();
    if !logging::init(&paths.log_dir) {
        eprintln!(
            "warning: could not initialize logging in {}",
            paths.log_dir.display()
        );
    }
    logging::install_panic_hook();
    // Register before any window is created: LaunchServices can deliver a
    // get-URL event as soon as the app finishes launching.
    url_scheme::install();

    let config_exists = paths.config_file.is_file();
    let config = Config::load(&paths.config_file);
    let first_run = !config_exists && !config.onboarded;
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

    let providers = Providers::from_env(&config)?;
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
    RESOURCES.with(|slot| {
        *slot.borrow_mut() = Some(ResourceModel::new());
    });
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
    let weak = ui.as_weak();
    let wizard_handle = handle.clone();
    ui.on_new_device(move || {
        if let Some(ui) = weak.upgrade() {
            open_wizard(&ui, &wizard_handle);
        }
    });

    let weak = ui.as_weak();
    let pin_handle = handle.clone();
    ui.on_pin_toggled(move |id| {
        if let Some(ui) = weak.upgrade() {
            toggle_pin(&ui, id.as_str(), &pin_handle);
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_close(move || {
        if WIZARD_BUSY.get() {
            return;
        }
        cancel_wizard_download();
        WIZARD.with(|slot| {
            *slot.borrow_mut() = None;
        });
        if let Some(ui) = weak.upgrade() {
            ui.set_wizard_open(false);
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_step_chosen(move |index| {
        if let Some(ui) = weak.upgrade() {
            let index = usize::try_from(index).unwrap_or(0);
            mutate_wizard(&ui, |model| {
                model.step_from_index(index);
            });
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_platform_chosen(move |platform| {
        if let Some(ui) = weak.upgrade() {
            let platform = if platform.as_str() == "ios" {
                Platform::Ios
            } else {
                Platform::Android
            };
            mutate_wizard(&ui, |model| model.set_platform(platform));
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_hardware_chosen(move |id| {
        if let Some(ui) = weak.upgrade() {
            mutate_wizard(&ui, |model| {
                model.select_hardware(id.as_str());
            });
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_image_chosen(move |id| {
        if let Some(ui) = weak.upgrade() {
            mutate_wizard(&ui, |model| {
                model.select_image(id.as_str());
            });
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_name_edited(move |name| {
        if let Some(ui) = weak.upgrade() {
            mutate_wizard(&ui, |model| model.set_name(name.as_str()));
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_ram_changed(move |value| {
        if let Some(ui) = weak.upgrade() {
            let value = value.max(0.0).round() as u64;
            mutate_wizard(&ui, |model| model.set_ram_mib(value));
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_storage_changed(move |value| {
        if let Some(ui) = weak.upgrade() {
            let value = value.max(0.0).round() as u64;
            mutate_wizard(&ui, |model| model.set_storage_gib(value));
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_back(move || {
        if let Some(ui) = weak.upgrade() {
            mutate_wizard(&ui, |model| {
                model.go_back();
            });
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_next(move || {
        if let Some(ui) = weak.upgrade() {
            mutate_wizard(&ui, |model| {
                model.advance();
            });
        }
    });

    let weak = ui.as_weak();
    let download_handle = handle.clone();
    ui.on_wizard_download(move || {
        if let Some(ui) = weak.upgrade() {
            start_wizard_download(&ui, LicenseChoice::Decline, &download_handle);
        }
    });

    let weak = ui.as_weak();
    let ios_download_handle = handle.clone();
    ui.on_wizard_download_ios(move || {
        if let Some(ui) = weak.upgrade() {
            start_ios_runtime_download(&ui, &ios_download_handle);
        }
    });

    let weak = ui.as_weak();
    ui.on_wizard_cancel_download(move || {
        cancel_wizard_download();
        if let Some(ui) = weak.upgrade() {
            mutate_wizard(&ui, WizardModel::download_cancelled);
        }
    });

    let weak = ui.as_weak();
    let create_handle = handle.clone();
    ui.on_wizard_create(move || {
        if let Some(ui) = weak.upgrade() {
            create_wizard_device(&ui, &create_handle);
        }
    });

    ui.on_env_close(|| {
        ENV.with(|slot| {
            *slot.borrow_mut() = None;
        });
    });

    let weak = ui.as_weak();
    let env_handle = handle.clone();
    ui.on_env_recheck(move || {
        if let Some(ui) = weak.upgrade() {
            open_env_screen(&ui, &env_handle);
        }
    });

    let weak = ui.as_weak();
    let env_handle = handle.clone();
    ui.on_env_action(move |row_id, action| {
        if let Some(ui) = weak.upgrade() {
            run_env_action(&ui, row_id.as_str(), action.as_str(), &env_handle);
        }
    });

    let weak = ui.as_weak();
    ui.on_settings_page_chosen(move |page| {
        if let Some(ui) = weak.upgrade() {
            ui.set_settings_page(page);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_theme_chosen(move |index| {
        if let Some(ui) = weak.upgrade() {
            set_settings_theme(&ui, index, &settings_handle);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_launch_at_login_set(move |enabled| {
        if let Some(ui) = weak.upgrade() {
            set_settings_launch_at_login(&ui, enabled, &settings_handle);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_show_in_menu_bar_set(move |enabled| {
        if let Some(ui) = weak.upgrade() {
            set_show_in_menu_bar(&ui, enabled, &settings_handle);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_confirm_destructive_set(move |enabled| {
        if let Some(ui) = weak.upgrade() {
            set_confirm_destructive(&ui, enabled, &settings_handle);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_terminal_chosen(move |terminal| {
        if let Some(ui) = weak.upgrade() {
            set_terminal(&ui, terminal.as_str(), &settings_handle);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_sdk_choose(move || {
        if let Some(ui) = weak.upgrade() {
            choose_sdk_path(&ui, &settings_handle);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_sdk_clear(move || {
        if let Some(ui) = weak.upgrade() {
            clear_sdk_path(&ui, &settings_handle);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_reduce_motion_set(move |value| {
        if let Some(ui) = weak.upgrade() {
            set_reduce_motion(&ui, value, &settings_handle);
        }
    });

    let weak = ui.as_weak();
    let settings_handle = handle.clone();
    ui.on_settings_open_url(move |url| {
        if let Some(ui) = weak.upgrade() {
            let _ = ui;
            open_settings_url(&url, &settings_handle);
        }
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
    let resource_handle = handle.clone();
    ui.on_resources_changed(move |field, value| {
        if let Some(ui) = weak.upgrade() {
            change_resource(&ui, field.as_str(), value, &resource_handle);
        }
    });

    let weak = ui.as_weak();
    let cold_boot_handle = handle.clone();
    ui.on_resources_cold_boot(move || {
        if let Some(ui) = weak.upgrade() {
            cold_boot_with_changes(&ui, &cold_boot_handle);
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
                DialogIntent::AcceptWizardLicense => {
                    if let Some(ui) = weak.upgrade() {
                        start_wizard_download(&ui, LicenseChoice::Accept, &action_handle);
                    }
                }
                DialogIntent::ResizeStorage { id, bytes, host } => {
                    if let Some(ui) = weak.upgrade() {
                        apply_resource_edit(
                            &ui,
                            &id,
                            ResourceEdit {
                                storage_bytes: Some(bytes),
                                ..ResourceEdit::default()
                            },
                            host,
                            &action_handle,
                        );
                    }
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

    let tray = AppTray::new()?;
    let tray_weak = ui.as_weak();
    let tray_handle = handle.clone();
    tray.on_activated(move |key| {
        if let Some(ui) = tray_weak.upgrade() {
            handle_tray_action(&ui, key.as_str(), &tray_handle);
        }
    });
    TRAY.with(|slot| {
        *slot.borrow_mut() = Some(tray.as_weak());
    });
    if config.show_in_menu_bar {
        tray.show()?;
    } else {
        tray.hide()?;
    }
    let _tray = tray;
    rebuild_tray();

    let weak = ui.as_weak();
    runtime.spawn(drive_ui(updates, weak, started));

    if first_run {
        start_onboarding(&ui, &handle);
    }

    slint::Timer::single_shot(Duration::from_millis(150), set_macos_dock_icon);
    let native_dark = dark;
    slint::Timer::single_shot(Duration::from_millis(350), move || {
        apply_native_appearance(native_dark);
    });
    slint::Timer::single_shot(
        Duration::from_millis(300),
        app_menu::install_about_menu_handler,
    );
    slint::Timer::single_shot(
        Duration::from_millis(1200),
        app_menu::install_about_menu_handler,
    );
    let about_timer = slint::Timer::default();
    let about_weak = ui.as_weak();
    about_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(150),
        move || {
            if app_menu::ABOUT_REQUESTED.swap(false, Ordering::SeqCst) {
                if let Some(ui) = about_weak.upgrade() {
                    open_settings(&ui, SettingsPage::About);
                }
            }
        },
    );
    let url_timer = slint::Timer::default();
    let url_weak = ui.as_weak();
    let url_handle = handle.clone();
    url_timer.start(
        slint::TimerMode::Repeated,
        Duration::from_millis(150),
        move || {
            let Some((raw, deadline)) = url_scheme::take_next() else {
                return;
            };
            let devices_waiting =
                !STORE_READY.get() || SIDEBAR.with(|model| model.borrow().devices().is_empty());
            if devices_waiting && Instant::now() < deadline {
                url_scheme::requeue(raw, deadline);
                return;
            }
            if let Some(ui) = url_weak.upgrade() {
                handle_url(&ui, &raw, &url_handle);
            }
        },
    );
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
    fn from_env(config: &Config) -> Result<Self, SimError> {
        if std::env::var("SIMRACK_FAKE").as_deref() == Ok("1") {
            let (ios, android) = simrack_fixtures::FakeProvider::load()?;
            return Ok(Self {
                ios: Arc::new(ios),
                android: Arc::new(android),
            });
        }

        let sdk_path = config.sdk_path.as_deref().map(std::path::Path::new);
        Ok(Self {
            ios: Arc::new(simrack_ios::IosProvider::new(Arc::new(RealRunner))),
            android: Arc::new(simrack_android::AndroidProvider::from_env_with_override(
                sdk_path,
                Arc::new(RealRunner),
            )),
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
    if action == "env" {
        open_env_screen(ui, handle);
        return;
    }
    if action == "settings" {
        open_settings(ui, SettingsPage::General);
        return;
    }
    if action == "about" {
        open_settings(ui, SettingsPage::About);
        return;
    }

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

fn handle_url(ui: &MainWindow, raw: &str, handle: &Handle) {
    match url_scheme::parse(raw) {
        Ok(url_scheme::UrlRequest::Screenshot) => {
            let Some(device) = selected_device() else {
                show_toast(
                    ui,
                    "Select a device before taking a screenshot".to_string(),
                    "Pick one in the sidebar, then run the link again.",
                    "",
                );
                return;
            };
            execute_screenshot(ui, device, handle);
        }
        Ok(url_scheme::UrlRequest::Boot { device }) => {
            let devices = SIDEBAR.with(|model| model.borrow().devices().to_vec());
            match selector::select(&devices, &device) {
                Ok(id) => {
                    let Some(found) = devices.into_iter().find(|found| found.id == id) else {
                        return;
                    };
                    SIDEBAR.with(|model| model.borrow_mut().select(&id.to_string()));
                    apply_sidebar_selection(ui);
                    if found.state == DeviceState::Booted {
                        show_toast(ui, format!("{} is already booted", found.name), "", "");
                    } else {
                        execute_action(ui, found, "boot", handle);
                    }
                }
                Err(selector::SelectError::NotFound(_)) => {
                    tracing::warn!(device, "simrack:// boot found no device");
                    show_toast(
                        ui,
                        format!("No device matches {device:?}"),
                        "Check the name in SimRack, or run `simrack list`.",
                        "",
                    );
                }
                Err(selector::SelectError::Ambiguous { candidates, .. }) => {
                    let names: Vec<_> = candidates
                        .iter()
                        .map(|(_, name)| name.as_str())
                        .take(3)
                        .collect();
                    let hint = format!("Try one of: {}.", names.join(", "));
                    tracing::warn!(device, "simrack:// boot selector was ambiguous");
                    show_toast(
                        ui,
                        format!("{device:?} matches more than one device"),
                        &hint,
                        "",
                    );
                }
            }
        }
        Err(error) => {
            tracing::warn!(%error, "rejected a simrack:// link");
            show_toast(ui, error.user_message().to_string(), error.fix_hint(), "");
        }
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
    let device = SIDEBAR.with(|model| model.borrow().selected_device());
    match device {
        Some(device) => {
            load_runtime_controls(ui, &device.id, handle);
            load_resources(ui, &device, handle);
        }
        None => clear_resources(ui),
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

fn resource_host(host: HostResources) -> ResourceHost {
    ResourceHost {
        ram_bytes: host.ram_bytes,
        free_disk_bytes: host.free_disk_bytes,
        cpu_cores: host.cpu_cores,
    }
}

fn load_resources(ui: &MainWindow, device: &Device, handle: &Handle) {
    if device.platform != Platform::Android {
        clear_resources(ui);
        return;
    }

    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&device.id).clone())
    });
    let Some(provider) = provider else {
        clear_resources(ui);
        return;
    };

    let id = device.id.clone();
    let weak = ui.as_weak();
    handle.spawn(async move {
        let host = resource_host(detect_host(Arc::new(RealRunner)).await);
        let resources = provider.resources(&id, host).await.ok().flatten();
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let still_selected = SIDEBAR.with(|model| {
                model
                    .borrow()
                    .selected_device()
                    .is_some_and(|device| device.id == id)
            });
            if !still_selected {
                return;
            }
            RESOURCE_HOST.with(|slot| {
                *slot.borrow_mut() = Some(host);
            });
            RESOURCES.with(|slot| {
                if let Some(model) = slot.borrow_mut().as_mut() {
                    model.update(resources);
                }
            });
            apply_resources(&ui);
        });
    });
}

fn clear_resources(ui: &MainWindow) {
    RESOURCE_HOST.with(|slot| {
        *slot.borrow_mut() = None;
    });
    RESOURCES.with(|slot| {
        if let Some(model) = slot.borrow_mut().as_mut() {
            model.clear();
        }
    });
    apply_resources(ui);
}

fn apply_resources(ui: &MainWindow) {
    RESOURCES.with(|slot| {
        let model = slot.borrow();
        let Some(model) = model.as_ref() else {
            ui.set_resources_visible(false);
            ui.set_resources_warning("".into());
            ui.set_resources_effective_ram("".into());
            ui.set_resources_needs_cold_boot(false);
            return;
        };

        ui.set_resources_visible(model.visible());
        ui.set_resources_ram_mib(model.ram_mib());
        ui.set_resources_ram_min_mib(model.ram_min_mib());
        ui.set_resources_ram_max_mib(model.ram_max_mib());
        ui.set_resources_storage_gib(model.storage_gib());
        ui.set_resources_storage_min_gib(model.storage_min_gib());
        ui.set_resources_storage_max_gib(model.storage_max_gib());
        ui.set_resources_cores(model.cores());
        ui.set_resources_cores_min(model.cores_min());
        ui.set_resources_cores_max(model.cores_max());
        ui.set_resources_heap_mib(model.heap_mib());
        ui.set_resources_heap_min_mib(model.heap_min_mib());
        ui.set_resources_heap_max_mib(model.heap_max_mib());
        ui.set_resources_effective_ram(model.effective_ram_label().into());
        ui.set_resources_warning(model.warning().into());
        ui.set_resources_needs_cold_boot(model.needs_cold_boot());
    });
}

fn change_resource(ui: &MainWindow, field: &str, value: f32, handle: &Handle) {
    let Some(device) = SIDEBAR.with(|model| model.borrow().selected_device()) else {
        return;
    };
    if device.platform != Platform::Android {
        return;
    }
    let Some(host) = RESOURCE_HOST.with(|slot| *slot.borrow()) else {
        return;
    };

    let value = value.max(0.0);
    match field {
        "ram" => apply_resource_edit(
            ui,
            &device.id,
            ResourceEdit {
                ram_bytes: Some((value.round() as u64).saturating_mul(WIZARD_MIB)),
                ..ResourceEdit::default()
            },
            host,
            handle,
        ),
        "cores" => apply_resource_edit(
            ui,
            &device.id,
            ResourceEdit {
                cores: Some(value.round() as u32),
                ..ResourceEdit::default()
            },
            host,
            handle,
        ),
        "heap" => apply_resource_edit(
            ui,
            &device.id,
            ResourceEdit {
                heap_bytes: Some((value.round() as u64).saturating_mul(WIZARD_MIB)),
                ..ResourceEdit::default()
            },
            host,
            handle,
        ),
        "storage" => {
            let bytes = (value.round() as u64).saturating_mul(WIZARD_GIB);
            apply_resources(ui);
            DIALOG_INTENT.with(|slot| {
                *slot.borrow_mut() = Some(DialogIntent::ResizeStorage {
                    id: device.id,
                    bytes,
                    host,
                });
            });
            ui.set_dialog_title("Resize data partition?".into());
            ui.set_dialog_message(
                format!(
                    "Changing storage to {} GiB requires Wipe data and erases all app data on {}.",
                    bytes / WIZARD_GIB,
                    device.name
                )
                .into(),
            );
            ui.set_dialog_confirm_label("Resize".into());
            ui.set_dialog_destructive(true);
            ui.set_dialog_open(true);
        }
        _ => {}
    }
}

fn apply_resource_edit(
    ui: &MainWindow,
    id: &DeviceId,
    edit: ResourceEdit,
    host: ResourceHost,
    handle: &Handle,
) {
    if edit.is_empty() {
        return;
    }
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
        let result = provider.set_resources(&id, edit, host).await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let still_selected = SIDEBAR.with(|model| {
                model
                    .borrow()
                    .selected_device()
                    .is_some_and(|device| device.id == id)
            });
            if !still_selected {
                return;
            }
            match result {
                Ok(Some(resources)) => {
                    RESOURCES.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.update(Some(resources));
                        }
                    });
                    apply_resources(&ui);
                }
                Ok(None) => clear_resources(&ui),
                Err(error) => {
                    apply_resources(&ui);
                    show_toast(
                        &ui,
                        error.user_message(),
                        &error.fix_hint().unwrap_or_default(),
                        "",
                    );
                }
            }
        });
    });
}

fn cold_boot_with_changes(ui: &MainWindow, handle: &Handle) {
    let Some(device) = SIDEBAR.with(|model| model.borrow().selected_device()) else {
        return;
    };
    if device.platform != Platform::Android {
        return;
    }
    let provider = PROVIDERS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|providers| providers.for_id(&device.id).clone())
    });
    let Some(provider) = provider else {
        return;
    };

    show_toast(
        ui,
        "Cold booting with the new resources…".to_string(),
        "This can take a moment.",
        "",
    );
    let id = device.id.clone();
    let weak = ui.as_weak();
    let reload_handle = handle.clone();
    handle.spawn(async move {
        let result = provider
            .restart(
                &id,
                BootOptions {
                    cold: true,
                    headless: false,
                },
            )
            .await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(()) => {
                    REFRESH.with(|slot| {
                        if let Some(refresh) = slot.borrow().as_ref() {
                            refresh.request_refresh();
                        }
                    });
                    load_runtime_controls_for_selection(&ui, &reload_handle);
                }
                Err(error) => {
                    show_toast(
                        &ui,
                        error.user_message(),
                        &error.fix_hint().unwrap_or_default(),
                        "",
                    );
                }
            }
        });
    });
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
    STORE_READY.set(true);
    let devices = apply_pins(devices);
    let devices = devices.as_slice();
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

    if FIRST_DEVICE_HINT.replace(false) && count == 0 {
        show_toast(
            ui,
            "No devices yet".to_string(),
            "Create your first simulator with + New device.",
            "",
        );
    }

    let selected = SIDEBAR.with(|model| {
        let mut model = model.borrow_mut();
        model.set_devices(devices);
        if let Some(pending) = PENDING_SELECT.with(|slot| slot.borrow().clone()) {
            if devices
                .iter()
                .any(|device| device.id.to_string() == pending)
            {
                model.select(&pending);
                PENDING_SELECT.with(|slot| {
                    *slot.borrow_mut() = None;
                });
            }
        }
        ui.set_selected_id(model.selected_id().unwrap_or_default().into());
        model.selected_device()
    });
    PALETTE.with(|palette| {
        let mut palette = palette.borrow_mut();
        palette.set_devices(devices);
        palette.set_selected(selected.as_ref().map(|device| &device.id));
    });
    refresh_console(ui);
    rebuild_tray();
}

const WIZARD_MIB: u64 = 1024 * 1024;
const WIZARD_GIB: u64 = 1024 * WIZARD_MIB;
const IOS_RUNTIME_PREFIX: &str = "ios-runtime:";

fn open_env_screen(ui: &MainWindow, handle: &Handle) {
    ui.set_env_open(true);
    ui.set_env_loading(true);
    ui.set_env_error("".into());
    ENV.with(|slot| {
        *slot.borrow_mut() = Some(EnvModel::new());
    });
    apply_env_view(ui);

    let weak = ui.as_weak();
    let handle = handle.clone();
    handle.spawn(async move {
        let checks = run_env_checks().await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            show_env_screen(&ui, checks);
        });
    });
}

fn show_env_screen(ui: &MainWindow, checks: Vec<EnvCheck>) {
    ui.set_env_open(true);
    ui.set_env_loading(false);
    ENV.with(|slot| {
        let mut slot = slot.borrow_mut();
        let model = slot.get_or_insert_with(EnvModel::new);
        model.update(checks);
    });
    apply_env_view(ui);
}

async fn run_env_checks() -> Vec<EnvCheck> {
    if std::env::var("SIMRACK_FAKE").as_deref() == Ok("1") {
        return simrack_fixtures::environment_checks();
    }
    env::check_with(&DesktopEnvRunner, &EnvInputs::from_env(), &MacAccessibility).await
}

fn start_onboarding(ui: &MainWindow, handle: &Handle) {
    // Persist the flag now so a crash or quit during the checks does not run
    // onboarding again on the next launch.
    let config = CONFIG.with(|slot| {
        let mut slot = slot.borrow_mut();
        let config = slot.as_mut()?;
        config.onboarded = true;
        Some(config.clone())
    });
    if let Some(config) = config {
        let path = CONFIG_PATH.with(|slot| slot.borrow().clone());
        let handle = handle.clone();
        handle.spawn(async move {
            if let Some(path) = path {
                if let Err(error) = config.save(&path) {
                    tracing::warn!(%error, "could not persist the onboarding flag");
                }
            }
        });
    }

    let weak = ui.as_weak();
    let handle = handle.clone();
    handle.spawn(async move {
        let checks = run_env_checks().await;
        let required_ready = env::all_required_ready(&checks);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            match crate::onboarding::route(true, required_ready) {
                Some(StartScreen::Environment) => show_env_screen(&ui, checks),
                Some(StartScreen::Main) => {
                    if STORE_READY.get() {
                        let count = SIDEBAR.with(|model| model.borrow().total_count());
                        if count == 0 {
                            show_toast(
                                &ui,
                                "No devices yet".to_string(),
                                "Create your first simulator with + New device.",
                                "",
                            );
                        }
                    } else if crate::onboarding::show_first_device_hint(true, required_ready, 0) {
                        FIRST_DEVICE_HINT.set(true);
                    }
                }
                None => {}
            }
        });
    });
}

fn apply_env_view(ui: &MainWindow) {
    ENV.with(|slot| {
        let model = slot.borrow();
        let Some(model) = model.as_ref() else {
            ui.set_env_rows(rows_model::<simrack_ui::EnvRow>(Vec::new()));
            ui.set_env_ready_count(0);
            ui.set_env_total_count(0);
            ui.set_env_ready_text("0 OF 0 READY".into());
            ui.set_env_summary_text("".into());
            ui.set_env_required_ready(false);
            return;
        };

        ui.set_env_rows(rows_model(model.rows().to_vec()));
        ui.set_env_ready_count(model.ready_count() as i32);
        ui.set_env_total_count(model.total_count() as i32);
        ui.set_env_ready_text(
            format!("{} OF {} READY", model.ready_count(), model.total_count()).into(),
        );
        ui.set_env_summary_text(
            if model.required_ready() {
                "ALL REQUIRED TOOLS ARE READY"
            } else {
                "FIX THE ITEMS BELOW"
            }
            .into(),
        );
        ui.set_env_required_ready(model.required_ready());
    });
}

fn run_env_action(ui: &MainWindow, row_id: &str, action: &str, handle: &Handle) {
    match action {
        "copy" => {
            let command = ENV.with(|slot| {
                slot.borrow()
                    .as_ref()
                    .and_then(|model| model.copy_command_for(row_id))
            });
            let Some(command) = command else {
                return;
            };
            match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(command)) {
                Ok(()) => show_toast(
                    ui,
                    "Command copied".to_string(),
                    "Paste it into Terminal.",
                    "",
                ),
                Err(error) => {
                    show_toast(ui, format!("Could not copy the command: {error}"), "", "")
                }
            }
        }
        "open-accessibility" => {
            let handle = handle.clone();
            handle.spawn(async move {
                let _ = RealRunner
                    .run(ToolCommand::new("open").arg(
                        "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
                    ))
                    .await;
            });
            show_toast(
                ui,
                "Opening System Settings…".to_string(),
                "Enable SimRack under Accessibility, then Re-check.",
                "",
            );
        }
        _ => {}
    }
}

fn open_settings(ui: &MainWindow, page: SettingsPage) {
    SETTINGS_ERROR.with(|slot| {
        *slot.borrow_mut() = String::new();
    });
    ui.set_settings_page(page.index());
    apply_settings(ui);
    ui.set_settings_open(true);
}

fn apply_settings(ui: &MainWindow) {
    CONFIG.with(|slot| {
        let config = slot.borrow();
        let Some(config) = config.as_ref() else {
            return;
        };
        ui.set_settings_theme(settings::theme_index(config.theme));
        ui.set_settings_launch_at_login(config.launch_at_login);
        ui.set_settings_show_in_menu_bar(config.show_in_menu_bar);
        ui.set_settings_confirm_destructive(config.confirm_destructive);
        ui.set_settings_terminal(
            if settings::terminal_index(config.terminal.as_deref()) == 1 {
                "iterm"
            } else {
                "terminal"
            }
            .into(),
        );
        ui.set_settings_sdk_path(config.sdk_path.clone().unwrap_or_default().into());
        ui.set_settings_reduce_motion(settings::reduce_motion(
            config.reduce_motion,
            config::os_reduce_motion(),
        ));
    });

    ui.set_settings_config_path(
        CONFIG_PATH
            .with(|slot| slot.borrow().clone())
            .map(|path| path.display().to_string())
            .unwrap_or_default()
            .into(),
    );
    ui.set_settings_version(env!("CARGO_PKG_VERSION").into());
    ui.set_settings_sdk_error(SETTINGS_ERROR.with(|slot| slot.borrow().clone()).into());
    ui.set_settings_device_count(SIDEBAR.with(|model| model.borrow().total_count() as i32));

    let rows: Vec<ShortcutRow> = SHORTCUTS
        .iter()
        .map(|shortcut| ShortcutRow {
            keys: shortcut.keys.into(),
            label: shortcut.label.into(),
        })
        .collect();
    ui.set_settings_shortcuts(rows_model(rows));
}

fn set_settings_theme(ui: &MainWindow, index: i32, handle: &Handle) {
    let theme = settings::theme_from_index(index);
    CONFIG.with(|slot| {
        if let Some(config) = slot.borrow_mut().as_mut() {
            config.theme = theme;
        }
    });
    let dark = settings::apply_theme(theme, config::os_is_dark());
    ui.set_dark(dark);
    apply_native_appearance(dark);
    apply_settings(ui);
    persist_config(handle);
}

fn set_settings_launch_at_login(ui: &MainWindow, enabled: bool, handle: &Handle) {
    let Some(agent) = LaunchAgent::for_current_app() else {
        apply_settings(ui);
        show_toast(
            ui,
            "Could not locate the SimRack app bundle.".to_string(),
            "Run SimRack from SimRack.app to enable this setting.",
            "",
        );
        return;
    };

    let weak = ui.as_weak();
    let save_handle = handle.clone();
    handle.spawn(async move {
        let result = settings::set_launch_at_login(&agent, enabled, &RealRunner).await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            match result {
                Ok(()) => {
                    CONFIG.with(|slot| {
                        if let Some(config) = slot.borrow_mut().as_mut() {
                            config.launch_at_login = enabled;
                        }
                    });
                    apply_settings(&ui);
                    persist_config(&save_handle);
                }
                Err(error) => {
                    apply_settings(&ui);
                    show_toast(
                        &ui,
                        error.user_message(),
                        &error.fix_hint().unwrap_or_default(),
                        "",
                    );
                }
            }
        });
    });
}

fn set_show_in_menu_bar(ui: &MainWindow, enabled: bool, handle: &Handle) {
    CONFIG.with(|slot| {
        if let Some(config) = slot.borrow_mut().as_mut() {
            config.show_in_menu_bar = enabled;
        }
    });
    apply_settings(ui);
    rebuild_tray();
    persist_config(handle);
}

fn set_confirm_destructive(ui: &MainWindow, enabled: bool, handle: &Handle) {
    CONFIG.with(|slot| {
        if let Some(config) = slot.borrow_mut().as_mut() {
            config.confirm_destructive = enabled;
        }
    });
    ACTIONS.with(|slot| {
        if let Some(controller) = slot.borrow_mut().as_mut() {
            controller.set_confirm_destructive(enabled);
        }
    });
    apply_settings(ui);
    persist_config(handle);
}

fn set_terminal(ui: &MainWindow, terminal: &str, handle: &Handle) {
    let value = settings::terminal_value(if terminal == "iterm" { 1 } else { 0 });
    CONFIG.with(|slot| {
        if let Some(config) = slot.borrow_mut().as_mut() {
            config.terminal = value;
        }
    });
    apply_settings(ui);
    persist_config(handle);
}

fn set_reduce_motion(ui: &MainWindow, value: bool, handle: &Handle) {
    CONFIG.with(|slot| {
        if let Some(config) = slot.borrow_mut().as_mut() {
            config.reduce_motion = Some(value);
        }
    });
    ui.set_reduced_motion(value);
    apply_settings(ui);
    persist_config(handle);
}

fn choose_sdk_path(ui: &MainWindow, handle: &Handle) {
    let Some(path) = settings::choose_directory("Choose the Android SDK folder") else {
        return;
    };
    match settings::validate_sdk_path(&path) {
        Ok(()) => {
            CONFIG.with(|slot| {
                if let Some(config) = slot.borrow_mut().as_mut() {
                    config.sdk_path = Some(path.display().to_string());
                }
            });
            SETTINGS_ERROR.with(|slot| {
                *slot.borrow_mut() = String::new();
            });
            apply_settings(ui);
            persist_config(handle);
            show_toast(
                ui,
                "Android SDK path saved".to_string(),
                "Restart SimRack to use the new path.",
                "",
            );
        }
        Err(message) => {
            SETTINGS_ERROR.with(|slot| {
                *slot.borrow_mut() = message.clone();
            });
            apply_settings(ui);
        }
    }
}

fn clear_sdk_path(ui: &MainWindow, handle: &Handle) {
    CONFIG.with(|slot| {
        if let Some(config) = slot.borrow_mut().as_mut() {
            config.sdk_path = None;
        }
    });
    SETTINGS_ERROR.with(|slot| {
        *slot.borrow_mut() = String::new();
    });
    apply_settings(ui);
    persist_config(handle);
}

fn open_settings_url(url: &str, handle: &Handle) {
    let url = url.to_string();
    handle.spawn(async move {
        let _ = RealRunner.run(ToolCommand::new("open").arg(url)).await;
    });
}

fn open_wizard(ui: &MainWindow, handle: &Handle) {
    // Clear the previous run so reopening does not flash stale rows and
    // selections while the catalog is loading.
    ui.set_wizard_open(true);
    ui.set_wizard_loading(true);
    ui.set_wizard_load_error("".into());
    ui.set_wizard_steps(rows_model::<simrack_ui::WizardStepRow>(Vec::new()));
    ui.set_wizard_step(0);
    ui.set_wizard_platform("android".into());
    ui.set_wizard_hardware(rows_model::<simrack_ui::WizardOptionRow>(Vec::new()));
    ui.set_wizard_images(rows_model::<simrack_ui::WizardOptionRow>(Vec::new()));
    ui.set_wizard_hardware_id("".into());
    ui.set_wizard_image_id("".into());
    ui.set_wizard_name("".into());
    ui.set_wizard_name_error("".into());
    ui.set_wizard_resources_visible(false);
    ui.set_wizard_ram_mib(2048.0);
    ui.set_wizard_ram_min_mib(512.0);
    ui.set_wizard_ram_max_mib(8192.0);
    ui.set_wizard_storage_gib(8.0);
    ui.set_wizard_storage_min_gib(1.0);
    ui.set_wizard_storage_max_gib(64.0);
    ui.set_wizard_image_installed(true);
    ui.set_wizard_download_needed(false);
    ui.set_wizard_ios_download_available(false);
    ui.set_wizard_ios_has_downloads(false);
    ui.set_wizard_downloading(false);
    ui.set_wizard_download_progress(0.0);
    ui.set_wizard_download_state("".into());
    ui.set_wizard_download_error("".into());
    ui.set_wizard_can_create(false);
    ui.set_wizard_create_reason("".into());

    cancel_wizard_download();
    WIZARD.with(|slot| {
        *slot.borrow_mut() = None;
    });
    WIZARD_BUSY.set(false);

    let weak = ui.as_weak();
    let handle = handle.clone();
    handle.spawn(async move {
        let result = load_wizard_catalog().await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            ui.set_wizard_loading(false);
            match result {
                Ok((catalog, host)) => {
                    WIZARD_HOST.with(|slot| {
                        *slot.borrow_mut() = Some(host);
                    });
                    let platform = if catalog.android_profiles.is_empty()
                        && !catalog.ios_profiles.is_empty()
                    {
                        Platform::Ios
                    } else {
                        Platform::Android
                    };
                    let limits = limits_from_host(host);
                    WIZARD.with(|slot| {
                        *slot.borrow_mut() = Some(WizardModel::new(catalog, platform, limits));
                    });
                    apply_wizard(&ui);
                }
                Err(error) => {
                    ui.set_wizard_load_error(
                        format!("Could not load devices and images: {error}").into(),
                    );
                }
            }
        });
    });
}

async fn load_wizard_catalog() -> Result<(WizardCatalog, HostResources), SimError> {
    if std::env::var("SIMRACK_FAKE").as_deref() == Ok("1") {
        return Ok((fake_wizard_catalog(), fake_host_resources()));
    }

    let runner: Arc<dyn ToolRunner> = Arc::new(RealRunner);
    let sdk_path = CONFIG.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|config| config.sdk_path.clone())
    });
    let android_provider = simrack_android::AndroidProvider::from_env_with_override(
        sdk_path.as_deref().map(std::path::Path::new),
        runner.clone(),
    );
    let ios_provider = simrack_ios::IosProvider::new(runner.clone());
    let manager = wizard_download_manager();
    let (profiles, images, ios, available_ios) = tokio::join!(
        android_provider.hardware_profiles(),
        android_provider.system_images(),
        ios_provider.catalog(),
        manager.available_ios_runtimes()
    );

    let mut catalog = WizardCatalog::default();
    let mut errors = Vec::new();

    match profiles {
        Ok(profiles) => {
            catalog.android_profiles = map_android_profiles(&profiles);
        }
        Err(error) => errors.push(format!("Android hardware: {error}")),
    }
    match images {
        Ok(images) => {
            catalog.android_images = map_android_images(&images);
        }
        Err(error) => errors.push(format!("Android system images: {error}")),
    }
    let available_ios = match available_ios {
        Ok(runtimes) => runtimes,
        Err(error) => {
            errors.push(format!("iOS runtime downloads: {error}"));
            Vec::new()
        }
    };
    match ios {
        Ok(ios) => {
            let (profiles, images) = map_ios_catalog(ios, &available_ios);
            catalog.ios_profiles = profiles;
            catalog.ios_images = images;
        }
        Err(error) => errors.push(format!("iOS: {error}")),
    }

    if catalog.android_profiles.is_empty() && catalog.ios_profiles.is_empty() {
        return Err(SimError::State(format!(
            "no device catalog is available ({})",
            errors.join("; ")
        )));
    }

    let host = detect_host(runner).await;
    Ok((catalog, host))
}

fn map_android_profiles(profiles: &[simrack_android::HardwareProfile]) -> Vec<ProfileOption> {
    let mut profiles: Vec<ProfileOption> = profiles
        .iter()
        .map(|profile| ProfileOption {
            id: profile.id.clone(),
            name: profile.name.clone(),
        })
        .collect();
    profiles.sort_by_key(|profile| (profile_rank(&profile.id), profile.id.clone()));
    profiles
}

fn map_android_images(images: &[simrack_android::SystemImage]) -> Vec<ImageOption> {
    let host_abi = simrack_android::host_abi();
    let mut images: Vec<ImageOption> = images
        .iter()
        .filter(|image| image.abi == host_abi)
        .map(|image| ImageOption {
            id: image.package.clone(),
            title: format!("API {} · {}", image.api, variant_label(&image.variant)),
            caption: format!("{} · {}", image.abi, image.version),
            api: Some(image.api),
            installed: image.installed,
            latest: image.latest,
        })
        .collect();
    images.sort_by(|left, right| {
        right
            .installed
            .cmp(&left.installed)
            .then_with(|| right.api.cmp(&left.api))
    });
    images
}

fn map_ios_catalog(
    catalog: simrack_ios::IosCatalog,
    available: &[IosRuntimeDownload],
) -> (Vec<ProfileOption>, Vec<ImageOption>) {
    let profiles = {
        let mut profiles: Vec<ProfileOption> = catalog
            .device_types
            .iter()
            .map(|device| ProfileOption {
                id: device.identifier.clone(),
                name: if device.name.is_empty() {
                    identifier_tail(&device.identifier)
                } else {
                    device.name.clone()
                },
            })
            .collect();
        profiles.sort_by_key(|profile| (profile_rank(&profile.id), profile.id.clone()));
        profiles
    };

    let mut installed: Vec<ImageOption> = catalog
        .runtimes
        .iter()
        .filter(|runtime| {
            runtime.platform.eq_ignore_ascii_case("iOS") || runtime.identifier.contains(".iOS-")
        })
        .map(|runtime| ImageOption {
            id: runtime.identifier.clone(),
            title: if runtime.name.is_empty() {
                identifier_tail(&runtime.identifier).replace('-', ".")
            } else {
                runtime.name.clone()
            },
            caption: if runtime.version.is_empty() {
                identifier_tail(&runtime.identifier)
            } else {
                runtime.version.clone()
            },
            api: None,
            installed: true,
            latest: false,
        })
        .collect();
    installed.sort_by_key(|image| std::cmp::Reverse(version_rank(&image.caption)));

    let installed_versions: std::collections::HashSet<&str> = catalog
        .runtimes
        .iter()
        .filter(|runtime| {
            runtime.platform.eq_ignore_ascii_case("iOS") || runtime.identifier.contains(".iOS-")
        })
        .map(|runtime| runtime.version.as_str())
        .collect();

    let downloadable = available
        .iter()
        .filter(|runtime| !installed_versions.contains(runtime.version.as_str()))
        .map(|runtime| ImageOption {
            id: format!("{IOS_RUNTIME_PREFIX}{}", runtime.version),
            title: format!("iOS {}", runtime.version),
            caption: format!("Download · {}", human_size(runtime.size)),
            api: None,
            installed: false,
            latest: false,
        });

    let images = installed.into_iter().chain(downloadable).collect();
    (profiles, images)
}

fn human_size(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let bytes = bytes as f64;
    if bytes >= GB {
        format!("{:.1} GB", bytes / GB)
    } else if bytes >= MB {
        format!("{:.0} MB", bytes / MB)
    } else {
        format!("{bytes:.0} B")
    }
}

fn profile_rank(id: &str) -> u8 {
    if id == "pixel_9" || id.contains("iPhone-17-Pro") {
        0
    } else if id.starts_with("pixel_") || id.contains("iPhone") {
        1
    } else if id == "medium_phone" || id.contains("iPad") {
        2
    } else {
        3
    }
}

fn variant_label(variant: &str) -> &str {
    match variant {
        "google_apis" => "Google APIs",
        "google_apis_playstore" => "Google Play",
        other => other,
    }
}

fn identifier_tail(identifier: &str) -> String {
    identifier
        .rsplit('.')
        .next()
        .unwrap_or(identifier)
        .to_string()
}

fn version_rank(version: &str) -> u64 {
    version.split('.').take(3).fold(0, |rank, part| {
        rank.saturating_mul(100)
            .saturating_add(part.parse::<u64>().unwrap_or(0))
    })
}

async fn detect_host(runner: Arc<dyn ToolRunner>) -> HostResources {
    let ram_bytes = runner
        .run(ToolCommand::new("sysctl").args(["-n", "hw.memsize"]))
        .await
        .ok()
        .filter(|output| output.success())
        .and_then(|output| output.stdout_lossy().trim().parse::<u64>().ok())
        .unwrap_or(16 * WIZARD_GIB);

    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("/"));
    let free_disk_bytes = runner
        .run(ToolCommand::new("df").arg("-k").arg(home))
        .await
        .ok()
        .filter(|output| output.success())
        .and_then(|output| parse_df_available(&output.stdout_lossy()))
        .unwrap_or(64 * WIZARD_GIB);

    HostResources {
        ram_bytes,
        free_disk_bytes,
        cpu_cores: std::thread::available_parallelism()
            .map(|count| count.get() as u32)
            .unwrap_or(1),
    }
}

fn limits_from_host(host: HostResources) -> WizardLimits {
    WizardLimits {
        ram_min_mib: simrack_android::MIN_RAM_BYTES / WIZARD_MIB,
        ram_max_mib: (host.ram_bytes / 2 / WIZARD_MIB)
            .max(simrack_android::MIN_RAM_BYTES / WIZARD_MIB),
        storage_min_gib: simrack_android::MIN_DISK_BYTES / WIZARD_GIB,
        storage_max_gib: (host.free_disk_bytes / WIZARD_GIB)
            .max(simrack_android::MIN_DISK_BYTES / WIZARD_GIB),
    }
}

fn fake_host_resources() -> HostResources {
    HostResources {
        ram_bytes: 16 * WIZARD_GIB,
        free_disk_bytes: 512 * WIZARD_GIB,
        cpu_cores: 8,
    }
}

fn fake_wizard_catalog() -> WizardCatalog {
    WizardCatalog {
        android_profiles: vec![
            ProfileOption {
                id: "pixel_9".to_string(),
                name: "Pixel 9".to_string(),
            },
            ProfileOption {
                id: "pixel_tablet".to_string(),
                name: "Pixel Tablet".to_string(),
            },
        ],
        android_images: vec![ImageOption {
            id: "system-images;android-36;google_apis;arm64-v8a".to_string(),
            title: "API 36 · Google APIs".to_string(),
            caption: "arm64-v8a · 7.0.0".to_string(),
            api: Some(36),
            installed: true,
            latest: true,
        }],
        ios_profiles: vec![ProfileOption {
            id: "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro".to_string(),
            name: "iPhone 17 Pro".to_string(),
        }],
        ios_images: vec![ImageOption {
            id: "com.apple.CoreSimulator.SimRuntime.iOS-26-2".to_string(),
            title: "iOS 26.2".to_string(),
            caption: "26.2".to_string(),
            api: None,
            installed: true,
            latest: true,
        }],
    }
}

fn mutate_wizard(ui: &MainWindow, mutate: impl FnOnce(&mut WizardModel)) {
    WIZARD.with(|slot| {
        if let Some(model) = slot.borrow_mut().as_mut() {
            mutate(model);
        }
    });
    apply_wizard(ui);
}

fn apply_wizard(ui: &MainWindow) {
    WIZARD.with(|slot| {
        let model = slot.borrow();
        let Some(model) = model.as_ref() else {
            return;
        };

        ui.set_wizard_steps(rows_model(model.step_rows()));
        ui.set_wizard_step(model.step().index() as i32);
        ui.set_wizard_platform(
            match model.platform() {
                Platform::Ios => "ios",
                Platform::Android => "android",
            }
            .into(),
        );
        ui.set_wizard_hardware(rows_model(model.hardware_rows()));
        ui.set_wizard_images(rows_model(model.image_rows()));
        ui.set_wizard_hardware_id(model.selected_hardware_id().unwrap_or_default().into());
        ui.set_wizard_image_id(model.selected_image_id().unwrap_or_default().into());
        ui.set_wizard_name(model.name().into());
        ui.set_wizard_name_error(model.name_error().unwrap_or_default().into());
        ui.set_wizard_resources_visible(model.resources_visible());

        let limits = model.limits();
        ui.set_wizard_ram_mib(model.ram_mib() as f32);
        ui.set_wizard_ram_min_mib(limits.ram_min_mib as f32);
        ui.set_wizard_ram_max_mib(limits.ram_max_mib as f32);
        ui.set_wizard_storage_gib(model.storage_gib() as f32);
        ui.set_wizard_storage_min_gib(limits.storage_min_gib as f32);
        ui.set_wizard_storage_max_gib(limits.storage_max_gib as f32);

        ui.set_wizard_image_installed(model.image_installed());
        ui.set_wizard_download_needed(model.download_needed());
        ui.set_wizard_ios_download_available(model.ios_download_available());
        ui.set_wizard_ios_has_downloads(model.ios_has_downloads());
        ui.set_wizard_downloading(model.downloading());

        let (progress, state, error) = match model.download() {
            Some(download) => {
                let state = if download.failed.is_some() {
                    "Download failed"
                } else if download.finalizing {
                    "Finalizing…"
                } else {
                    "Downloading…"
                };
                (
                    download.progress_percent as f32 / 100.0,
                    state.to_string(),
                    download.failed.clone().unwrap_or_default(),
                )
            }
            None => (0.0, String::new(), String::new()),
        };
        ui.set_wizard_download_progress(progress);
        ui.set_wizard_download_state(state.into());
        ui.set_wizard_download_error(error.into());

        let busy = WIZARD_BUSY.get();
        ui.set_wizard_can_create(model.can_create() && !busy);
        ui.set_wizard_create_reason(
            if busy {
                "Creating the device…".to_string()
            } else {
                model.create_reason()
            }
            .into(),
        );
    });
}

fn rows_model<T: Clone + 'static>(rows: Vec<T>) -> slint::ModelRc<T> {
    slint::ModelRc::from(Rc::new(slint::VecModel::from(rows)))
}

fn cancel_wizard_download() {
    if let Some(cancel) = WIZARD_CANCEL.with(|slot| slot.borrow_mut().take()) {
        cancel.notify_one();
    }
}

fn wizard_download_manager() -> DownloadManager {
    let sdk_path = CONFIG.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|config| config.sdk_path.clone())
    });
    DownloadManager::from_env_with_override(
        sdk_path.as_deref().map(std::path::Path::new),
        Arc::new(RealRunner),
    )
}

fn start_wizard_download(ui: &MainWindow, choice: LicenseChoice, handle: &Handle) {
    let request = WIZARD.with(|slot| {
        let mut slot = slot.borrow_mut();
        let model = slot.as_mut()?;
        let platform = model.platform();
        let image = model.selected_image_id().map(str::to_string);
        if !model.start_download() {
            return None;
        }
        Some((platform, image))
    });
    let Some((platform, image)) = request else {
        return;
    };

    if platform == Platform::Ios {
        let version = image
            .as_deref()
            .and_then(|id| id.strip_prefix(IOS_RUNTIME_PREFIX))
            .map(str::to_string);
        run_ios_download(ui, version, handle);
        return;
    }
    let Some(package) = image else {
        return;
    };

    apply_wizard(ui);
    let cancel = Arc::new(Notify::new());
    WIZARD_CANCEL.with(|slot| {
        *slot.borrow_mut() = Some(cancel.clone());
    });

    let weak = ui.as_weak();
    let handle = handle.clone();
    handle.spawn(async move {
        let manager = wizard_download_manager();
        let license_text = Arc::new(std::sync::Mutex::new(None::<String>));
        let license_slot = license_text.clone();
        let progress_weak = weak.clone();

        let result = manager
            .install_android(&package, choice, None, cancel, move |event| match event {
                DownloadEvent::Update(download) => {
                    push_wizard_download(progress_weak.clone(), download);
                }
                DownloadEvent::LicenseRequired { text } => {
                    if let Ok(mut slot) = license_slot.lock() {
                        *slot = Some(text);
                    }
                }
            })
            .await;

        let text = license_text
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
            .unwrap_or_default();

        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            WIZARD_CANCEL.with(|slot| {
                slot.borrow_mut().take();
            });
            match result {
                Ok(download) if download.state == DownloadState::AwaitingLicense => {
                    WIZARD.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.download_cancelled();
                        }
                    });
                    apply_wizard(&ui);
                    show_wizard_license(&ui, text);
                }
                Ok(download) if download.state == DownloadState::Completed => {
                    WIZARD.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.mark_image_installed();
                        }
                    });
                    apply_wizard(&ui);
                }
                Ok(download) if download.state == DownloadState::Cancelled => {
                    WIZARD.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.download_cancelled();
                        }
                    });
                    apply_wizard(&ui);
                }
                Ok(download) => {
                    WIZARD.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.download_failed(format!("{}", download.state));
                        }
                    });
                    apply_wizard(&ui);
                }
                Err(error) => {
                    WIZARD.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.download_failed(format!("{error}"));
                        }
                    });
                    apply_wizard(&ui);
                }
            }
        });
    });
}

fn start_ios_runtime_download(ui: &MainWindow, handle: &Handle) {
    let started = WIZARD.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(model) = slot.as_mut() else {
            return false;
        };
        model.start_ios_download()
    });
    if started {
        run_ios_download(ui, None, handle);
    }
}

fn run_ios_download(ui: &MainWindow, version: Option<String>, handle: &Handle) {
    apply_wizard(ui);
    let cancel = Arc::new(Notify::new());
    WIZARD_CANCEL.with(|slot| {
        *slot.borrow_mut() = Some(cancel.clone());
    });

    let weak = ui.as_weak();
    let handle = handle.clone();
    handle.spawn(async move {
        let manager = wizard_download_manager();
        let progress_weak = weak.clone();
        let requested_version = version.clone();
        let result = manager
            .download_ios("iOS", version.as_deref(), cancel, move |event| {
                if let DownloadEvent::Update(download) = event {
                    push_wizard_download(progress_weak.clone(), download);
                }
            })
            .await;

        let completed =
            matches!(&result, Ok(download) if download.state == DownloadState::Completed);
        let refreshed = if completed {
            Some(load_wizard_catalog().await)
        } else {
            None
        };

        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            WIZARD_CANCEL.with(|slot| {
                slot.borrow_mut().take();
            });
            match result {
                Ok(download) if download.state == DownloadState::Completed => {
                    let reason = match refreshed {
                        Some(Ok((catalog, _))) => {
                            WIZARD.with(|slot| {
                                if let Some(model) = slot.borrow_mut().as_mut() {
                                    model.apply_catalog_selecting(
                                        catalog,
                                        requested_version.as_deref(),
                                    );
                                }
                            });
                            None
                        }
                        Some(Err(error)) => Some(format!(
                            "The runtime downloaded, but the list could not refresh: {error}"
                        )),
                        None => None,
                    };
                    if let Some(reason) = reason {
                        WIZARD.with(|slot| {
                            if let Some(model) = slot.borrow_mut().as_mut() {
                                model.download_failed(reason);
                            }
                        });
                    }
                    apply_wizard(&ui);
                }
                Ok(download) if download.state == DownloadState::Cancelled => {
                    WIZARD.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.download_cancelled();
                        }
                    });
                    apply_wizard(&ui);
                }
                Ok(download) => {
                    WIZARD.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.download_failed(format!("{}", download.state));
                        }
                    });
                    apply_wizard(&ui);
                }
                Err(error) => {
                    WIZARD.with(|slot| {
                        if let Some(model) = slot.borrow_mut().as_mut() {
                            model.download_failed(format!("{error}"));
                        }
                    });
                    apply_wizard(&ui);
                }
            }
        });
    });
}

fn push_wizard_download(weak: slint::Weak<MainWindow>, download: Download) {
    let _ = slint::invoke_from_event_loop(move || {
        let Some(ui) = weak.upgrade() else {
            return;
        };
        WIZARD.with(|slot| {
            if let Some(model) = slot.borrow_mut().as_mut() {
                model.update_download(
                    download.progress.unwrap_or(0.0),
                    download.state == DownloadState::Finalizing,
                );
            }
        });
        apply_wizard(&ui);
    });
}

fn show_wizard_license(ui: &MainWindow, text: String) {
    DIALOG_INTENT.with(|slot| {
        *slot.borrow_mut() = Some(DialogIntent::AcceptWizardLicense);
    });
    ui.set_dialog_title("Android SDK license".into());
    ui.set_dialog_message(
        if text.trim().is_empty() {
            "A license must be accepted before installing this image.".to_string()
        } else {
            text
        }
        .into(),
    );
    ui.set_dialog_confirm_label("Accept".into());
    ui.set_dialog_destructive(false);
    ui.set_dialog_open(true);
}

fn create_wizard_device(ui: &MainWindow, handle: &Handle) {
    if WIZARD_BUSY.get() {
        return;
    }

    let prepared = WIZARD.with(|slot| {
        let slot = slot.borrow();
        let model = slot.as_ref()?;
        if !model.can_create() {
            return None;
        }
        let request = model.create_request()?;
        let resources = if model.resources_visible() {
            Some((model.ram_mib(), model.storage_gib()))
        } else {
            None
        };
        let host = WIZARD_HOST.with(|slot| *slot.borrow())?;
        Some((request, resources, host, model.platform()))
    });
    let Some((request, resources, host, platform)) = prepared else {
        return;
    };
    let Some(providers) = PROVIDERS.with(|slot| slot.borrow().clone()) else {
        return;
    };

    WIZARD_BUSY.set(true);
    apply_wizard(ui);

    let weak = ui.as_weak();
    let handle = handle.clone();
    handle.spawn(async move {
        let provider = match platform {
            Platform::Ios => providers.ios,
            Platform::Android => providers.android,
        };
        let result = create_and_apply(&provider, &request, resources, &host).await;
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            WIZARD_BUSY.set(false);
            match result {
                Ok(id) => {
                    PENDING_SELECT.with(|slot| {
                        *slot.borrow_mut() = Some(id.to_string());
                    });
                    WIZARD.with(|slot| {
                        *slot.borrow_mut() = None;
                    });
                    ui.set_wizard_open(false);
                    REFRESH.with(|slot| {
                        if let Some(refresh) = slot.borrow().as_ref() {
                            refresh.request_refresh();
                        }
                    });
                    ui.set_status_text(format!("Creating {}…", id.value()).into());
                }
                Err(error) => {
                    apply_wizard(&ui);
                    show_toast(
                        &ui,
                        format!("Could not create the device: {error}"),
                        &error.fix_hint().unwrap_or_default(),
                        "",
                    );
                }
            }
        });
    });
}

async fn create_and_apply(
    provider: &Arc<dyn DeviceProvider>,
    request: &CreateRequest,
    resources: Option<(u64, u64)>,
    host: &HostResources,
) -> Result<DeviceId, SimError> {
    let id = provider
        .create(&CreateOptions {
            name: request.name.clone(),
            device_type: request.device_type.clone(),
            runtime: request.runtime.clone(),
        })
        .await?;

    if let Some((ram_mib, storage_gib)) = resources {
        let path =
            simrack_android::default_avd_home().join(format!("{}.avd/config.ini", request.name));
        let mut config = simrack_android::ConfigIni::load(&path)?;
        config.set_ram(ram_mib.saturating_mul(WIZARD_MIB), host)?;
        config.set_disk(storage_gib.saturating_mul(WIZARD_GIB), host)?;
        config.write_atomic(&path)?;
    }

    Ok(id)
}

fn apply_pins(devices: &[Device]) -> Vec<Device> {
    let pinned = CONFIG.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|config| config.pinned.clone())
            .unwrap_or_default()
    });
    let mut devices = devices.to_vec();
    for device in &mut devices {
        device.pinned = pinned.iter().any(|id| id == &device.id.to_string());
    }
    devices
}

fn toggle_pin(ui: &MainWindow, id: &str, handle: &Handle) {
    let pinned = CONFIG.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(config) = slot.as_mut() else {
            return false;
        };
        if let Some(index) = config.pinned.iter().position(|pinned| pinned == id) {
            config.pinned.remove(index);
            false
        } else {
            config.pinned.push(id.to_string());
            true
        }
    });

    SIDEBAR.with(|model| model.borrow_mut().set_pinned(id, pinned));
    ui.set_device_rows(SIDEBAR.with(|model| model.borrow().model()));
    refresh_console(ui);
    rebuild_tray();
    persist_config(handle);
}

fn rebuild_tray() {
    let Some(tray) = TRAY.with(|slot| slot.borrow().clone()) else {
        return;
    };
    let Some(tray) = tray.upgrade() else {
        return;
    };

    let devices = SIDEBAR.with(|model| model.borrow().devices().to_vec());
    let pinned = CONFIG.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|config| config.pinned.clone())
            .unwrap_or_default()
    });
    let focused = SIDEBAR.with(|model| {
        model
            .borrow()
            .selected_device()
            .map(|device| device.id.clone())
    });
    let menu = TrayMenu::build(&devices, &pinned, focused.as_ref());

    let changed = TRAY_SIGNATURE.with(|signature| {
        let mut signature = signature.borrow_mut();
        if *signature == menu.signature {
            false
        } else {
            *signature = menu.signature.clone();
            true
        }
    });
    if changed {
        let rows: Vec<TrayEntry> = menu
            .pinned
            .iter()
            .map(|entry| TrayEntry {
                key: entry.key.clone().into(),
                title: entry.title.clone().into(),
                enabled: entry.enabled,
            })
            .collect();
        tray.set_pinned_items(rows_model(rows));
        tray.set_screenshot_enabled(menu.screenshot_enabled);
    }

    let visible = CONFIG.with(|slot| {
        slot.borrow()
            .as_ref()
            .is_none_or(|config| config.show_in_menu_bar)
    });
    if visible {
        let _ = tray.show();
    } else {
        let _ = tray.hide();
    }
}

fn handle_tray_action(ui: &MainWindow, key: &str, handle: &Handle) {
    match TrayMenu::action(key) {
        TrayAction::OpenWindow => {
            ui.window().set_minimized(false);
            let _ = ui.show();
        }
        TrayAction::Quit => {
            let _ = slint::quit_event_loop();
        }
        TrayAction::Screenshot => handle_action(ui, "screenshot", handle),
        TrayAction::Boot(id) | TrayAction::Stop(id) => {
            let selected = id.to_string();
            SIDEBAR.with(|model| model.borrow_mut().select(&selected));
            apply_sidebar_selection(ui);
            load_runtime_controls_for_selection(ui, handle);
            let action = if matches!(TrayMenu::action(key), TrayAction::Boot(_)) {
                "boot"
            } else {
                "shutdown"
            };
            handle_action(ui, action, handle);
        }
        TrayAction::None => {}
    }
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
    ui.set_console_pinned(selected.as_ref().is_some_and(|device| device.pinned));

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

#[cfg(test)]
mod ios_catalog_tests {
    use super::*;

    #[test]
    fn installed_and_available_ios_runtimes_are_merged() {
        let catalog = simrack_ios::IosCatalog {
            device_types: vec![simrack_ios::IosDeviceType {
                identifier: "com.apple.CoreSimulator.SimDeviceType.iPhone-17-Pro".to_string(),
                name: "iPhone 17 Pro".to_string(),
            }],
            runtimes: vec![simrack_ios::IosRuntime {
                identifier: "com.apple.CoreSimulator.SimRuntime.iOS-26-2".to_string(),
                name: "iOS 26.2".to_string(),
                version: "26.2".to_string(),
                platform: "iOS".to_string(),
                is_available: true,
            }],
        };
        let available = vec![
            IosRuntimeDownload {
                version: "26.2".to_string(),
                build: "23C54".to_string(),
                size: 8_000_000_000,
            },
            IosRuntimeDownload {
                version: "27.2".to_string(),
                build: "24B8117".to_string(),
                size: 8_300_000_000,
            },
        ];

        let (_, images) = map_ios_catalog(catalog, &available);
        assert_eq!(images.len(), 2);
        assert!(images[0].installed);
        assert_eq!(images[0].title, "iOS 26.2");
        assert!(!images[1].installed);
        assert_eq!(images[1].title, "iOS 27.2");
        assert_eq!(images[1].id, "ios-runtime:27.2");
        assert!(images[1].caption.contains("7.7 GB"));
    }
}
