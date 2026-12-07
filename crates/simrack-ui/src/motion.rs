//! Motion token tests: reduced motion must collapse every duration to zero.

#[cfg(test)]
mod tests {
    #[test]
    fn motion_reduced_collapses_all_durations() {
        i_slint_backend_testing::init_no_event_loop();
        let probe = crate::MotionProbe::new().unwrap();

        probe.set_reduced_motion(false);
        let durations = [
            probe.get_press(),
            probe.get_release(),
            probe.get_state(),
            probe.get_switch(),
            probe.get_panel(),
            probe.get_toast_in(),
            probe.get_toast_out(),
            probe.get_pulse(),
        ];
        assert!(durations.iter().all(|duration| *duration > 0));
        assert!(probe.get_pulse_enabled());

        probe.set_reduced_motion(true);
        let durations = [
            probe.get_press(),
            probe.get_release(),
            probe.get_state(),
            probe.get_switch(),
            probe.get_panel(),
            probe.get_toast_in(),
            probe.get_toast_out(),
            probe.get_pulse(),
        ];
        assert!(
            durations.iter().all(|duration| *duration == 0),
            "reduced motion must zero every duration"
        );
        assert!(!probe.get_pulse_enabled());
    }

    #[test]
    fn motion_led_pulse_stops_under_reduced_motion() {
        i_slint_backend_testing::init_no_event_loop();
        let probe = crate::LedProbe::new().unwrap();

        probe.set_reduced_motion(false);
        assert!(probe.get_pulse_active());

        probe.set_reduced_motion(true);
        assert!(!probe.get_pulse_active());
    }
}
