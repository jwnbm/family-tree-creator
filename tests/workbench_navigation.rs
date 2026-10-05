slint::slint! {
    import { Navigation } from "../ui/components/navigation.slint";
    export component NavigationHarness inherits Window {
        in-out property <int> approved-index;
        out property <int> visible-index: chooser.visible-index;
        callback requested(int);
        public function choose(index:int) { chooser.request-selection(index); }
        chooser := Navigation { selected-index: root.approved-index; selected(index) => { root.requested(index); } }
    }
}
#[test]
fn chooser_waits_for_approval_and_follows_later_navigation() {
    let window = NavigationHarness::new().unwrap();
    window.on_requested(|_| {});
    window.invoke_choose(2);
    assert_eq!(window.get_approved_index(), 0);
    assert_eq!(
        window.get_visible_index(),
        0,
        "rejected navigation must restore the actual ComboBox"
    );
    window.set_approved_index(3);
    slint::platform::update_timers_and_animations();
    assert_eq!(
        window.get_visible_index(),
        3,
        "later approved navigation must retain synchronization"
    );
}
