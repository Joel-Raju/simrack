fn main() {
    println!("cargo:rerun-if-changed=ui/main.slint");
    println!("cargo:rerun-if-changed=../../crates/simrack-ui/ui/theme.slint");

    if let Err(error) = slint_build::compile("ui/main.slint") {
        panic!("failed to compile the Slint UI: {error}");
    }
}
