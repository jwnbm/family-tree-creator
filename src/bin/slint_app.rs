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
    window.run()
}
