//! Explicit native preview; excluded from routine/headless test runs.
use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, RepositoryError},
    domain::{
        DomainCommand, EventDraft, EventLineDirection, ParentageKind, PersonDraft, TreeDocument,
        UnionDraft, UnionKind, VisualGroupDraft,
        date::{Calendar, DateQualifier, DateValue, HistoricalDate},
        geometry::Point,
    },
    presentation::{AppController, MainWindow},
};
use slint::{ComponentHandle, Model};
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
#[ignore = "captures an offscreen native window to target/canvas-workbench-MODE.png"]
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
    let mut people = Vec::new();
    for (index, (name, birth, death, confirmed)) in [
        ("山田 一郎", exact(1920), exact(1980), None),
        ("山田 花子", exact(1930), None, None),
        ("佐藤 文", None, exact(1990), None),
        ("鈴木 清", None, None, None),
        ("田中 光", range(1925, 1935), range(1985, 1995), None),
        ("高橋 翔", exact(1990), None, Some(2024)),
    ]
    .into_iter()
    .enumerate()
    {
        let mut draft = PersonDraft::named(name);
        draft.birth = birth;
        draft.death = death;
        draft.deceased = death.is_some();
        draft.alive_confirmed_year = confirmed;
        let positions = [
            (120.0, 80.0),
            (410.0, 80.0),
            (80.0, 260.0),
            (330.0, 260.0),
            (580.0, 260.0),
            (330.0, 440.0),
        ];
        draft.position = Point {
            x: positions[index].0,
            y: positions[index].1,
        };
        people.push(
            document
                .apply(DomainCommand::AddPerson(draft))
                .unwrap()
                .created[0],
        );
    }
    let first = people[0];
    let mut union = UnionDraft::named("Family");
    union.kind = UnionKind::Marriage;
    let union = document
        .apply(DomainCommand::AddUnion(union))
        .unwrap()
        .created[0];
    for person in &people[..2] {
        document
            .apply(DomainCommand::AddUnionParticipant {
                union,
                person: *person,
            })
            .unwrap();
    }
    for (parent, child) in [(0, 2), (1, 2), (0, 3), (1, 3), (3, 5)] {
        document
            .apply(DomainCommand::AddParentage {
                parent: people[parent],
                child: people[child],
                kind: ParentageKind::Biological,
                note: String::new(),
                union: None,
            })
            .unwrap();
    }
    let group = document
        .apply(DomainCommand::AddVisualGroup(VisualGroupDraft::named(
            "Family group",
        )))
        .unwrap()
        .created[0];
    for person in &people[..2] {
        document
            .apply(DomainCommand::AddVisualGroupMember {
                group,
                person: *person,
            })
            .unwrap();
    }
    let mut event = EventDraft::named("Family gathering");
    event.position = Point { x: 600.0, y: 440.0 };
    event.occurred = exact(2000);
    let event = document
        .apply(DomainCommand::AddEvent(event))
        .unwrap()
        .created[0];
    document
        .apply(DomainCommand::AddEventParticipation {
            event,
            person: people[5],
            direction: EventLineDirection::ArrowToEvent,
            note: String::new(),
        })
        .unwrap();
    let controller =
        AppController::new(DocumentSession::open(Repository(document), "preview").unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    let mode = std::env::var("FTC_PREVIEW_MODE").unwrap_or_else(|_| "light".into());
    let requested_zoom = std::env::var("FTC_PREVIEW_ZOOM")
        .ok()
        .map(|value| value.parse::<i32>().expect("preview zoom percentage"));
    let preferences = std::env::var_os("APPDATA").expect("isolated APPDATA for native preview");
    assert!(
        Path::new(&preferences).starts_with(Path::new(env!("CARGO_MANIFEST_DIR")).join("target"))
    );
    if !mode.contains("empty") {
        window.invoke_person_selected(first.to_string().into());
    }
    if mode.contains("photo") {
        controller.edit_person(|person| {
            person.display_mode = family_tree_creator::domain::LegacyDisplayMode::NameAndPhoto;
        });
        controller.apply_person().unwrap();
    }
    if mode.contains("vertical") {
        window.invoke_name_writing_mode_selected(1);
    }
    if mode.contains("compact") {
        window
            .global::<family_tree_creator::presentation::AppSettings>()
            .set_compact(true);
    }
    if mode.contains("dark") {
        window.invoke_dark_selected(true);
    }
    if mode.contains("contrast") {
        window.invoke_theme_selected(true);
    }
    if mode.contains("english") {
        window.invoke_language_selected("en".into());
    }
    if mode.contains("list") {
        window.set_list_visible(true);
    }
    if mode.contains("timeline") {
        window.invoke_workbench_view_requested(true);
        window.invoke_timeline_probe_selected(2000);
    }
    if mode.contains("group") {
        window.invoke_navigation_selected(2);
        window
            .global::<family_tree_creator::presentation::ContentUi>()
            .invoke_group_selected(group.to_string().into());
    }
    if mode.contains("event") {
        window.invoke_navigation_selected(3);
        window
            .global::<family_tree_creator::presentation::ContentUi>()
            .invoke_event_selected(event.to_string().into());
    }
    if mode.contains("relationship") {
        window.invoke_navigation_selected(1);
        window
            .global::<family_tree_creator::presentation::RelationshipUi>()
            .invoke_parentage_new(0);
    }
    if mode.contains("connection-picker") {
        use family_tree_creator::presentation::{ContentUi, PersonPickerKind};

        let ui = window.global::<ContentUi>();
        window.invoke_navigation_selected(3);
        ui.invoke_event_selected(event.to_string().into());
        ui.invoke_picker_open(PersonPickerKind::Event);
        assert!(window.get_modal_active());
        assert_eq!(ui.get_picker_people().row_count(), people.len());
    }
    let screenshot = format!("target/canvas-workbench-{mode}.png");
    let size = if mode.contains("minimum") {
        (1100.0, 640.0)
    } else {
        (1280.0, 800.0)
    };
    window
        .window()
        .set_size(slint::LogicalSize::new(size.0, size.1));
    // Exercise the real native renderer without placing a window on the user's desktop.
    window
        .window()
        .set_position(slint::PhysicalPosition::new(-10000, -10000));
    window.show().unwrap();
    let fit = window.clone_strong();
    slint::Timer::single_shot(Duration::from_millis(100), move || {
        fit.invoke_canvas_fit();
        if let Some(percent) = requested_zoom {
            fit.invoke_canvas_zoom_selected(percent);
            assert_eq!((fit.get_canvas_zoom() * 100.0).round() as i32, percent);
        }
    });
    let output = Rc::new(RefCell::new(None));
    let result = output.clone();
    let preview = window.clone_strong();
    slint::Timer::single_shot(Duration::from_millis(600), move || {
        if mode.contains("canvas-hover") {
            let person = preview
                .get_canvas_people()
                .iter()
                .find(|person| person.name == "山田 一郎")
                .unwrap();
            preview
                .window()
                .dispatch_event(slint::platform::WindowEvent::PointerMoved {
                    position: slint::LogicalPosition::new(person.x + 8.0, person.y + 8.0 + 88.0),
                });
        }
        let captured = preview
            .window()
            .take_snapshot()
            .map_err(|e| e.to_string())
            .and_then(|pixels| {
                image::save_buffer(
                    &screenshot,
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
