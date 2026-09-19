#![cfg_attr(windows, windows_subsystem = "windows")]

use family_tree_creator::{
    application::DocumentSession,
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::{AppController, MainWindow},
};
use slint::ComponentHandle;

fn main() -> Result<(), slint::PlatformError> {
    let _ = tracing_subscriber::fmt::try_init();

    let session = DocumentSession::new(SqliteDocumentRepository::new());
    let controller = AppController::new(session);
    let window = MainWindow::new()?;
    controller.bind(&window);
    if let Err(error) = controller.load_settings_from_default_path() {
        window.set_settings_error(error.to_string().into());
    }
    window.run()
}
