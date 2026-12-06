slint::include_modules!();

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = std::time::Instant::now();
    let window = MainWindow::new()?;
    let tray = AppTray::new()?;

    let weak = window.as_weak();
    tray.on_show_window(move || {
        if let Some(window) = weak.upgrade() {
            let _ = window.show();
        }
    });
    tray.on_quit_app(|| {
        let _ = slint::quit_event_loop();
    });
    window.on_quit_app(|| {
        let _ = slint::quit_event_loop();
    });

    window.show()?;
    tray.show()?;

    let _ = slint::invoke_from_event_loop(move || {
        eprintln!("interactive_ms={}", start.elapsed().as_millis());
    });

    if let Ok(millis) = std::env::var("SPIKE_EXIT_AFTER_MS") {
        if let Ok(millis) = millis.parse::<u64>() {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(millis));
                let _ = slint::invoke_from_event_loop(|| {
                    let _ = slint::quit_event_loop();
                });
            });
        }
    }

    slint::run_event_loop()?;
    Ok(())
}
