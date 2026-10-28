use slint::{
    ComponentHandle,
    platform::{Key, WindowEvent},
};
use std::{cell::Cell, rc::Rc};

slint::slint! {
    import { MessageDialog } from "../ui/components/message-dialog.slint";
    export component DialogProbe inherits Window {
        width: 640px; height: 480px;
        in-out property <bool> active: false;
        in-out property <string> value <=> input.text;
        public function focus_input() { input.focus(); }
        public function focus_dialog() { dialog.activate(); }
        callback resolved(int);
        input := TextInput { width: 200px; height: 40px; }
        dialog := MessageDialog {
            width: parent.width; height: parent.height;
            active: root.active;
            title: "Delete"; messages: ["Delete this record?"];
            buttons: ["Delete", "Cancel"]; cancel-index: 1;
            resolved(choice) => { root.resolved(choice); }
        }
    }
}

fn key(window: &slint::Window, text: slint::SharedString) {
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

#[test]
fn dialog_traps_keyboard_and_defaults_to_cancel() {
    let probe = DialogProbe::new().unwrap();
    probe.invoke_focus_input();
    key(probe.window(), "A".into());
    assert_eq!(probe.get_value(), "A");
    let choice = Rc::new(Cell::new(-1));
    let captured = choice.clone();
    probe.on_resolved(move |value| captured.set(value));
    probe.set_active(true);
    probe.invoke_focus_dialog();
    key(probe.window(), "X".into());
    assert_eq!(probe.get_value(), "A");
    key(probe.window(), Key::Return.into());
    assert_eq!(choice.get(), 1, "Enter initially cancels deletion");
    key(probe.window(), Key::Tab.into());
    key(probe.window(), Key::Return.into());
    assert_eq!(choice.get(), 0, "Tab selects the explicit action");
    key(probe.window(), Key::Escape.into());
    assert_eq!(choice.get(), 1);
    probe.set_active(false);
    probe.invoke_focus_input();
    key(probe.window(), "B".into());
    assert_eq!(probe.get_value(), "AB");

    verify_action_confirmation();
    verify_incomplete_union_error_is_visible();
}

fn verify_incomplete_union_error_is_visible() {
    use family_tree_creator::{
        application::{DocumentRepository, DocumentSession, RepositoryError},
        domain::{DomainCommand, PersonDraft, TreeDocument},
        presentation::{
            AppController, ContentUi, MainWindow, RelationshipErrorCode, RelationshipUi,
        },
    };
    use slint::Model;
    struct Repository(TreeDocument);
    impl DocumentRepository for Repository {
        fn load(&self, _: &std::path::Path) -> Result<TreeDocument, RepositoryError> {
            Ok(self.0.clone())
        }
        fn save(&self, _: &std::path::Path, _: &TreeDocument) -> Result<(), RepositoryError> {
            Ok(())
        }
        fn save_as(
            &self,
            _: Option<&std::path::Path>,
            _: &std::path::Path,
            _: &TreeDocument,
        ) -> Result<(), RepositoryError> {
            Ok(())
        }
    }
    let mut document = TreeDocument::default();
    let person = document
        .apply(DomainCommand::AddPerson(PersonDraft::named("A")))
        .unwrap()
        .created[0];
    let controller =
        AppController::new(DocumentSession::open(Repository(document), "probe").unwrap());
    let window = MainWindow::new().unwrap();
    controller.bind(&window);
    window.invoke_person_selected(person.to_string().into());
    let relationships = window.global::<RelationshipUi>();
    relationships.invoke_union_new();
    assert_eq!(relationships.get_union_form().members.row_count(), 1);
    window.invoke_canvas_clicked(1_000_000.0, 1_000_000.0, false, 1);
    assert!(window.global::<ContentUi>().get_confirmation());
    assert_eq!(window.get_selection_error_message(), "");
    let before = controller.relationship_document();
    window.global::<ContentUi>().invoke_selection_resolved(0);
    assert_eq!(
        relationships.get_error(),
        RelationshipErrorCode::Participants
    );
    assert_eq!(controller.relationship_document(), before);
    assert!(window.global::<ContentUi>().get_confirmation());
    slint::select_bundled_translation("en").unwrap();
    let messages = window.get_selection_dialog_messages();
    assert!(
        messages
            .iter()
            .any(|message| message == relationships.get_error_message()),
        "the active dialog must show the concrete participant validation error"
    );
    assert!(
        messages
            .iter()
            .any(|message| message == "Cancel to return to editing and correct the fields."),
        "the dialog must explain how to return to the blocked editor"
    );
    slint::select_bundled_translation("ja").unwrap();
    assert_eq!(
        window.get_selection_error_message(),
        "異なる参加者を2人以上選択してください。"
    );
    assert!(
        window
            .get_selection_dialog_messages()
            .iter()
            .any(|message| message == "「キャンセル」で編集に戻り、入力内容を修正してください。")
    );
    window.global::<ContentUi>().invoke_selection_resolved(2);
    assert!(!window.global::<ContentUi>().get_confirmation());
    assert!(relationships.get_union_editing());
    assert_eq!(relationships.get_union_form().members.row_count(), 1);
    // A person validation error in the same canvas decision must remain visible too.
    controller.edit_person(|editor| editor.alive_confirmed_year = "invalid".into());
    window.invoke_canvas_clicked(1_000_000.0, 1_000_000.0, false, 1);
    window.global::<ContentUi>().invoke_selection_resolved(0);
    assert_ne!(window.get_people_error(), "");
    assert!(
        window
            .get_selection_dialog_messages()
            .iter()
            .any(|message| message == window.get_people_error())
    );
    assert_eq!(controller.relationship_document(), before);
    window.global::<ContentUi>().invoke_selection_resolved(2);
    slint::select_bundled_translation("en").unwrap();
}

fn verify_action_confirmation() {
    use family_tree_creator::presentation::{ConfirmAction, ConfirmationUi, ContentUi, MainWindow};
    let window = MainWindow::new().unwrap();
    let calls = Rc::new(Cell::new(0));
    let captured = calls.clone();
    window.global::<ContentUi>().on_group_delete(move |id| {
        assert_eq!(id, "group-id");
        captured.set(captured.get() + 1);
    });
    let confirmation = window.global::<ConfirmationUi>();
    confirmation.invoke_request(
        ConfirmAction::GroupDelete,
        "group-id".into(),
        "Group A".into(),
    );
    assert!(confirmation.get_active());
    assert!(window.get_modal_active());
    assert!(!window.get_file_menu_enabled());
    assert_eq!(calls.get(), 0, "request must not delete a record");
    // A second request cannot replace the target while input is blocked.
    confirmation.invoke_request(
        ConfirmAction::EventDelete,
        "other-id".into(),
        "Other".into(),
    );
    assert_eq!(confirmation.get_subject(), "Group A");
    confirmation.invoke_resolve(false);
    assert!(!confirmation.get_active());
    assert_eq!(calls.get(), 0, "cancel must preserve the record");
    confirmation.invoke_request(
        ConfirmAction::GroupDelete,
        "group-id".into(),
        "Group A".into(),
    );
    confirmation.invoke_resolve(true);
    assert_eq!(
        calls.get(),
        1,
        "confirmation must delete the original target once"
    );
    confirmation.invoke_resolve(true);
    assert_eq!(
        calls.get(),
        1,
        "repeated confirmation must not repeat the operation"
    );
    assert!(!window.get_modal_active());

    let applies = Rc::new(Cell::new(0));
    let captured = applies.clone();
    window.on_person_applied(move || captured.set(captured.get() + 1));
    confirmation.invoke_request(ConfirmAction::PersonApply, "".into(), "Person A".into());
    assert_eq!(applies.get(), 0);
    window.invoke_resolve_action(false);
    assert_eq!(applies.get(), 0);
    confirmation.invoke_request(ConfirmAction::PersonApply, "".into(), "Person A".into());
    window.invoke_resolve_action(true);
    assert_eq!(applies.get(), 1);

    slint::select_bundled_translation("ja").unwrap();
    confirmation.invoke_request(ConfirmAction::PersonDiscard, "".into(), "Person A".into());
    assert_eq!(
        confirmation.get_message(),
        "変更を破棄しますか？未適用の編集内容は失われます。"
    );
    confirmation.invoke_resolve(false);
    slint::select_bundled_translation("en").unwrap();
}

#[test]
#[ignore = "opens a native preview and writes target/confirmation-dialog.png"]
fn capture_confirmation_dialog() {
    use family_tree_creator::presentation::{ConfirmAction, ConfirmationUi, MainWindow};
    let window = MainWindow::new().unwrap();
    slint::select_bundled_translation("ja").unwrap();
    window.global::<ConfirmationUi>().invoke_request(
        ConfirmAction::GroupDelete,
        "group-id".into(),
        "山田家".into(),
    );
    window
        .window()
        .set_size(slint::PhysicalSize::new(1200, 760));
    window.show().unwrap();
    let preview = window.clone_strong();
    slint::Timer::single_shot(std::time::Duration::from_millis(600), move || {
        let pixels = preview.window().take_snapshot().unwrap();
        image::save_buffer(
            "target/confirmation-dialog.png",
            pixels.as_bytes(),
            pixels.width(),
            pixels.height(),
            image::ColorType::Rgba8,
        )
        .unwrap();
        slint::quit_event_loop().unwrap();
    });
    slint::run_event_loop().unwrap();
    window.hide().unwrap();
}
