use super::format_allowance_count;

#[test]
fn allowance_count_renders_credits() {
    assert_eq!(format_allowance_count(39, 1_000, false), "39/1000");
}

#[test]
fn allowance_count_keeps_unlimited_display() {
    assert_eq!(format_allowance_count(39, 999_999, true), "Unlimited");
}
