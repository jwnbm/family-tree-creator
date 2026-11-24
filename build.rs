fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_default_translation_context(slint_build::DefaultTranslationContext::None)
        .with_bundled_translations("translations");
    slint_build::compile_with_config("ui/main-window.slint", config)
        .expect("the Slint workbench UI must compile");
}
