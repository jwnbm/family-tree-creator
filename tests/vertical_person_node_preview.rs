//! Explicit offscreen native screenshot, excluded from routine tests.
use family_tree_creator::{
    application::{DocumentRepository, DocumentSession, SettingsLocations},
    domain::{
        DomainCommand, LegacyDisplayMode, MediaDraft, PersonDraft, TreeDocument,
        date::{DateValue, HistoricalDate},
        geometry::{Point, Size},
    },
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::{AppController, MainWindow, canvas::Viewport},
};
use slint::{ComponentHandle, Model};
use std::{cell::RefCell, io::Cursor, rc::Rc, time::Duration};

#[test]
#[ignore = "captures a native offscreen window to target/vertical-person-nodes.png"]
fn capture_vertical_person_nodes() {
    let mut document = TreeDocument::default();
    let mut png = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(80, 100, |x, y| {
        image::Rgb([80 + x as u8, 110 + y as u8, 170])
    }))
    .write_to(&mut png, image::ImageFormat::Png)
    .unwrap();
    let photo = document
        .apply(DomainCommand::AddMedia(MediaDraft::new(
            "fixture.png",
            "image/png",
            png.into_inner(),
        )))
        .unwrap()
        .created[0];
    for (index, name) in [
        "山田太郎",
        "ジョー（太郎）、。",
        "か\u{3099}葛\u{e0100}A1",
        "一二三四五六七八九十甲乙丙丁戊己庚辛壬癸山田太郎花子",
    ]
    .iter()
    .enumerate()
    {
        let mut draft = PersonDraft::named(*name);
        draft.position = Point {
            x: 12.0 + index as f32 * 65.0,
            y: 12.0,
        };
        document.apply(DomainCommand::AddPerson(draft)).unwrap();
    }
    for (index, name) in ["山田花子", "佐藤太郎", "鈴木次郎"].iter().enumerate() {
        let mut draft = PersonDraft::named(*name);
        draft.position = Point {
            x: 12.0 + index as f32 * 128.0,
            y: 212.0,
        };
        if index < 2 {
            draft.legacy_display_mode = LegacyDisplayMode::NameAndPhoto;
        }
        if index > 0 {
            draft.birth = Some(HistoricalDate::exact(DateValue::year(1900)));
            draft.death = Some(HistoricalDate::exact(DateValue::year(1980)));
        }
        draft.photo_id = (index == 0).then_some(photo);
        document.apply(DomainCommand::AddPerson(draft)).unwrap();
    }
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("preview.sqlite");
    SqliteDocumentRepository.save(&path, &document).unwrap();
    let controller =
        AppController::new(DocumentSession::open(SqliteDocumentRepository, path).unwrap())
            .with_settings_locations(SettingsLocations::new(None, directory.path().to_path_buf()));
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    window.invoke_name_writing_mode_selected(1);
    window.set_timeline_view(false);
    window
        .window()
        .set_size(slint::LogicalSize::new(1500.0, 1000.0));
    // Keep the native surface outside the desktop while exercising the real renderer.
    window
        .window()
        .set_position(slint::PhysicalPosition::new(-10000, -10000));
    window.show().unwrap();
    controller.set_canvas_viewport(Viewport {
        pan: Point::default(),
        zoom: 1.0,
        size: Size {
            width: 800.0,
            height: 700.0,
        },
    });
    let people = window.get_canvas_people();
    assert_eq!(people.row_count(), 7);
    assert!(people.iter().all(|person| person.vertical));
    let output = Rc::new(RefCell::new(None));
    let result = output.clone();
    let preview = window.clone_strong();
    slint::Timer::single_shot(Duration::from_millis(600), move || {
        let captured = preview
            .window()
            .take_snapshot()
            .map_err(|error| error.to_string())
            .and_then(|pixels| {
                image::save_buffer(
                    "target/vertical-person-nodes.png",
                    pixels.as_bytes(),
                    pixels.width(),
                    pixels.height(),
                    image::ColorType::Rgba8,
                )
                .map_err(|error| error.to_string())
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
        .expect("native screenshot");
}
