fn main() {
    for source in [
        "ui/main-window.slint",
        "ui/components/navigation.slint",
        "ui/components/inspector.slint",
        "ui/components/status-bar.slint",
    ] {
        println!("cargo:rerun-if-changed={source}");
    }

    slint_build::compile("ui/main-window.slint").expect("the Slint workbench UI must compile");
}
