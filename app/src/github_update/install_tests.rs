use super::*;

#[test]
fn sanitize_keeps_alnum_and_safe_punct() {
    assert_eq!(
        sanitize_for_path("v0.2026.05.02-cn.0"),
        "v0.2026.05.02-cn.0"
    );
    assert_eq!(sanitize_for_path("v 0/../etc"), "v_0_.._etc");
}

#[test]
fn shell_quote_escapes_single_quote() {
    let p = Path::new("/tmp/it's a test/x.app");
    assert_eq!(shell_quote(p), r"'/tmp/it'\''s a test/x.app'");
}

#[test]
fn staging_dir_path_is_tag_and_timestamp_scoped() {
    let dir = staging_dir_path(Path::new("/cache"), "v0.2026.05.02-cn.0", 1700000000);
    assert_eq!(
        dir,
        PathBuf::from("/cache/updates/v0.2026.05.02-cn.0/1700000000")
    );
}

#[test]
fn is_stale_attempt_uses_timestamp_dir_name() {
    let attempt = PathBuf::from("/cache/updates/v1/1000");
    assert!(!is_stale_attempt(&attempt, 1000 + STAGING_MAX_AGE_SECS));
    assert!(is_stale_attempt(&attempt, 1000 + STAGING_MAX_AGE_SECS + 1));
}

#[test]
fn is_stale_attempt_falls_back_to_mtime_for_foreign_names() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("not-a-timestamp");
    fs::create_dir_all(&dir).expect("create dir");

    // The mtime branch ignores `now_secs` entirely, so a dir created moments
    // ago is never stale.
    assert!(!is_stale_attempt(&dir, u64::MAX / 2));
    // An unreadable path is not treated as stale.
    assert!(!is_stale_attempt(&tmp.path().join("absent"), u64::MAX / 2));
}

#[test]
fn prune_removes_old_attempts_and_keeps_live_one() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = staging_root(tmp.path());
    let old = staging_dir_path(tmp.path(), "v1", 1000);
    let live = staging_dir_path(tmp.path(), "v1", 9000);
    fs::create_dir_all(old.join("ext")).expect("create old attempt");
    fs::create_dir_all(live.join("ext")).expect("create live attempt");
    fs::write(old.join("warp.tar.gz"), vec![7u8; 4096]).expect("write payload stand-in");

    let (removed, freed_bytes) = prune_staging_root(&root, 10_000, Some(&live));

    assert_eq!(removed, 1);
    assert_eq!(freed_bytes, 4096);
    assert!(!old.exists());
    assert!(live.exists());
}

#[test]
fn prune_keeps_young_attempts() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = staging_root(tmp.path());
    let recent = staging_dir_path(tmp.path(), "v1", 10_000 - 60);
    fs::create_dir_all(&recent).expect("create attempt dir");

    let (removed, freed_bytes) = prune_staging_root(&root, 10_000, None);

    assert_eq!((removed, freed_bytes), (0, 0));
    assert!(recent.exists());
}

#[test]
fn prune_drops_tag_dir_once_all_attempts_are_gone() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let root = staging_root(tmp.path());
    let old = staging_dir_path(tmp.path(), "v1", 1000);
    fs::create_dir_all(&old).expect("create attempt dir");

    let (removed, _) = prune_staging_root(&root, 1000 + STAGING_MAX_AGE_SECS + 1, None);

    assert_eq!(removed, 1);
    assert!(!root.join("v1").exists(), "exhausted tag dir is reclaimed");
}

#[test]
fn prune_on_missing_staging_root_is_a_noop() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let missing = staging_root(tmp.path()).join("absent");

    assert_eq!(prune_staging_root(&missing, 10_000, None), (0, 0));
}
