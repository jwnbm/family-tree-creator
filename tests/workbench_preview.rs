//! Explicit native preview; excluded from routine/headless test runs.
use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{
        DomainCommand, PersonDraft, TreeDocument,
        date::{Calendar, DateQualifier, DateValue, HistoricalDate},
    },
    presentation::{AppController, MainWindow},
};
use slint::ComponentHandle;
use std::{cell::RefCell, path::Path, rc::Rc, time::Duration};
struct Repository(TreeDocument);
impl DocumentRepository for Repository {
    fn load(&self, _: &Path) -> Result<TreeDocument, RepositoryError> {
        Ok(self.0.clone())
    }
    fn save(&self, _: &Path, _: &TreeDocument) -> Result<(), RepositoryError> {
        Ok(())
    }
    fn save_as(&self, _: Option<&Path>, _: &Path, _: &TreeDocument) -> Result<(), RepositoryError> {
        Ok(())
    }
}

#[test]
#[ignore = "opens a native Windows preview and writes target/workbench-native.png"]
fn capture_native_workbench() {
    let exact = |year| Some(HistoricalDate::exact(DateValue::year(year)));
    let range = |start, end| {
        Some(
            HistoricalDate::new(
                DateQualifier::Range,
                DateValue::year(start),
                Some(DateValue::year(end)),
                Calendar::Unspecified,
            )
            .unwrap(),
        )
    };
    let mut document = TreeDocument::default();
    for (name, birth, death, confirmed) in [
        ("山田 一郎", exact(1920), exact(1980), None),
        ("山田 花子", exact(1930), None, None),
        ("佐藤 文", None, exact(1990), None),
        ("鈴木 清", None, None, None),
        ("田中 光", range(1925, 1935), range(1985, 1995), None),
        ("高橋 翔", exact(1990), None, Some(2024)),
    ] {
        let mut draft = PersonDraft::named(name);
        draft.birth = birth;
        draft.death = death;
        draft.deceased = death.is_some();
        draft.alive_confirmed_year = confirmed;
        document.apply(DomainCommand::AddPerson(draft)).unwrap();
    }
    let first = document
        .persons
        .values()
        .find(|p| p.name == "山田 一郎")
        .unwrap()
        .id;
    let controller =
        AppController::new(DocumentSession::open(Repository(document), "preview").unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    window.invoke_person_selected(first.to_string().into());
    let mode = std::env::var("FTC_PREVIEW_MODE").unwrap_or_default();
    if mode == "compact" {
        window
            .global::<family_tree_creator::presentation::AppSettings>()
            .set_compact(true);
    }
    if mode == "dark" {
        // Require isolated preferences before exercising the real persisted-theme callback.
        let preferences = std::env::var_os("APPDATA").expect("isolated APPDATA for dark preview");
        assert!(
            Path::new(&preferences)
                .starts_with(Path::new(env!("CARGO_MANIFEST_DIR")).join("target"))
        );
        window.invoke_dark_selected(true);
    }
    let screenshot = match mode.as_str() {
        "dark" => "target/workbench-native-dark.png",
        "compact" => "target/workbench-native-compact.png",
        _ => "target/workbench-native.png",
    };
    window
        .window()
        .set_size(slint::PhysicalSize::new(1360, 900));
    window.show().unwrap();
    let output = Rc::new(RefCell::new(None));
    let result = output.clone();
    let preview = window.clone_strong();
    slint::Timer::single_shot(Duration::from_millis(600), move || {
        let captured = preview
            .window()
            .take_snapshot()
            .map_err(|e| e.to_string())
            .and_then(|pixels| {
                image::save_buffer(
                    screenshot,
                    pixels.as_bytes(),
                    pixels.width(),
                    pixels.height(),
                    image::ColorType::Rgba8,
                )
                .map_err(|e| e.to_string())
            });
        *result.borrow_mut() = Some(captured);
        slint::quit_event_loop().unwrap();
    });
    slint::run_event_loop().unwrap();
    window.hide().unwrap();
    output
        .borrow_mut()
        .take()
        .expect("preview timer")
        .expect("native snapshot");
}
