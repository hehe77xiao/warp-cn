use super::TrialCredits;

#[test]
fn trial_banner_shows_credits() {
    let credits = TrialCredits { credits: 100 };
    assert_eq!(
        credits.banner_text(),
        "You have 100 free credits to use on Oz cloud agents."
    );
    let one_credit = TrialCredits { credits: 1 };
    assert_eq!(
        one_credit.banner_text(),
        "You have 1 free credit to use on Oz cloud agents."
    );
}
