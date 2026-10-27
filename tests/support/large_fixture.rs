use family_tree_creator::{
    domain::{
        Gender, LegacyDisplayMode, Parentage, ParentageKind, Person, TreeDocument,
        geometry::{Point, Size},
    },
    presentation::canvas::Viewport,
};
use uuid::Uuid;

/// Stable UUIDs, a distributed saved-position grid, and forward-only ancestry.
/// Relations enumerate increasing offsets without duplicate endpoint pairs.
pub fn large_document(people: usize, relations: usize) -> TreeDocument {
    assert!(relations <= people.saturating_mul(people.saturating_sub(1)) / 2);
    let mut document = TreeDocument::default();
    for i in 0..people {
        let id = Uuid::from_u128(i as u128 + 1);
        document.persons.insert(
            id,
            Person {
                alive_confirmed_year: None,
                id,
                name: format!("Person {i:04}"),
                gender: Gender::Unknown,
                birth: None,
                death: None,
                deceased: false,
                memo: String::new(),
                position: Point {
                    x: (i % 100) as f32 * 400.0,
                    y: (i / 100) as f32 * 300.0,
                },
                photo_id: None,
                writing_mode: Default::default(),
                legacy_display_mode: LegacyDisplayMode::NameOnly,
                legacy_photo_scale: 1.0,
                legacy_parent_edge_bend_percent: 50.0,
                legacy_birth_date_raw: None,
                legacy_death_date_raw: None,
            },
        );
    }
    // Start with adjacent generations (offsets 100, 101, 102 for 5,000 people),
    // rather than a 5,000-generation ancestry chain. Wrap once for small/general fixtures.
    'offsets: for step in 0..people.saturating_sub(1) {
        let offset = (step + 99) % (people - 1) + 1;
        for parent in 0..people - offset {
            if document.parentages.len() == relations {
                break 'offsets;
            }
            let id = Uuid::from_u128(people as u128 + document.parentages.len() as u128 + 1);
            document.parentages.insert(
                id,
                Parentage {
                    id,
                    parent: Uuid::from_u128(parent as u128 + 1),
                    child: Uuid::from_u128((parent + offset) as u128 + 1),
                    kind: ParentageKind::Biological,
                    valid_from: None,
                    valid_to: None,
                    note: String::new(),
                    union: None,
                },
            );
        }
    }
    document
}

pub fn central_viewport() -> Viewport {
    Viewport {
        pan: Point {
            x: -19040.0,
            y: -6960.0,
        },
        zoom: 1.0,
        size: Size {
            width: 1920.0,
            height: 1080.0,
        },
    }
}
