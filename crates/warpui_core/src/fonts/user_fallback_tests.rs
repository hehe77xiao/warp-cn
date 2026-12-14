use super::{is_cjk, is_emoji};

#[test]
fn cjk_basic_han() {
    assert!(is_cjk('中'));
    assert!(is_cjk('文'));
    assert!(is_cjk('一'));
    assert!(is_cjk('龥')); // end of basic CJK block
}

#[test]
fn cjk_punctuation_and_fullwidth() {
    assert!(is_cjk('。')); // CJK full stop
    assert!(is_cjk('、'));
    assert!(is_cjk('，')); // fullwidth comma
    assert!(is_cjk('Ａ')); // fullwidth A
}

#[test]
fn cjk_kana_and_hangul() {
    assert!(is_cjk('あ')); // hiragana
    assert!(is_cjk('ア')); // katakana
    assert!(is_cjk('한')); // hangul syllable
}

#[test]
fn cjk_extensions() {
    // CJK Extension B (SIP), a rare character well beyond the BMP.
    assert!(is_cjk('\u{20000}'));
    assert!(is_cjk('\u{2A6DF}'));
}

#[test]
fn latin_is_not_cjk() {
    assert!(!is_cjk('a'));
    assert!(!is_cjk('Z'));
    assert!(!is_cjk(' '));
    assert!(!is_cjk('\n'));
}

#[test]
fn emoji_basic() {
    assert!(is_emoji('\u{1F600}')); // grinning face
    assert!(is_emoji('\u{1F680}')); // rocket
    assert!(is_emoji('\u{1F300}')); // cyclone
    assert!(is_emoji('\u{2705}')); // white heavy check mark
    assert!(is_emoji('\u{2B50}')); // white medium star
}

#[test]
fn han_is_not_emoji() {
    assert!(!is_emoji('中'));
    assert!(!is_emoji('a'));
}
