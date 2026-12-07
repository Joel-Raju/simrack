//! Single source of truth for SimRack keyboard shortcuts.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShortcutAction {
    Palette,
    NewDevice,
    Screenshot,
    Record,
    RotateLeft,
    RotateRight,
    Restart,
    Delete,
    NextDevice,
    PreviousDevice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcut {
    pub action: ShortcutAction,
    pub keys: &'static str,
    pub label: &'static str,
}

pub const SHORTCUTS: &[Shortcut] = &[
    Shortcut {
        action: ShortcutAction::Palette,
        keys: "⌘K",
        label: "Command palette",
    },
    Shortcut {
        action: ShortcutAction::NewDevice,
        keys: "⌘N",
        label: "New device",
    },
    Shortcut {
        action: ShortcutAction::Screenshot,
        keys: "⌘S",
        label: "Screenshot",
    },
    Shortcut {
        action: ShortcutAction::Record,
        keys: "⌘R",
        label: "Record",
    },
    Shortcut {
        action: ShortcutAction::RotateLeft,
        keys: "⌘←",
        label: "Rotate left",
    },
    Shortcut {
        action: ShortcutAction::RotateRight,
        keys: "⌘→",
        label: "Rotate right",
    },
    Shortcut {
        action: ShortcutAction::Restart,
        keys: "⌘⇧R",
        label: "Restart",
    },
    Shortcut {
        action: ShortcutAction::Delete,
        keys: "⌘⌫",
        label: "Delete device",
    },
    Shortcut {
        action: ShortcutAction::NextDevice,
        keys: "⌘]",
        label: "Next device",
    },
    Shortcut {
        action: ShortcutAction::PreviousDevice,
        keys: "⌘[",
        label: "Previous device",
    },
];

/// macOS shortcuts SimRack must not shadow.
pub const MACOS_DENY_LIST: &[&str] = &[
    "⌘Space",
    "⌘Tab",
    "⌘Q",
    "⌘W",
    "⌘M",
    "⌘H",
    "⌘⌥Esc",
    "⌘C",
    "⌘V",
    "⌘X",
    "⌘A",
    "⌘Z",
    "⌘,",
];

/// Global shortcuts are inert while a text field or the palette input has
/// focus. The palette's own keys are handled inside the palette.
pub fn globally_enabled(search_focused: bool, palette_open: bool) -> bool {
    !search_focused && !palette_open
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    use slint::ComponentHandle;

    #[test]
    fn shortcuts_are_unique() {
        let mut seen = BTreeSet::new();
        for shortcut in SHORTCUTS {
            assert!(
                seen.insert(shortcut.keys),
                "duplicate shortcut {}",
                shortcut.keys
            );
        }
    }

    #[test]
    fn shortcuts_do_not_shadow_macos_system_shortcuts() {
        for shortcut in SHORTCUTS {
            assert!(
                !MACOS_DENY_LIST.contains(&shortcut.keys),
                "{} shadows a macOS system shortcut",
                shortcut.keys
            );
        }
    }

    #[test]
    fn shortcuts_are_inert_with_text_focus_or_palette_open() {
        assert!(globally_enabled(false, false));
        assert!(!globally_enabled(true, false));
        assert!(!globally_enabled(false, true));
        assert!(!globally_enabled(true, true));
    }

    #[test]
    fn shortcuts_bindings_fire_for_a_focused_child() {
        i_slint_backend_testing::init_no_event_loop();

        let probe = crate::ShortcutProbe::new().unwrap();
        probe.show().unwrap();
        probe.invoke_focus_input();
        press_command_k(&probe);
        assert_eq!(probe.get_palette_count(), 1);

        probe.invoke_focus_scope();
        press_command_k(&probe);
        assert_eq!(probe.get_palette_count(), 2);

        let forward = crate::ShortcutProbeForward::new().unwrap();
        forward.show().unwrap();
        press_command_k(&forward);
        assert_eq!(
            forward.get_palette_count(),
            1,
            "forward-focus should make shortcuts work without an explicit focus call"
        );

        forward.invoke_focus_input();
        press_command_k(&forward);
        assert_eq!(forward.get_palette_count(), 2);
    }

    // Slint maps the macOS Command key to the `Control` modifier on Apple
    // platforms, so `@keys(Control + K)` is Cmd+K in the UI.
    fn press_command_k(ui: &impl slint::ComponentHandle) {
        use slint::platform::{Key, WindowEvent};
        for text in [Key::Control.into(), "k".into()] {
            ui.window().dispatch_event(WindowEvent::KeyPressed { text });
        }
        for text in ["k".into(), Key::Control.into()] {
            ui.window()
                .dispatch_event(WindowEvent::KeyReleased { text });
        }
    }

    #[test]
    fn shortcuts_dialog_escape_cancels() {
        i_slint_backend_testing::init_no_event_loop();
        let probe = crate::DialogProbe::new().unwrap();
        probe.show().unwrap();

        use slint::platform::{Key, WindowEvent};
        probe.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Escape.into(),
        });
        assert_eq!(probe.get_cancelled_count(), 1);
    }

    #[test]
    fn shortcuts_focus_order_matches_the_sidebar_console_flow() {
        i_slint_backend_testing::init_no_event_loop();
        let probe = crate::ShortcutFocusProbe::new().unwrap();
        probe.show().unwrap();
        probe.invoke_focus_search();
        assert_eq!(probe.get_focused_index(), 0);

        press_tab(&probe);
        assert_eq!(probe.get_focused_index(), 1);

        press_tab(&probe);
        assert_eq!(probe.get_focused_index(), 2);

        press_tab(&probe);
        assert_eq!(probe.get_focused_index(), 3);
    }

    fn press_tab(probe: &crate::ShortcutFocusProbe) {
        use slint::platform::{Key, WindowEvent};
        use slint::ComponentHandle;
        probe.window().dispatch_event(WindowEvent::KeyPressed {
            text: Key::Tab.into(),
        });
    }
}
