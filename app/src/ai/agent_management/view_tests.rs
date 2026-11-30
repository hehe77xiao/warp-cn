use super::format_request_usage;

#[test]
fn request_usage_renders_credits() {
    // The label goes through t!(): without an initialized bundle it renders as a
    // `{key}` placeholder and the assertion fails.
    let _ = warp_i18n::init(warp_i18n::Locale::En);
    warp_i18n::set_locale(warp_i18n::Locale::En);
    assert_eq!(format_request_usage(20.0), "Credits used: 20 credits");
}
