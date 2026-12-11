use super::*;

#[test]
fn auto_indexing_requires_codebase_context_and_auto_indexing() {
    assert!(codebase_auto_indexing_enabled(true, true));
    assert!(!codebase_auto_indexing_enabled(false, true));
    assert!(!codebase_auto_indexing_enabled(true, false));
    assert!(!codebase_auto_indexing_enabled(false, false));
}

#[test]
fn candidate_roots_are_deduped_before_filtering() {
    let roots = vec!["/repo", "/repo", "/other"];
    let candidates = auto_index_candidate_roots(roots, |root| *root != "/other");

    assert_eq!(candidates, vec!["/repo"]);
}
