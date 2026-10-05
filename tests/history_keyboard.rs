use slint::{
    ComponentHandle,
    platform::{Key, WindowEvent},
};

slint::slint! {
    import { HistoryLineEdit, HistoryTextEdit } from "../ui/components/history-text-input.slint";
    import { HistoryDialog } from "../ui/components/history-dialog.slint";
    import { HistoryUi } from "../ui/globals/history-ui.slint";
    export { HistoryUi } from "../ui/globals/history-ui.slint";
    export component InputProbe inherits Window {
        width: 240px; height: 160px;
        in-out property <string> line-value <=> line.text;
        in-out property <string> text-value <=> multiline.text;
        in-out property <int> document-actions: 0;
        public function focus_line() { line.focus(); }
        public function focus_text() { multiline.focus(); }
        public function focus_document() { guard.focus(); }
        public function focus_dialog() { dialog.activate(); }
        forward-focus: guard;
        guard := FocusScope {
            key-pressed(event) => {
                if event.modifiers.control && (event.text == "z" || event.text == "y") {
                    root.document-actions += 1;
                    return accept;
                }
                return reject;
            }
            line := HistoryLineEdit { width: 220px; height: 40px; }
            multiline := HistoryTextEdit { y: 45px; width: 220px; height: 100px; }
        }
        dialog := HistoryDialog { width: parent.width; height: parent.height; }
    }
}

fn key(window: &slint::Window, text: slint::SharedString) {
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

fn control_key(window: &slint::Window, text: &str) {
    window.dispatch_event(WindowEvent::KeyPressed {
        text: Key::Control.into(),
    });
    key(window, text.into());
    window.dispatch_event(WindowEvent::KeyReleased {
        text: Key::Control.into(),
    });
}

#[test]
fn editable_keys_never_reach_document_even_without_text_history() {
    let probe = InputProbe::new().unwrap();
    probe.invoke_focus_line();
    control_key(probe.window(), "z");
    control_key(probe.window(), "y");
    assert_eq!(probe.get_document_actions(), 0);
    key(probe.window(), "A".into());
    assert_eq!(probe.get_line_value(), "A");
    control_key(probe.window(), "z");
    assert_eq!(probe.get_line_value(), "");
    control_key(probe.window(), "y");
    assert_eq!(probe.get_line_value(), "A");
    probe.invoke_focus_text();
    control_key(probe.window(), "z");
    control_key(probe.window(), "y");
    key(probe.window(), "B".into());
    control_key(probe.window(), "z");
    assert_eq!(probe.get_text_value(), "");
    control_key(probe.window(), "y");
    assert_eq!(probe.get_text_value(), "B");
    assert_eq!(probe.get_document_actions(), 0);
    probe.invoke_focus_document();
    control_key(probe.window(), "z");
    assert_eq!(probe.get_document_actions(), 1);

    probe.invoke_focus_line();
    let before = probe.get_line_value();
    probe.global::<HistoryUi>().set_confirmation(true);
    probe.invoke_focus_dialog();
    key(probe.window(), "X".into());
    assert_eq!(
        probe.get_line_value(),
        before,
        "history dialog must take keyboard focus from the editor"
    );
    key(probe.window(), Key::Tab.into());
    key(probe.window(), "Y".into());
    assert_eq!(
        probe.get_line_value(),
        before,
        "Tab must remain inside the history dialog"
    );
    control_key(probe.window(), "z");
    assert_eq!(probe.get_document_actions(), 1);
    let choice = std::rc::Rc::new(std::cell::Cell::new(-1));
    let captured = choice.clone();
    probe
        .global::<HistoryUi>()
        .on_resolved(move |value| captured.set(value));
    key(probe.window(), Key::Return.into());
    assert_eq!(choice.get(), 1, "Tab selects Discard and Enter confirms it");
    key(probe.window(), Key::Escape.into());
    assert_eq!(choice.get(), 2, "Escape cancels");
    probe.global::<HistoryUi>().set_confirmation(false);
    probe.global::<HistoryUi>().set_warning_confirmation(true);
    probe.invoke_focus_dialog();
    let accepted = std::rc::Rc::new(std::cell::Cell::new(true));
    let captured = accepted.clone();
    probe
        .global::<HistoryUi>()
        .on_warning_resolved(move |value| captured.set(value));
    key(probe.window(), Key::Tab.into());
    key(probe.window(), "Q".into());
    assert_eq!(probe.get_line_value(), before);
    key(probe.window(), Key::Return.into());
    assert!(!accepted.get(), "warning dialog keeps Tab on Cancel");
}
