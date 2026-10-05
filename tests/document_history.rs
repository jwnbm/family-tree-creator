use std::collections::BTreeMap;

use family_tree_creator::{
    application::DocumentSession,
    domain::{DomainCommand, PersonDraft, geometry::Point},
    infrastructure::sqlite_v2::SqliteDocumentRepository,
    presentation::canvas::interaction::CanvasInteraction,
};

#[test]
fn group_drag_is_one_entry_and_cancel_preserves_history() {
    let mut session = DocumentSession::new(SqliteDocumentRepository::new());
    let a = session
        .apply(DomainCommand::AddPerson(PersonDraft::named("A")))
        .unwrap()
        .created[0];
    let b = session
        .apply(DomainCommand::AddPerson(PersonDraft::named("B")))
        .unwrap()
        .created[0];
    let before = session.document().clone();
    let mut interaction = CanvasInteraction::default();
    let positions = BTreeMap::from([(a, Point::default()), (b, Point::default())]);
    interaction.begin_drag(a, Point::default(), 1.0, positions.clone());
    interaction.preview_drag(Point { x: 50.0, y: 30.0 });
    session.apply(interaction.finish_drag().unwrap()).unwrap();
    assert!(session.undo());
    assert_eq!(session.document(), &before);
    assert!(session.can_redo());
    let revision = session.revision();
    interaction.begin_drag(a, Point::default(), 1.0, positions);
    interaction.preview_drag(Point { x: 60.0, y: 40.0 });
    interaction.cancel_drag();
    assert!(interaction.finish_drag().is_none());
    assert_eq!(session.revision(), revision);
    assert!(session.can_redo());
    session.redo();
    for id in [a, b] {
        assert_eq!(
            session.document().persons[&id].position,
            Point { x: 50.0, y: 30.0 }
        );
    }
}
