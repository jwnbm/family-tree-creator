use family_tree_creator::presentation::{DateMessages, MainWindow};
use slint::{ComponentHandle, Model};

#[test]
fn about_screen_preserves_editor_and_keeps_date_translation_distinct() {
    let window = MainWindow::new().unwrap();
    window.set_selected_section(3);
    assert!(!window.get_about_visible());

    window.invoke_about_open();
    assert!(
        window.get_about_visible(),
        "Help/About must reveal the About screen"
    );
    assert_eq!(window.get_selected_section(), 3);

    window.invoke_about_close();
    assert!(!window.get_about_visible());
    assert_eq!(window.get_selected_section(), 3);

    assert_contextual_translations(&window);
}

fn assert_contextual_translations(window: &MainWindow) {
    let dates = window.global::<DateMessages>();
    slint::select_bundled_translation("ja").unwrap();
    assert_eq!(window.get_about_label(), "このアプリについて");
    assert_eq!(dates.get_qualifiers().row_data(2).unwrap(), "頃");

    slint::select_bundled_translation("en").unwrap();
    assert_eq!(window.get_about_label(), "About");
    assert_eq!(dates.get_qualifiers().row_data(2).unwrap(), "About");
}
