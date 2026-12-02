use super::*;

#[test]
fn auth_secret_cache_is_keyed_by_harness() {
    let model = HarnessAvailabilityModel {
        harnesses: default_harnesses(),
        auth_secrets: HashMap::from([(
            Harness::Claude,
            AuthSecretFetchState::Loaded(vec![AuthSecretEntry {
                name: "claude-secret".to_string(),
                owner: SecretOwner::CurrentUser,
            }]),
        )]),
        auth_secret_retry_after: HashMap::new(),
    };

    assert!(matches!(
        model.auth_secrets_for(Harness::Claude),
        AuthSecretFetchState::Loaded(entries) if entries[0].name == "claude-secret"
    ));
    assert!(matches!(
        model.auth_secrets_for(Harness::Codex),
        AuthSecretFetchState::NotFetched
    ));
}

#[test]
fn personal_secret_mutations_update_the_harness_cache() {
    let mut model = HarnessAvailabilityModel {
        harnesses: default_harnesses(),
        auth_secrets: HashMap::from([(Harness::Claude, AuthSecretFetchState::Loaded(Vec::new()))]),
        auth_secret_retry_after: HashMap::new(),
    };
    let entry = AuthSecretEntry {
        name: "personal".to_string(),
        owner: SecretOwner::CurrentUser,
    };

    model.insert_created_auth_secret_entry(Harness::Claude, entry);
    assert!(matches!(
        model.auth_secrets_for(Harness::Claude),
        AuthSecretFetchState::Loaded(entries) if entries.len() == 1
    ));

    model.remove_deleted_auth_secret_entries(
        Harness::Claude,
        "personal",
        &SecretOwner::CurrentUser,
    );
    assert!(matches!(
        model.auth_secrets_for(Harness::Claude),
        AuthSecretFetchState::Loaded(entries) if entries.is_empty()
    ));
}

#[test]
fn team_owned_secret_deletion_leaves_the_cached_list_untouched() {
    let owner = SecretOwner::Team {
        team_uid: "team-7".to_string(),
    };
    let mut model = HarnessAvailabilityModel {
        harnesses: default_harnesses(),
        auth_secrets: HashMap::from([(
            Harness::Claude,
            AuthSecretFetchState::Loaded(vec![AuthSecretEntry {
                name: "team".to_string(),
                owner: owner.clone(),
            }]),
        )]),
        auth_secret_retry_after: HashMap::new(),
    };

    model.remove_deleted_auth_secret_entries(Harness::Claude, "team", &owner);

    assert!(matches!(
        model.auth_secrets_for(Harness::Claude),
        AuthSecretFetchState::Loaded(entries)
            if entries.len() == 1 && entries[0].name == "team"
    ));
}
