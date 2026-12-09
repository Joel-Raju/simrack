use i_slint_backend_testing::ElementHandle;
use simrack_ui::PaletteRow;
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, ModelRc, VecModel};

fn press(ui: &impl ComponentHandle, key: Key) {
    ui.window()
        .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
}

#[test]
fn key_click_and_keyboard_activate() {
    i_slint_backend_testing::init_no_event_loop();
    let probe = simrack_ui::KeyProbe::new().unwrap();
    probe.show().unwrap();

    let button = ElementHandle::find_by_accessible_label(&probe, "Boot")
        .next()
        .expect("the key exposes its label");
    button.invoke_accessible_default_action();
    assert_eq!(probe.get_clicks(), 1);

    probe.invoke_focus_key();
    press(&probe, Key::Space);
    assert_eq!(probe.get_clicks(), 2);

    press(&probe, Key::Return);
    assert_eq!(probe.get_clicks(), 3);
}

#[test]
fn disabled_key_does_not_fire() {
    i_slint_backend_testing::init_no_event_loop();
    let probe = simrack_ui::KeyProbe::new().unwrap();
    probe.show().unwrap();
    probe.set_key_enabled(false);

    let button = ElementHandle::find_by_accessible_label(&probe, "Boot")
        .next()
        .expect("the key exposes its label");
    button.invoke_accessible_default_action();
    assert_eq!(probe.get_clicks(), 0);

    probe.invoke_focus_key();
    press(&probe, Key::Space);
    assert_eq!(probe.get_clicks(), 0);
}

#[test]
fn switch_toggles_by_click_and_keyboard() {
    i_slint_backend_testing::init_no_event_loop();
    let probe = simrack_ui::SwitchProbe::new().unwrap();
    probe.show().unwrap();

    let control = ElementHandle::find_by_accessible_label(&probe, "Record")
        .next()
        .expect("the switch exposes its label");
    control.invoke_accessible_default_action();
    assert!(probe.get_checked_state());
    assert_eq!(probe.get_changes(), 1);

    probe.invoke_focus_switch();
    press(&probe, Key::Space);
    assert!(!probe.get_checked_state());
    assert_eq!(probe.get_changes(), 2);
}

#[test]
fn slider_steps_with_arrow_keys() {
    i_slint_backend_testing::init_no_event_loop();
    let probe = simrack_ui::SliderProbe::new().unwrap();
    probe.show().unwrap();
    assert_eq!(probe.get_current(), 50.0);

    probe.invoke_focus_slider();
    press(&probe, Key::RightArrow);
    assert_eq!(probe.get_current(), 51.0);

    press(&probe, Key::LeftArrow);
    assert_eq!(probe.get_current(), 50.0);

    press(&probe, Key::End);
    assert_eq!(probe.get_current(), 100.0);

    press(&probe, Key::Home);
    assert_eq!(probe.get_current(), 0.0);
}

#[test]
fn focus_moves_in_declaration_order() {
    i_slint_backend_testing::init_no_event_loop();
    let probe = simrack_ui::FocusOrderProbe::new().unwrap();
    probe.show().unwrap();

    probe.invoke_focus_first();
    assert_eq!(probe.get_focused_index(), 0);

    press(&probe, Key::Tab);
    assert_eq!(probe.get_focused_index(), 1);

    press(&probe, Key::Tab);
    assert_eq!(probe.get_focused_index(), 2);
}

#[test]
fn pill_and_device_card_use_accessible_actions() {
    i_slint_backend_testing::init_no_event_loop();

    let pill = simrack_ui::PillProbe::new().unwrap();
    pill.show().unwrap();
    ElementHandle::find_by_accessible_label(&pill, "All")
        .next()
        .expect("the pill exposes its label")
        .invoke_accessible_default_action();
    assert_eq!(pill.get_clicks(), 1);

    let card = simrack_ui::DeviceCardProbe::new().unwrap();
    card.show().unwrap();
    ElementHandle::find_by_accessible_label(&card, "iPhone 17 Pro · iOS 26.2 · Booted")
        .next()
        .expect("the card exposes its label")
        .invoke_accessible_default_action();
    assert_eq!(card.get_clicks(), 1);
}

#[test]
fn sidebar_empty_state_is_visible() {
    i_slint_backend_testing::init_no_event_loop();
    let sidebar = simrack_ui::SidebarProbe::new().unwrap();
    sidebar.show().unwrap();

    ElementHandle::find_by_accessible_label(&sidebar, "No devices yet")
        .next()
        .expect("the empty state has an accessible label");
}

#[test]
fn palette_arrow_navigation_and_enter_choose() {
    i_slint_backend_testing::init_no_event_loop();
    let probe = simrack_ui::PaletteProbe::new().unwrap();
    probe.set_rows(ModelRc::new(VecModel::from(vec![
        PaletteRow {
            key: "device:a".into(),
            title: "A".into(),
            subtitle: "Booted".into(),
            group: "Devices".into(),
            enabled: true,
            reason: "".into(),
            kind: "device".into(),
        },
        PaletteRow {
            key: "device:b".into(),
            title: "B".into(),
            subtitle: "Booted".into(),
            group: "Devices".into(),
            enabled: true,
            reason: "".into(),
            kind: "device".into(),
        },
    ])));
    probe.show().unwrap();

    press(&probe, Key::DownArrow);
    press(&probe, Key::Return);

    assert_eq!(probe.get_chosen_key(), "device:b");
    assert_eq!(probe.get_chosen_count(), 1);
}

#[test]
fn wizard_shows_the_ios_runtime_download_action() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = simrack_ui::MainWindow::new().unwrap();
    ui.set_wizard_open(true);
    ui.set_wizard_loading(false);
    ui.set_wizard_step(2);
    ui.set_wizard_platform("ios".into());
    ui.set_wizard_ios_download_available(true);
    ui.set_wizard_downloading(false);
    ui.show().unwrap();

    ElementHandle::find_by_accessible_label(&ui, "Download iOS runtime")
        .next()
        .expect("the wizard offers an iOS runtime download");
}

#[test]
fn wizard_hides_the_latest_runtime_action_when_downloadable_rows_exist() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = simrack_ui::MainWindow::new().unwrap();
    ui.set_wizard_open(true);
    ui.set_wizard_loading(false);
    ui.set_wizard_step(2);
    ui.set_wizard_platform("ios".into());
    ui.set_wizard_ios_download_available(true);
    ui.set_wizard_ios_has_downloads(true);
    ui.set_wizard_downloading(false);
    ui.show().unwrap();

    assert!(
        ElementHandle::find_by_accessible_label(&ui, "Download iOS runtime")
            .next()
            .is_none()
    );
}

#[test]
fn main_window_renders_the_console_and_runtime_cards() {
    i_slint_backend_testing::init_no_event_loop();
    let ui = simrack_ui::MainWindow::new().unwrap();
    ui.set_selected_id("android:Pixel_9a".into());
    ui.set_console_eyebrow("BOOTED · Android 16".into());
    ui.set_console_name("Pixel 9a".into());
    ui.set_console_caption("PORTRAIT · LIGHT".into());
    ui.set_location_enabled(true);
    ui.set_location_can_clear(false);
    ui.set_open_url_enabled(true);
    ui.set_push_visible(true);
    ui.set_push_enabled(true);
    ui.set_appearance_enabled(true);
    ui.set_airplane_visible(true);
    ui.set_clean_status_visible(true);
    ui.set_appearance_dark(true);
    ui.set_airplane_mode(false);
    ui.set_clean_status_bar(true);
    ui.set_media_enabled(true);
    ui.set_camera_visible(true);
    ui.set_camera_enabled(true);
    ui.set_camera_mode("virtualscene".into());
    ui.show().unwrap();
}
