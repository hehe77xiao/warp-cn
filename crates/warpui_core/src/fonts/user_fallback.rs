//! Character classification for user-configured terminal fallback fonts.
//!
//! The terminal renders each cell's glyph from a single primary font. When the
//! primary font lacks a glyph (e.g. a Latin-only font meeting CJK text or
//! emoji), the [`Cache`](super::Cache) falls back to a user-selected font. The
//! helpers below decide *which* user fallback (CJK vs. emoji) applies to a
//! character, so the two fallback fonts stay separated: a CJK font is never
//! asked for emoji and vice versa.

/// Returns `true` when `ch` belongs to the CJK writing systems — Han ideographs
/// (including all extensions), kana, hangul, and the CJK punctuation /
/// fullwidth-form blocks. These are the characters a CJK fallback font (e.g.
/// Sarasa Mono SC, PingFang SC) is expected to cover.
///
/// The ranges are deliberately broad: a character that slips into this set but
/// is missing from the chosen fallback font simply falls through to the
/// platform cascade, so over-inclusion is harmless while under-inclusion would
/// leave CJK text unstyled.
pub(crate) fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        // CJK Radicals Supplement, Kangxi Radicals, Ideographic Description
        0x2E80..=0x2FDF
        // CJK Symbols and Punctuation, Hiragana, Katakana, Prolonged Sound Mark
        | 0x3000..=0x30FF
        // Bopomofo, Bopomofo Extended, Kanbun, Kana Supplement
        | 0x3100..=0x312F
        | 0x31A0..=0x31BF
        | 0x31C0..=0x31EF
        | 0x31F0..=0x31FF
        // Hangul Compatibility Jamo, Kanbun, Bopomofo Extended
        | 0x3130..=0x318F
        | 0x3190..=0x319F
        // Enclosed CJK Letters and Months, CJK Compatibility
        | 0x3200..=0x32FF
        | 0x3300..=0x33FF
        // CJK Unified Ideographs Extension A
        | 0x3400..=0x4DBF
        // CJK Unified Ideographs
        | 0x4E00..=0x9FFF
        // Hangul Jamo Extended-A (Yi syllables/radicals intentionally skipped:
        // rare in a CJK-terminal context and not covered by typical SC/TC fonts)
        | 0xA960..=0xA97F
        // CJK Compatibility Ideographs
        | 0xF900..=0xFAFF
        // Vertical Forms, CJK Compatibility Forms, Small Form Variants
        | 0xFE10..=0xFE1F
        | 0xFE30..=0xFE4F
        | 0xFE50..=0xFE6F
        // Halfwidth and Fullwidth Forms
        | 0xFF00..=0xFFEF
        // Hangul Syllables
        | 0xAC00..=0xD7A3
        // CJK Stroke, Enclosed Ideographic Supplement
        | 0x1F200..=0x1F2FF
        // CJK Unified Ideographs Extensions B through I (SIP + beyond)
        | 0x20000..=0x2FFFF
    )
}

/// Returns `true` when `ch` is an emoji that should be rendered from an emoji
/// fallback font (e.g. Apple Color Emoji, Noto Color Emoji).
///
/// Covers the main emoji planes (SMP pictographs/symbols) plus the BMP symbol
/// and dingbat blocks that commonly carry emoji-presentation glyphs. A few BMP
/// code points are shared with text symbols; routing them to the emoji font is
/// acceptable because those fonts also contain the text-presentation forms.
pub(crate) fn is_emoji(ch: char) -> bool {
    matches!(
        ch as u32,
        // Miscellaneous Technical (⌚⌛⏰⏳ …)
        0x2300..=0x23FF
        // Miscellaneous Symbols (☀☔♠ …) and Dingbats (✂✈✅ …)
        | 0x2600..=0x27BF
        // Arrows / misc symbols used with emoji presentation (⬆⭐⬛ …)
        | 0x2B00..=0x2BFF
        // CJK emoji (〰〽㊗㊙ …)
        | 0x3030 | 0x303D | 0x3297 | 0x3299
        // Enclosed Ideographic Supplement handled by is_cjk; emoji planes:
        // Mahjong/Card boxes through Symbols and Pictographs Extended-A/B
        | 0x1F000..=0x1FAFF
        | 0x1FC00..=0x1FFFF
    )
}

#[cfg(test)]
#[path = "user_fallback_tests.rs"]
mod tests;
