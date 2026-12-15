use indexmap::IndexMap;
use settings_value::SettingsValue as _;

use super::{AIExecutionProfile, ExecutionProfileId, ExecutionProfilesConfig};
use crate::settings::AgentModeCommandExecutionPredicate;

fn config_with_default_only() -> ExecutionProfilesConfig {
    ExecutionProfilesConfig::default()
}

#[test]
fn default_collection_contains_reserved_default() {
    let config = config_with_default_only();
    let default_id = ExecutionProfileId::default_profile();
    assert!(config.profile(&default_id).is_some());
    assert!(config.profile(&default_id).unwrap().is_default_profile);
}

#[test]
fn file_round_trip_preserves_profiles_and_derives_default_marker() {
    let mut config = config_with_default_only();
    let custom_id = ExecutionProfileId::parse("code-review").unwrap();
    config.insert(
        custom_id.clone(),
        AIExecutionProfile {
            name: "Code Review".to_string(),
            command_allowlist: vec![
                AgentModeCommandExecutionPredicate::new_regex("cargo test").unwrap(),
            ],
            ..Default::default()
        },
    );

    let value = config.to_file_value();
    let restored = ExecutionProfilesConfig::from_file_value(&value).unwrap();

    assert_eq!(restored, config);
    let restored_default = restored
        .profile(&ExecutionProfileId::default_profile())
        .unwrap();
    assert!(restored_default.is_default_profile);
    assert!(!restored.profile(&custom_id).unwrap().is_default_profile);
}

#[test]
fn collection_without_default_key_is_rejected() {
    let default_id = ExecutionProfileId::default_profile();
    let mut profiles = IndexMap::new();
    profiles.insert(
        ExecutionProfileId::parse("other").unwrap(),
        AIExecutionProfile::default(),
    );
    assert!(ExecutionProfilesConfig::from_profiles(profiles).is_none());
    let _ = default_id;
}

#[test]
fn invalid_profile_key_rejects_whole_collection() {
    let value = serde_json::json!({
        "default": { "name": "Default" },
        "bad key!": { "name": "Bad" },
    });
    assert!(ExecutionProfilesConfig::from_file_value(&value).is_none());
}

#[test]
fn invalid_regex_rejects_whole_collection() {
    let value = serde_json::json!({
        "default": {
            "name": "Default",
            "command_allowlist": ["[unclosed"],
        },
    });
    assert!(ExecutionProfilesConfig::from_file_value(&value).is_none());
}

#[test]
fn invalid_permission_value_rejects_whole_collection() {
    let value = serde_json::json!({
        "default": {
            "name": "Default",
            "execute_commands": "sometimes",
        },
    });
    assert!(ExecutionProfilesConfig::from_file_value(&value).is_none());
}

#[test]
fn profile_id_validation_rules() {
    assert!(ExecutionProfileId::parse("default").unwrap().is_default());
    assert!(ExecutionProfileId::parse("code-review_1").is_some());
    assert!(ExecutionProfileId::parse("").is_none());
    assert!(ExecutionProfileId::parse("has space").is_none());
    assert!(ExecutionProfileId::parse("ünicode").is_none());
    assert!(ExecutionProfileId::new().as_str().starts_with("profile-"));
}
