use std::{collections::BTreeMap, fs, io::Cursor};

use family_tree_creator::{
    application::{DocumentRepository, RepositoryError},
    domain::TreeDocument,
    infrastructure::sqlite_v2::{SqliteDocumentRepository, import_media},
};
use tempfile::tempdir;

#[test]
fn imported_media_is_embedded_after_its_source_is_deleted() {
    // Break caught: retaining a source path or trusting an extension loses media after import.
    let directory = tempdir().unwrap();
    let image = directory.path().join("portrait.jpg");
    let png = one_pixel_png();
    fs::write(&image, &png).unwrap();

    let media = import_media(&image).unwrap();
    fs::remove_file(&image).unwrap();
    let document = TreeDocument {
        media: BTreeMap::from([(media.id, media.clone())]),
        ..TreeDocument::default()
    };
    let database = directory.path().join("embedded.sqlite");
    let repository = SqliteDocumentRepository::new();
    repository.save(&database, &document).unwrap();

    let loaded = repository.load(&database).unwrap();
    assert_eq!(loaded.media.get(&media.id), Some(&media));
    assert_eq!(media.filename, "portrait.jpg");
    assert_eq!(media.mime_type, "image/png");
    assert_eq!(media.bytes.as_ref(), png.as_slice());
}

#[test]
fn import_media_reports_the_path_for_invalid_image_data() {
    // Break caught: decode errors without the affected path are not actionable for an import UI.
    let directory = tempdir().unwrap();
    let image = directory.path().join("not-an-image.png");
    fs::write(&image, b"not an image").unwrap();

    let error = import_media(&image).unwrap_err();

    assert!(matches!(error, RepositoryError::Image { path, .. } if path == image));
}

#[test]
fn save_as_uses_current_memory_and_leaves_source_unchanged() {
    // Break caught: copying the source database ignores edits that have not been saved yet.
    let directory = tempdir().unwrap();
    let source = directory.path().join("source.sqlite");
    let destination = directory.path().join("destination.sqlite");
    let repository = SqliteDocumentRepository::new();
    let original = document_named("Saved source");
    repository.save(&source, &original).unwrap();
    let current = document_named("Unsaved current edit");

    repository
        .save_as(Some(&source), &destination, &current)
        .unwrap();

    assert_eq!(repository.load(&source).unwrap(), original);
    assert_eq!(repository.load(&destination).unwrap(), current);
}

#[test]
fn save_as_without_source_initializes_and_saves_the_current_document() {
    // Break caught: save-as requires a source project even for a newly created document.
    let directory = tempdir().unwrap();
    let destination = directory.path().join("new-project.sqlite");
    let document = document_named("New project");
    let repository = SqliteDocumentRepository::new();

    repository.save_as(None, &destination, &document).unwrap();

    assert_eq!(repository.load(&destination).unwrap(), document);
}

#[test]
fn save_as_over_a_canonical_path_alias_saves_current_memory_without_copying() {
    // Break caught: a relative/canonical alias can try to backup into or replace an open source.
    let directory = tempdir().unwrap();
    let project = directory.path().join("project.sqlite");
    let project_alias = directory.path().join(".").join("project.sqlite");
    let repository = SqliteDocumentRepository::new();
    repository
        .save(&project, &document_named("Before"))
        .unwrap();
    let current = document_named("After");

    repository
        .save_as(Some(&project), &project_alias, &current)
        .unwrap();

    assert_eq!(repository.load(&project).unwrap(), current);
}

fn document_named(name: &str) -> TreeDocument {
    let mut document = TreeDocument::default();
    document.media.insert(
        uuid::Uuid::from_u128(1),
        family_tree_creator::domain::Media {
            id: uuid::Uuid::from_u128(1),
            filename: format!("{name}.png"),
            mime_type: "image/png".into(),
            bytes: one_pixel_png().into(),
        },
    );
    document
}

fn one_pixel_png() -> Vec<u8> {
    let image = image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        1,
        1,
        image::Rgba([255, 0, 0, 255]),
    ));
    let mut bytes = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .unwrap();
    bytes
}
