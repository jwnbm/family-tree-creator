#![cfg_attr(windows, windows_subsystem = "windows")]

use family_tree_creator::{
    application::DocumentSession,
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::{AppController, MainWindow, SafeLogLayer},
};
use slint::ComponentHandle;
use tracing_subscriber::prelude::*;

fn main() -> Result<(), slint::PlatformError> {
    let logs = SafeLogLayer::default();
    let _ = tracing_subscriber::registry()
        .with(tracing_subscriber::fmt::layer())
        .with(logs.clone())
        .try_init();

    let session = DocumentSession::new(SqliteDocumentRepository::new());
    let controller = AppController::new(session);
    let window = MainWindow::new()?;
    #[cfg(debug_assertions)]
    if std::env::var_os("FAMILY_TREE_FRAME_TELEMETRY").is_some()
        && let Err(error) =
            family_tree_creator::presentation::canvas::telemetry::attach(window.window())
    {
        tracing::debug!(target: "canvas", %error, "render telemetry unavailable");
    }
    controller.bind(&window);
    let log_model = controller.operation_log();
    let timer = slint::Timer::default();
    timer.start(
        slint::TimerMode::Repeated,
        std::time::Duration::from_millis(200),
        move || log_model.drain(&logs),
    );
    if let Err(error) = controller.load_settings_from_default_path() {
        controller.report_settings_error(&error);
    }
    window.run()
}
