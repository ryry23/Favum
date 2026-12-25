#[test]
fn licenses_item_is_only_on_the_main_menu() {
    assert!(super::show_licenses_item(true));
    assert!(!super::show_licenses_item(false));
}
