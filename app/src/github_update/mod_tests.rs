use super::*;

#[test]
fn parse_7_segment() {
    let p = ParsedGithubVersion::parse("v0.2026.04.27.15.32.stable_03").unwrap();
    assert_eq!(p.major, 0);
    assert_eq!(p.year, 2026);
    assert_eq!(p.month, 4);
    assert_eq!(p.day, 27);
    assert_eq!(p.hour, 15);
    assert_eq!(p.minute, 32);
    assert_eq!(p.channel, "stable");
    assert_eq!(p.patch, 3);
}

#[test]
fn parse_5_segment() {
    let p = ParsedGithubVersion::parse("v0.2026.05.02-cn.0").unwrap();
    assert_eq!(p.major, 0);
    assert_eq!(p.year, 2026);
    assert_eq!(p.month, 5);
    assert_eq!(p.day, 2);
    assert_eq!(p.hour, 0);
    assert_eq!(p.minute, 0);
    assert_eq!(p.channel, "cn");
    assert_eq!(p.patch, 0);
}

#[test]
fn newer_patch_is_greater() {
    let a = ParsedGithubVersion::parse("v0.2026.04.27.15.32.stable_03").unwrap();
    let b = ParsedGithubVersion::parse("v0.2026.04.27.15.32.stable_05").unwrap();
    assert_eq!(b.cmp_numeric(&a), Ordering::Greater);
    assert_eq!(a.cmp_numeric(&b), Ordering::Less);
    assert_eq!(a.cmp_numeric(&a.clone()), Ordering::Equal);
}

#[test]
fn newer_date_5_segment() {
    let a = ParsedGithubVersion::parse("v0.2026.05.01-cn.0").unwrap();
    let b = ParsedGithubVersion::parse("v0.2026.05.02-cn.0").unwrap();
    assert_eq!(b.cmp_numeric(&a), Ordering::Greater);
}

#[test]
fn newer_date_is_greater() {
    let a = ParsedGithubVersion::parse("v0.2026.04.27.15.32.stable_03").unwrap();
    let b = ParsedGithubVersion::parse("v0.2026.04.28.10.00.stable_01").unwrap();
    assert_eq!(b.cmp_numeric(&a), Ordering::Greater);
}

#[test]
fn missing_prefix_or_components_fails() {
    assert!(ParsedGithubVersion::parse("0.2026.04.27.15.32.stable_03").is_err());
    assert!(ParsedGithubVersion::parse("v0.2026.04.27.15.stable_03").is_err());
    assert!(ParsedGithubVersion::parse("v0.2026.04.27.15.32.stable").is_err());
    assert!(ParsedGithubVersion::parse("v0.2026.05.02cn.0").is_err());
}

#[test]
fn tag_for_commit_matches_peeled_sha_with_release_tag() {
    let tags = vec![
        repo_tag("v0.2026.05.02-cn.0", "deadbeef"),
        repo_tag("v0.2026.05.03-cn.0", "cafef00d"),
    ];
    assert_eq!(
        tag_for_commit(&tags, "deadbeef").as_deref(),
        Some("v0.2026.05.02-cn.0")
    );
}

#[test]
fn tag_for_commit_ignores_non_release_shaped_tag() {
    let tags = vec![repo_tag("nightly-2026-05-02", "cafef00d")];
    assert_eq!(tag_for_commit(&tags, "cafef00d"), None);
}

#[test]
fn tag_for_commit_returns_none_for_unknown_sha() {
    let tags = vec![repo_tag("v0.2026.05.02-cn.0", "deadbeef")];
    assert_eq!(tag_for_commit(&tags, "ffffffff"), None);
    assert_eq!(tag_for_commit(&[], "deadbeef"), None);
}

#[test]
fn parse_link_rel_next_extracts_quoted_target() {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::LINK,
        r#"<https://api.github.com/repos/o/r/tags?per_page=100&page=2>; rel="next", <https://api.github.com/repos/o/r/tags?per_page=100&page=5>; rel="last""#
            .parse()
            .expect("valid header value"),
    );
    assert_eq!(
        parse_link_rel_next(&headers).as_deref(),
        Some("https://api.github.com/repos/o/r/tags?per_page=100&page=2")
    );
}

#[test]
fn parse_link_rel_next_is_none_without_next_rel() {
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::LINK,
        r#"<https://api.github.com/repos/o/r/tags?page=5>; rel="last""#
            .parse()
            .expect("valid header value"),
    );
    assert_eq!(parse_link_rel_next(&headers), None);
}

#[test]
fn parse_link_rel_next_is_none_without_link_header() {
    assert_eq!(
        parse_link_rel_next(&reqwest::header::HeaderMap::new()),
        None
    );
}

fn repo_tag(name: &str, sha: &str) -> RepoTag {
    RepoTag {
        name: name.to_string(),
        commit: RepoTagCommit {
            sha: sha.to_string(),
        },
    }
}

#[test]
fn version_cache_reads_legacy_string_tag_field() {
    let legacy = r#"{"sha":"deadbeef","tag":"v0.2026.05.02-cn.0","ts":1700000000}"#;
    let cache: VersionCache = serde_json::from_str(legacy).expect("legacy cache must parse");
    assert_eq!(cache.tag.as_deref(), Some("v0.2026.05.02-cn.0"));
}

#[test]
fn version_cache_without_tag_is_a_cached_miss() {
    let miss = r#"{"sha":"deadbeef","ts":1700000000}"#;
    let cache: VersionCache = serde_json::from_str(miss).expect("miss cache must parse");
    assert_eq!(cache.tag, None);
}

#[test]
fn parse_gh_hosts_yaml_reads_top_level_token() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("hosts.yml");
    std::fs::write(&path, "github.com:\n  oauth_token: top-level-token\n")
        .expect("write hosts.yml");
    assert_eq!(
        parse_gh_hosts_yaml(&path).as_deref(),
        Some("top-level-token")
    );
}

#[test]
fn parse_gh_hosts_yaml_falls_back_to_first_user_token() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("hosts.yml");
    std::fs::write(
        &path,
        "github.com:\n  users:\n    hehe:\n      oauth_token: user-token\n",
    )
    .expect("write hosts.yml");
    assert_eq!(parse_gh_hosts_yaml(&path).as_deref(), Some("user-token"));
}

#[test]
fn parse_gh_hosts_yaml_treats_null_user_mapping_as_no_token() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let path = tmp.path().join("hosts.yml");
    std::fs::write(&path, "github.com:\n  users:\n    hehe:\n").expect("write hosts.yml");
    assert_eq!(parse_gh_hosts_yaml(&path), None);
}

#[test]
fn parses_fork_build_stamp() {
    let v = ParsedGithubVersion::parse("20261118.174421").expect("build stamp must parse");
    assert_eq!(v.major, 0);
    assert_eq!(v.year, 2026);
    assert_eq!(v.month, 11);
    assert_eq!(v.day, 18);
    assert_eq!(v.hour, 17);
    assert_eq!(v.minute, 44);
    assert_eq!(v.channel, "local");
    assert_eq!(v.patch, 0);
}

#[test]
fn build_stamp_compares_against_release_tag() {
    let stamp = ParsedGithubVersion::parse("20261118.174421").expect("stamp parses");
    let release = ParsedGithubVersion::parse("v0.2026.10.12-cn.0").expect("release tag parses");
    // The 11-18 local build must read as newer than the 10-12 release, so the
    // updater stops offering to install an older artifact.
    assert_eq!(stamp.cmp_numeric(&release), Ordering::Greater);
    assert_eq!(release.cmp_numeric(&stamp), Ordering::Less);
}

#[test]
fn malformed_build_stamp_is_rejected() {
    assert!(ParsedGithubVersion::parse("2026111.174421").is_err());
    assert!(ParsedGithubVersion::parse("20261118.1744").is_err());
    assert!(ParsedGithubVersion::parse("20261118.17442x").is_err());
}

#[test]
fn urls_are_built_from_the_baked_repo() {
    assert_eq!(
        api_releases_latest_url(),
        format!("https://api.github.com/repos/{UPDATE_REPO}/releases/latest")
    );
    assert!(api_tags_list_url().contains(UPDATE_REPO));
    assert!(api_tags_list_url().ends_with(&format!("tags?per_page={TAGS_PER_PAGE}")));
    assert!(api_matching_refs_tags_url().ends_with(&format!("tags/{RELEASE_TAG_REF_PREFIX}")));
    assert!(api_git_tag_url("abc123").ends_with("git/tags/abc123"));
    assert!(api_git_tag_url("abc123").contains(UPDATE_REPO));
}

#[test]
fn api_urls_never_hardcode_the_default_repo() {
    // The repo is a compile-time input, so no URL may name it literally.
    for url in [
        api_releases_latest_url(),
        api_tags_list_url(),
        api_matching_refs_tags_url(),
        repo_releases_url(),
    ] {
        assert!(!url.contains("Heartcoolman") || UPDATE_REPO.contains("Heartcoolman"));
    }
}

#[test]
fn download_url_guard_rejects_other_repos() {
    assert!(!is_repo_release_download_url(
        "https://github.com/someone/else/releases/download/v0.2026.10.12-cn.0/Warp-cn.tar.gz"
    ));
    assert!(is_repo_release_download_url(&format!(
        "{}/download/v0.2026.10.12-cn.0/Warp-cn-aarch64.tar.gz",
        repo_releases_url()
    )));
}

#[test]
fn release_html_url_rebuilds_a_foreign_candidate() {
    let rebuilt = release_html_url("v0.2026.11.04-cn.0", Some("https://evil.example/tag/x"));
    assert_eq!(rebuilt, repo_release_tag_url("v0.2026.11.04-cn.0"));
    assert!(rebuilt.starts_with(&repo_releases_url()));
}
