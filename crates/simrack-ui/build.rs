fn main() {
    println!("cargo:rerun-if-changed=ui/lib.slint");
    println!("cargo:rerun-if-changed=ui/gallery.slint");
    println!("cargo:rerun-if-changed=ui/main_window.slint");
    println!("cargo:rerun-if-changed=ui/console.slint");
    println!("cargo:rerun-if-changed=ui/env.slint");
    println!("cargo:rerun-if-changed=ui/palette.slint");
    println!("cargo:rerun-if-changed=ui/resources.slint");
    println!("cargo:rerun-if-changed=ui/settings.slint");
    println!("cargo:rerun-if-changed=ui/tray.slint");
    println!("cargo:rerun-if-changed=ui/motion.slint");
    println!("cargo:rerun-if-changed=ui/sidebar.slint");
    println!("cargo:rerun-if-changed=ui/types.slint");
    println!("cargo:rerun-if-changed=ui/wizard.slint");
    println!("cargo:rerun-if-changed=ui/components/components.slint");
    println!("cargo:rerun-if-changed=ui/theme.slint");

    let config = slint_build::CompilerConfiguration::new().with_debug_info(true);
    if let Err(error) = slint_build::compile_with_config("ui/lib.slint", config) {
        panic!("failed to compile the SimRack component library: {error}");
    }
}
