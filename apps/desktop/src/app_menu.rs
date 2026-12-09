//! Replace winit's standard "About SimRack" menu action with the in-app
//! Settings → About page (which carries the AboutSlint attribution widget).

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicBool, Ordering};

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject};
    use objc2::{define_class, msg_send, sel, AnyThread};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;

    pub static ABOUT_REQUESTED: AtomicBool = AtomicBool::new(false);
    static INSTALLED: AtomicBool = AtomicBool::new(false);

    struct HandlerIvars;

    define_class!(
        // SAFETY: NSObject has no subclassing requirements and the handler has
        // no Drop implementation.
        #[unsafe(super(NSObject))]
        #[name = "SimRackMenuHandler"]
        #[ivars = HandlerIvars]
        struct MenuHandler;

        impl MenuHandler {
            #[unsafe(method(showAbout:))]
            fn show_about(&self, _sender: Option<&NSObject>) {
                ABOUT_REQUESTED.store(true, Ordering::SeqCst);
            }
        }
    );

    impl MenuHandler {
        fn new() -> Retained<Self> {
            let this = Self::alloc().set_ivars(HandlerIvars);
            unsafe { msg_send![super(this), init] }
        }
    }

    thread_local! {
        static HANDLER: RefCell<Option<Retained<MenuHandler>>> = const { RefCell::new(None) };
    }

    /// Find the app menu's About item and point it at the Slint handler.
    pub fn install_about_menu_handler() {
        if INSTALLED.load(Ordering::SeqCst) {
            return;
        }
        let Some(main_thread) = MainThreadMarker::new() else {
            return;
        };
        let app = NSApplication::sharedApplication(main_thread);
        let Some(menu) = app.mainMenu() else {
            return;
        };
        let Some(app_item) = menu.itemAtIndex(0) else {
            return;
        };
        let Some(app_menu) = app_item.submenu() else {
            return;
        };

        for index in 0..app_menu.numberOfItems() {
            let Some(item) = app_menu.itemAtIndex(index) else {
                continue;
            };
            let title = item.title().to_string();
            if !title.starts_with("About ") {
                continue;
            }

            let handler = MenuHandler::new();
            let target: &AnyObject =
                unsafe { &*(&*handler as *const MenuHandler as *const AnyObject) };
            unsafe {
                item.setTarget(Some(target));
                item.setAction(Some(sel!(showAbout:)));
            }
            HANDLER.with(|slot| {
                *slot.borrow_mut() = Some(handler);
            });
            INSTALLED.store(true, Ordering::SeqCst);
            tracing::debug!(%title, "patched the macOS About menu item");
            return;
        }
    }
}

#[cfg(target_os = "macos")]
pub use mac::{install_about_menu_handler, ABOUT_REQUESTED};

#[cfg(not(target_os = "macos"))]
pub static ABOUT_REQUESTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(not(target_os = "macos"))]
pub fn install_about_menu_handler() {}
