fn main() {
    for source in [
        "ui/main-window.slint",
        "ui/components/navigation.slint",
        "ui/components/inspector.slint",
        "ui/components/status-bar.slint",
    ] {
        println!("cargo:rerun-if-changed={source}");
    }

    let config = slint_build::CompilerConfiguration::new()
        .with_default_translation_context(slint_build::DefaultTranslationContext::None)
        .with_bundled_translations("translations");
    slint_build::compile_with_config("ui/main-window.slint", config)
        .expect("the Slint workbench UI must compile");
}
