use std::cell::Cell;
use std::rc::Rc;

use warpui::App;

use super::*;
use crate::ai::mcp::TemplatableMCPServerManager;
use crate::auth::AuthStateProvider;
use crate::auth::auth_manager::AuthManager;
use crate::network::NetworkStatus;
use crate::server::server_api::ServerApiProvider;
use crate::terminal::input::models::query_model_picker_choices;
use crate::test_util::settings::initialize_settings_for_tests;
use crate::workspaces::user_workspaces::UserWorkspaces;

// -- DisableReason::should_clear_preference tests --

#[test]
fn should_clear_preference_admin_disabled() {
    // AdminDisabled always clears, regardless of BYOK status.
    assert!(DisableReason::AdminDisabled.should_clear_preference(false));
    assert!(DisableReason::AdminDisabled.should_clear_preference(true));
}

#[test]
fn should_clear_preference_unavailable() {
    assert!(DisableReason::Unavailable.should_clear_preference(false));
    assert!(DisableReason::Unavailable.should_clear_preference(true));
}

#[test]
fn should_not_clear_preference_out_of_requests() {
    // Transient — never clears.
    assert!(!DisableReason::OutOfRequests.should_clear_preference(false));
    assert!(!DisableReason::OutOfRequests.should_clear_preference(true));
}

#[test]
fn should_not_clear_preference_provider_outage() {
    // Transient — never clears.
    assert!(!DisableReason::ProviderOutage.should_clear_preference(false));
    assert!(!DisableReason::ProviderOutage.should_clear_preference(true));
}

#[test]
fn should_clear_preference_requires_upgrade_without_byok() {
    // No BYOK key → server will reject → clear.
    assert!(DisableReason::RequiresUpgrade.should_clear_preference(false));
}

#[test]
fn should_not_clear_preference_requires_upgrade_with_byok() {
    // BYOK key present → server allows → keep.
    assert!(!DisableReason::RequiresUpgrade.should_clear_preference(true));
}

#[test]
fn llm_info_deserializes_without_base_model_name() {
    let raw = r#"{
            "display_name": "gpt-4o",
            "id": "gpt-4o",
            "usage_metadata": {
                "request_multiplier": 1,
                "credit_multiplier": null
            },
            "description": null,
            "disable_reason": null,
            "vision_supported": false,
            "spec": null,
            "provider": "Unknown"
        }"#;

    let info: LLMInfo = serde_json::from_str(raw).expect("should deserialize");
    assert_eq!(info.display_name, "gpt-4o");
    assert_eq!(info.base_model_name, "gpt-4o");
}

#[test]
fn llm_info_deserializes_host_configs_as_vec() {
    // Wire format from server: host_configs is a Vec
    let raw = r#"{
            "display_name": "gpt-4o",
            "id": "gpt-4o",
            "usage_metadata": { "request_multiplier": 1, "credit_multiplier": null },
            "provider": "OpenAI",
            "host_configs": [
                { "enabled": true, "model_routing_host": "DirectApi" },
                { "enabled": false, "model_routing_host": "AwsBedrock" }
            ]
        }"#;

    let info: LLMInfo = serde_json::from_str(raw).expect("should deserialize vec format");
    assert_eq!(info.display_name, "gpt-4o");
    assert_eq!(info.host_configs.len(), 2);
    assert!(
        info.host_configs
            .get(&LLMModelHost::DirectApi)
            .unwrap()
            .enabled
    );
    assert!(
        !info
            .host_configs
            .get(&LLMModelHost::AwsBedrock)
            .unwrap()
            .enabled
    );
}

#[test]
fn llm_info_round_trip_serializes_and_deserializes() {
    // Start with wire format (Vec)
    let wire_json = r#"{
            "display_name": "claude-3",
            "base_model_name": "claude-3",
            "id": "claude-3",
            "usage_metadata": { "request_multiplier": 2, "credit_multiplier": 1.5 },
            "description": "A powerful model",
            "vision_supported": true,
            "provider": "Anthropic",
            "host_configs": [
                { "enabled": true, "model_routing_host": "DirectApi" }
            ]
        }"#;

    // Deserialize from wire format
    let info: LLMInfo = serde_json::from_str(wire_json).expect("should deserialize");

    // Serialize (produces HashMap format)
    let serialized = serde_json::to_string(&info).expect("should serialize");

    // Deserialize again (from HashMap format)
    let round_tripped: LLMInfo =
        serde_json::from_str(&serialized).expect("should deserialize after round trip");

    assert_eq!(info, round_tripped);
}

#[test]
fn custom_routers_keep_the_dataflow_icon() {
    // `is_auto` is a name/id substring match, so a router called "Auto Router"
    // trips it. The custom-router branch is checked first so those rows keep
    // their own icon.
    let llm = server_llm("Auto Router", None);

    assert_eq!(
        model_leading_icon(
            &llm,
            ModelIconFlags {
                is_custom_router: true,
                is_auto: true,
                ..Default::default()
            }
        ),
        Icon::Dataflow
    );
}

#[test]
fn models_without_a_host_fall_back_to_the_provider_icon() {
    let mut llm = server_llm("gpt-test", None);
    llm.provider = LLMProvider::OpenAI;
    assert_eq!(
        model_leading_icon(&llm, ModelIconFlags::default()),
        Icon::OpenAILogo
    );

    // Providers with no logo of their own land on the agent glyph.
    llm.provider = LLMProvider::Unknown;
    assert_eq!(
        model_leading_icon(&llm, ModelIconFlags::default()),
        Icon::Agent
    );
}

// -- build_custom_llm_infos / display label tests --

fn endpoint(
    name: &str,
    url: &str,
    api_key: &str,
    models: Vec<CustomEndpointModel>,
) -> CustomEndpoint {
    CustomEndpoint {
        name: name.into(),
        url: url.into(),
        api_key: api_key.into(),
        schema: Default::default(),
        models,
    }
}

fn disabled_agent_llm(id: &str, display_name: &str) -> LLMInfo {
    LLMInfo {
        disable_reason: Some(DisableReason::Unavailable),
        ..agent_llm(id, display_name)
    }
}

fn model(name: &str, alias: Option<&str>, config_key: &str) -> CustomEndpointModel {
    CustomEndpointModel {
        name: name.into(),
        alias: alias.map(|s| s.into()),
        config_key: config_key.into(),
    }
}

#[test]
fn custom_llm_infos_built_from_endpoints() {
    let keys = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "My Endpoint",
            "https://x.io",
            "k",
            vec![
                model("gpt-4", Some("fast"), "uuid-1"),
                model("llama", None, "uuid-2"),
            ],
        )],
        ..Default::default()
    };
    let infos = build_custom_llm_infos(&keys.custom_endpoints);
    assert_eq!(infos.len(), 2);
    assert_eq!(infos[0].display_name, "fast");
    assert_eq!(infos[0].id.as_str(), "uuid-1");
    assert_eq!(
        infos[0].description.as_deref(),
        Some("Custom · My Endpoint")
    );
    assert_eq!(infos[1].display_name, "llama");
    assert_eq!(infos[1].id.as_str(), "uuid-2");
}

#[test]
fn custom_llm_display_name_uses_alias_when_present() {
    let keys = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "ep",
            "https://a.io",
            "k",
            vec![model("raw-name", Some("My Alias"), "uuid-a")],
        )],
        ..Default::default()
    };
    let infos = build_custom_llm_infos(&keys.custom_endpoints);
    assert_eq!(infos[0].display_name, "My Alias");
}

#[test]
fn custom_llm_display_name_falls_back_to_name_when_alias_missing() {
    let keys = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "ep",
            "https://a.io",
            "k",
            vec![model("raw-name", None, "uuid-a")],
        )],
        ..Default::default()
    };
    let infos = build_custom_llm_infos(&keys.custom_endpoints);
    assert_eq!(infos[0].display_name, "raw-name");
}

#[test]
fn custom_endpoint_usage_display_label_resolves_alias_name_and_generic_fallback() {
    let keys = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "ep",
            "https://a.io",
            "k",
            vec![
                model("raw-alias", Some("Alias"), "uuid-alias"),
                model("raw-name", None, "uuid-name"),
                model("raw~name", None, "uuid-tilde-name"),
            ],
        )],
        ..Default::default()
    };
    let preferences = LLMPreferences::for_test(build_custom_llm_infos(&keys.custom_endpoints));

    assert_eq!(
        preferences.custom_endpoint_usage_display_label("uuid-alias"),
        "Alias"
    );
    assert_eq!(
        preferences.custom_endpoint_usage_display_label("uuid-name"),
        "raw-name"
    );
    assert_eq!(
        preferences.custom_endpoint_usage_display_label("uuid-tilde-name"),
        "raw~name"
    );
    assert_eq!(
        preferences.custom_endpoint_usage_display_label("unknown"),
        CUSTOM_ENDPOINT_USAGE_FALLBACK_LABEL
    );
}

#[test]
fn custom_llm_infos_skip_endpoints_with_empty_api_key() {
    let keys = ai::api_keys::ApiKeys {
        custom_endpoints: vec![
            endpoint("bad", "https://a.io", "", vec![model("m", None, "uuid-x")]),
            endpoint(
                "good",
                "https://b.io",
                "k",
                vec![model("m", None, "uuid-y")],
            ),
        ],
        ..Default::default()
    };
    let infos = build_custom_llm_infos(&keys.custom_endpoints);
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].id.as_str(), "uuid-y");
}

#[test]
fn custom_llm_infos_skip_models_without_config_key() {
    let keys = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "ep",
            "https://a.io",
            "k",
            vec![
                model("unconfigured", None, ""),
                model("ready", None, "uuid-a"),
            ],
        )],
        ..Default::default()
    };
    let infos = build_custom_llm_infos(&keys.custom_endpoints);
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].display_name, "ready");
}

#[test]
fn removing_model_row_purges_from_custom_llms() {
    let before = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "ep",
            "https://a.io",
            "k",
            vec![model("a", None, "uuid-a"), model("b", None, "uuid-b")],
        )],
        ..Default::default()
    };
    assert_eq!(build_custom_llm_infos(&before.custom_endpoints).len(), 2);

    let after = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "ep",
            "https://a.io",
            "k",
            vec![model("b", None, "uuid-b")],
        )],
        ..Default::default()
    };
    let infos = build_custom_llm_infos(&after.custom_endpoints);
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].id.as_str(), "uuid-b");
    assert!(infos.iter().all(|i| i.id.as_str() != "uuid-a"));
}

#[test]
fn removing_endpoint_purges_all_its_models_from_custom_llms() {
    let before = ai::api_keys::ApiKeys {
        custom_endpoints: vec![
            endpoint(
                "keep",
                "https://a.io",
                "k",
                vec![model("k1", None, "uuid-k1")],
            ),
            endpoint(
                "goner",
                "https://b.io",
                "k",
                vec![model("g1", None, "uuid-g1"), model("g2", None, "uuid-g2")],
            ),
        ],
        ..Default::default()
    };
    assert_eq!(build_custom_llm_infos(&before.custom_endpoints).len(), 3);

    let after = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "keep",
            "https://a.io",
            "k",
            vec![model("k1", None, "uuid-k1")],
        )],
        ..Default::default()
    };
    let infos = build_custom_llm_infos(&after.custom_endpoints);
    assert_eq!(infos.len(), 1);
    assert_eq!(infos[0].id.as_str(), "uuid-k1");
}

// -- is_cloud_runnable_oz_model_id tests --

#[test]
fn is_cloud_runnable_oz_model_id_classifies_ids() {
    // A custom-endpoint (BYOK) model whose id is a bare `config_key` UUID —
    // this is the id that triggered the reported handoff failure.
    let keys = ai::api_keys::ApiKeys {
        custom_endpoints: vec![endpoint(
            "ep",
            "https://a.io",
            "k",
            vec![model("gpt", None, "52941f14-1b74-4afa-8f02-cdd5243b5aa9")],
        )],
        ..Default::default()
    };
    let preferences = LLMPreferences::for_test(build_custom_llm_infos(&keys.custom_endpoints));

    // Custom-endpoint (BYOK) UUID id — not cloud-runnable.
    assert!(
        !preferences
            .is_cloud_runnable_oz_model_id(&LLMId::from("52941f14-1b74-4afa-8f02-cdd5243b5aa9"))
    );
    // Local custom router — not cloud-runnable.
    assert!(
        !preferences.is_cloud_runnable_oz_model_id(&LLMId::from("custom-router:local:my-router"))
    );
    // Cloud/team custom router — cloud-runnable: the server accepts the
    // `custom-router:cloud:` prefix at spawn and resolves it server-side.
    assert!(
        preferences.is_cloud_runnable_oz_model_id(&LLMId::from("custom-router:cloud:team-router"))
    );
    // Warp Oz slugs — cloud-runnable.
    assert!(preferences.is_cloud_runnable_oz_model_id(&LLMId::from("auto")));
    assert!(preferences.is_cloud_runnable_oz_model_id(&LLMId::from("auto-genius")));
    // A server-provided (non-custom, non-local-router) id is treated as
    // runnable; only definitively non-runnable ids are downgraded.
    assert!(preferences.is_cloud_runnable_oz_model_id(&LLMId::from("claude-4-opus")));
}

// -- Disable-aware default fallback tests --

fn server_llm(id: &str, disable_reason: Option<DisableReason>) -> LLMInfo {
    LLMInfo {
        display_name: id.to_string(),
        base_model_name: id.to_string(),
        id: id.into(),
        reasoning_level: None,
        usage_metadata: LLMUsageMetadata {
            request_multiplier: 1,
            credit_multiplier: None,
        },
        description: None,
        disable_reason,
        vision_supported: false,
        spec: None,
        provider: LLMProvider::Unknown,
        host_configs: HashMap::new(),
        discount_percentage: None,
        context_window: LLMContextWindow::default(),
    }
}

fn available(default_id: &str, choices: Vec<LLMInfo>) -> AvailableLLMs {
    AvailableLLMs {
        default_id: default_id.into(),
        choices,
        preferred_codex_model_id: None,
    }
}

#[test]
fn deserialized_available_llms_with_missing_default_does_not_panic() {
    // `AvailableLLMs::new()` guarantees `default_id` is one of `choices`, but
    // deserialization (e.g. a stale persisted cache or a server payload)
    // bypasses `new()`. Build such a struct, round-trip it through serde, and
    // confirm `default_llm_info()` falls back to the first choice instead of
    // panicking (Sentry: "Default LLM ID must be present in choices").
    let original = available(
        "missing-default",
        vec![server_llm("gpt-x", None), server_llm("gpt-y", None)],
    );
    let json = serde_json::to_string(&original).expect("should serialize");
    let deserialized: AvailableLLMs = serde_json::from_str(&json).expect("should deserialize");

    assert_eq!(deserialized.default_id.as_str(), "missing-default");
    assert_eq!(deserialized.default_llm_info().id.as_str(), "gpt-x");
}

#[test]
fn active_models_fall_back_to_usable_choice_or_custom_endpoint_when_default_disabled() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        app.add_singleton_model(|_| ServerApiProvider::new_for_test());
        app.add_singleton_model(|_| AuthStateProvider::new_for_test());
        app.add_singleton_model(AuthManager::new_for_test);
        app.add_singleton_model(|_| NetworkStatus::new());
        app.add_singleton_model(UserWorkspaces::default_mock);
        app.add_singleton_model(|_| TemplatableMCPServerManager::default());
        let llm_preferences = app.add_singleton_model(LLMPreferences::new);
        app.add_singleton_model(crate::ai::execution_profiles::AIExecutionProfilesModel::new);

        let custom_model_id = LLMId::from("custom-config-key");
        ApiKeyManager::handle(&app).update(&mut app, |api_key_manager, ctx| {
            api_key_manager.add_custom_endpoint(
                ai::api_keys::CustomEndpointParams {
                    name: "local".to_string(),
                    url: "https://example.com/v1".to_string(),
                    api_key: "test-key".to_string(),
                    models: vec![(
                        "custom-model".to_string(),
                        None,
                        Some(custom_model_id.to_string()),
                    )],
                    schema: ai::api_keys::CustomEndpointSchema::default(),
                },
                ctx,
            );
        });

        // The base/coding default is admin-disabled but another hosted choice
        // is usable; every hosted CLI agent choice is admin-disabled.
        let models = ModelsByFeature {
            agent_mode: available(
                "auto",
                vec![
                    server_llm("auto", Some(DisableReason::AdminDisabled)),
                    server_llm("gpt-x", None),
                ],
            ),
            coding: available(
                "auto",
                vec![
                    server_llm("auto", Some(DisableReason::AdminDisabled)),
                    server_llm("gpt-x", None),
                ],
            ),
            cli_agent: Some(available(
                "cli-agent-auto",
                vec![server_llm(
                    "cli-agent-auto",
                    Some(DisableReason::AdminDisabled),
                )],
            )),
            computer_use: None,
        };
        llm_preferences.update(&mut app, |preferences, ctx| {
            preferences.update_feature_model_choices(Ok(models), ctx);
        });

        llm_preferences.read(&app, |preferences, app| {
            // Falls back to the first usable hosted choice.
            assert_eq!(
                preferences.get_active_base_model(app, None).id.as_str(),
                "gpt-x"
            );
            assert_eq!(
                preferences.get_active_coding_model(app, None).id.as_str(),
                "gpt-x"
            );
            // No usable hosted CLI choice → falls back to the custom endpoint.
            assert_eq!(
                preferences.get_active_cli_agent_model(app, None).id,
                custom_model_id
            );
        });
    });
}

/// Runs picker-query assertions with searchable, selectable, and disabled model fixtures plus
/// the app singletons consulted by model eligibility logic. The scope is teamless: these
/// fixtures exercise ordering and filtering, not team credential policy.
fn with_model_picker_query_test_context(f: impl FnOnce(&LLMPreferences, &AppContext) + 'static) {
    App::test((), |app| async move {
        app.add_singleton_model(|_| AuthStateProvider::new_for_test());
        app.add_singleton_model(UserWorkspaces::default_mock);

        let agent_mode = AvailableLLMs::new(
            "auto".into(),
            vec![
                agent_llm("auto", "auto (cost-efficient)"),
                agent_llm("gpt-5", "GPT 5"),
                disabled_agent_llm("disabled-gpt", "GPT Disabled"),
            ],
            None,
        )
        .expect("choices are non-empty");
        let mut preferences = LLMPreferences::for_test(Vec::new());
        preferences.set_models_by_feature_for_test(ModelsByFeature {
            agent_mode,
            ..Default::default()
        });
        app.read(|app_ctx| {
            f(&preferences, app_ctx);
        });
    });
}

#[test]
fn active_models_use_default_when_usable() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        app.add_singleton_model(|_| ServerApiProvider::new_for_test());
        app.add_singleton_model(|_| AuthStateProvider::new_for_test());
        app.add_singleton_model(AuthManager::new_for_test);
        app.add_singleton_model(|_| NetworkStatus::new());
        app.add_singleton_model(UserWorkspaces::default_mock);
        app.add_singleton_model(|_| TemplatableMCPServerManager::default());
        let llm_preferences = app.add_singleton_model(LLMPreferences::new);
        app.add_singleton_model(crate::ai::execution_profiles::AIExecutionProfilesModel::new);

        let models = ModelsByFeature {
            agent_mode: available(
                "auto",
                vec![server_llm("auto", None), server_llm("gpt-x", None)],
            ),
            coding: available("auto", vec![server_llm("auto", None)]),
            cli_agent: Some(available(
                "cli-agent-auto",
                vec![server_llm("cli-agent-auto", None)],
            )),
            computer_use: None,
        };
        llm_preferences.update(&mut app, |preferences, ctx| {
            preferences.update_feature_model_choices(Ok(models), ctx);
        });

        llm_preferences.read(&app, |preferences, app| {
            assert_eq!(
                preferences.get_active_base_model(app, None).id.as_str(),
                "auto"
            );
            assert_eq!(
                preferences
                    .get_active_cli_agent_model(app, None)
                    .id
                    .as_str(),
                "cli-agent-auto"
            );
        });
    });
}

fn agent_llm(id: &str, display_name: &str) -> LLMInfo {
    LLMInfo {
        display_name: display_name.to_owned(),
        base_model_name: display_name.to_owned(),
        id: id.into(),
        reasoning_level: None,
        usage_metadata: LLMUsageMetadata {
            request_multiplier: 1,
            credit_multiplier: None,
        },
        description: None,
        disable_reason: None,
        vision_supported: false,
        spec: None,
        provider: LLMProvider::Unknown,
        host_configs: HashMap::new(),
        discount_percentage: None,
        context_window: LLMContextWindow::default(),
    }
}

/// Preferences whose agent-mode models are a server-style list with an
/// `"auto"` default plus one concrete model.
fn preferences_for_agent_mode_model_tests() -> LLMPreferences {
    let agent_mode = AvailableLLMs::new(
        "auto".into(),
        vec![
            agent_llm("auto", "auto (cost-efficient)"),
            agent_llm("claude-opus", "Opus"),
        ],
        None,
    )
    .expect("choices are non-empty");
    let mut preferences = LLMPreferences::for_test(Vec::new());
    preferences.set_models_by_feature_for_test(ModelsByFeature {
        agent_mode,
        ..Default::default()
    });
    preferences
}

#[cfg(not(target_family = "wasm"))]
fn with_computer_use_test_context(f: impl FnOnce(&mut App) + 'static) {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        app.add_singleton_model(|_| ServerApiProvider::new_for_test());
        app.add_singleton_model(|_| AuthStateProvider::new_for_test());
        app.add_singleton_model(AuthManager::new_for_test);
        app.add_singleton_model(|_| NetworkStatus::new());
        app.add_singleton_model(UserWorkspaces::default_mock);
        app.add_singleton_model(|_| TemplatableMCPServerManager::default());
        app.add_singleton_model(|_| {
            let mut preferences = LLMPreferences::for_test(Vec::new());
            preferences.set_models_by_feature_for_test(ModelsByFeature {
                computer_use: Some(
                    AvailableLLMs::new(
                        "computer-use-agent-auto".into(),
                        vec![
                            agent_llm("computer-use-agent-auto", "auto"),
                            agent_llm("computer-use-model", "selected"),
                        ],
                        None,
                    )
                    .unwrap(),
                ),
                ..Default::default()
            });
            preferences
        });
        app.add_singleton_model(crate::ai::execution_profiles::AIExecutionProfilesModel::new);
        f(&mut app);
    });
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn computer_use_model_override_takes_precedence_over_the_default() {
    with_computer_use_test_context(|app| {
        let preferences = LLMPreferences::handle(app);
        let terminal_view_id = EntityId::new();

        preferences.update(app, |preferences, _| {
            preferences
                .set_computer_use_llm_override(terminal_view_id, Some("computer-use-model".into()));
        });

        preferences.read(app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_computer_use_model(ctx, Some(terminal_view_id))
                    .id
                    .as_str(),
                "computer-use-model"
            );
        });
    });
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn computer_use_default_override_uses_the_default_model() {
    with_computer_use_test_context(|app| {
        let preferences = LLMPreferences::handle(app);
        let terminal_view_id = EntityId::new();

        preferences.update(app, |preferences, _| {
            preferences.set_computer_use_llm_override(terminal_view_id, None);
        });

        preferences.read(app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_computer_use_model(ctx, Some(terminal_view_id))
                    .id
                    .as_str(),
                "computer-use-agent-auto"
            );
        });
    });
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn computer_use_model_falls_back_to_the_default_without_a_terminal_override() {
    with_computer_use_test_context(|app| {
        let preferences = LLMPreferences::handle(app);
        let terminal_view_id = EntityId::new();

        preferences.read(app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_computer_use_model(ctx, Some(terminal_view_id))
                    .id
                    .as_str(),
                "computer-use-agent-auto"
            );
        });
    });
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn clearing_computer_use_model_override_restores_the_default_model() {
    with_computer_use_test_context(|app| {
        let preferences = LLMPreferences::handle(app);
        let terminal_view_id = EntityId::new();
        preferences.update(app, |preferences, _| {
            preferences
                .set_computer_use_llm_override(terminal_view_id, Some("computer-use-model".into()));
        });

        preferences.update(app, |preferences, _| {
            preferences.clear_computer_use_llm_override(terminal_view_id);
        });

        preferences.read(app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_computer_use_model(ctx, Some(terminal_view_id))
                    .id
                    .as_str(),
                "computer-use-agent-auto"
            );
        });
    });
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn computer_use_model_override_falls_back_to_default_for_an_unknown_model() {
    with_computer_use_test_context(|app| {
        let preferences = LLMPreferences::handle(app);
        let terminal_view_id = EntityId::new();

        preferences.update(app, |preferences, _| {
            preferences
                .set_computer_use_llm_override(terminal_view_id, Some("unknown-model".into()));
        });

        preferences.read(app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_computer_use_model(ctx, Some(terminal_view_id))
                    .id
                    .as_str(),
                "computer-use-agent-auto"
            );
        });
    });
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn resetting_session_model_overrides_restores_the_computer_use_default_model() {
    with_computer_use_test_context(|app| {
        let preferences = LLMPreferences::handle(app);
        let terminal_view_id = EntityId::new();
        preferences.update(app, |preferences, _| {
            preferences
                .set_computer_use_llm_override(terminal_view_id, Some("computer-use-model".into()));
        });

        preferences.update(app, |preferences, _| preferences.reset_session_overrides());

        preferences.read(app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_computer_use_model(ctx, Some(terminal_view_id))
                    .id
                    .as_str(),
                "computer-use-agent-auto"
            );
        });
    });
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn resetting_session_model_overrides_restores_the_agent_mode_default_model() {
    with_computer_use_test_context(|app| {
        let preferences = LLMPreferences::handle(app);
        let terminal_view_id = EntityId::new();
        preferences.update(app, |preferences, ctx| {
            preferences.add_agent_mode_model_for_test(agent_llm("claude-opus", "Opus"));
            preferences.set_agent_mode_llm_override(terminal_view_id, "claude-opus".into(), ctx);
        });

        preferences.update(app, |preferences, _| preferences.reset_session_overrides());

        preferences.read(app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_base_model(ctx, Some(terminal_view_id))
                    .id
                    .as_str(),
                "auto"
            );
        });
    });
}

#[test]
fn shared_model_picker_query_orders_filters_and_marks_disabled_choices() {
    with_model_picker_query_test_context(|preferences, app| {
        let all = query_model_picker_choices(
            preferences,
            preferences.get_base_llm_choices_for_agent_mode(app),
            "",
            None,
            app,
        );
        assert_eq!(
            all.first().map(|choice| choice.llm.id.as_str()),
            Some("auto")
        );
        assert_eq!(
            all.last().map(|choice| choice.llm.id.as_str()),
            Some("disabled-gpt")
        );
        assert!(!all.last().expect("disabled choice").is_selectable());

        let filtered = query_model_picker_choices(
            preferences,
            preferences.get_base_llm_choices_for_agent_mode(app),
            "gpt 5",
            None,
            app,
        );
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].llm.id.as_str(), "gpt-5");
        assert!(filtered[0].name_match_result.is_some());
        assert!(filtered[0].is_selectable());
    });
}

#[test]
fn selecting_default_agent_mode_model_clears_the_session_override() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        app.add_singleton_model(|_| ServerApiProvider::new_for_test());
        app.add_singleton_model(|_| AuthStateProvider::new_for_test());
        app.add_singleton_model(AuthManager::new_for_test);
        app.add_singleton_model(|_| NetworkStatus::new());
        app.add_singleton_model(UserWorkspaces::default_mock);
        app.add_singleton_model(|_| TemplatableMCPServerManager::default());
        let preferences = app.add_singleton_model(|_| preferences_for_agent_mode_model_tests());
        app.add_singleton_model(crate::ai::execution_profiles::AIExecutionProfilesModel::new);
        let surface_id = EntityId::new();

        preferences.update(&mut app, |preferences, ctx| {
            preferences.set_agent_mode_llm_override(surface_id, LLMId::from("claude-opus"), ctx);
            preferences.update_preferred_agent_mode_llm(&LLMId::from("auto"), surface_id, ctx);
        });

        preferences.read(&app, |preferences, _| {
            assert_eq!(
                preferences.base_llm_for_terminal_view.get(&surface_id),
                None
            );
        });
        preferences.read(&app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_base_model(ctx, Some(surface_id))
                    .id
                    .as_str(),
                "auto"
            );
        });
    });
}

#[test]
fn explicit_child_model_pin_preserves_gui_behavior_and_only_emits_for_effective_changes() {
    App::test((), |mut app| async move {
        initialize_settings_for_tests(&mut app);
        app.add_singleton_model(|_| ServerApiProvider::new_for_test());
        app.add_singleton_model(|_| AuthStateProvider::new_for_test());
        app.add_singleton_model(AuthManager::new_for_test);
        app.add_singleton_model(|_| NetworkStatus::new());
        app.add_singleton_model(UserWorkspaces::default_mock);
        app.add_singleton_model(|_| TemplatableMCPServerManager::default());
        let preferences = app.add_singleton_model(|_| preferences_for_agent_mode_model_tests());
        app.add_singleton_model(crate::ai::execution_profiles::AIExecutionProfilesModel::new);
        let active_model_events = Rc::new(Cell::new(0));
        let captured_events = active_model_events.clone();
        app.update(|ctx| {
            ctx.subscribe_to_model(&preferences, move |_, event, _| {
                if matches!(event, LLMPreferencesEvent::UpdatedActiveAgentModeLLM) {
                    captured_events.set(captured_events.get() + 1);
                }
            });
        });

        let surface_id = EntityId::new();
        preferences.update(&mut app, |preferences, ctx| {
            preferences.set_agent_mode_llm_override(surface_id, LLMId::from("auto"), ctx);
        });
        assert_eq!(active_model_events.get(), 0);
        preferences.read(&app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_base_model(ctx, Some(surface_id))
                    .id
                    .as_str(),
                "auto"
            );
            assert_eq!(
                preferences
                    .base_llm_for_terminal_view
                    .get(&surface_id)
                    .map(LLMId::as_str),
                Some("auto")
            );
        });

        preferences.update(&mut app, |preferences, ctx| {
            preferences.set_agent_mode_llm_override(surface_id, LLMId::from("claude-opus"), ctx);
        });
        assert_eq!(active_model_events.get(), 1);
        preferences.update(&mut app, |preferences, ctx| {
            preferences.set_agent_mode_llm_override(surface_id, LLMId::from("claude-opus"), ctx);
        });
        assert_eq!(active_model_events.get(), 1);
    });
}

fn setup_agent_mode_resolution_test(app: &mut App) -> warpui::ModelHandle<LLMPreferences> {
    initialize_settings_for_tests(app);
    app.add_singleton_model(|_| ServerApiProvider::new_for_test());
    app.add_singleton_model(|_| AuthStateProvider::new_for_test());
    app.add_singleton_model(AuthManager::new_for_test);
    app.add_singleton_model(|_| NetworkStatus::new());
    app.add_singleton_model(UserWorkspaces::default_mock);
    app.add_singleton_model(|_| TemplatableMCPServerManager::default());
    let preferences = app.add_singleton_model(|_| preferences_for_agent_mode_model_tests());
    app.add_singleton_model(crate::ai::execution_profiles::AIExecutionProfilesModel::new);
    preferences
}

fn set_default_profile_base_model(app: &mut App, model_id: &str) {
    let model_id = LLMId::from(model_id);
    crate::ai::execution_profiles::AIExecutionProfilesModel::handle(app).update(
        app,
        |profiles, ctx| {
            profiles.set_base_model(
                &crate::ai::execution_profiles::ExecutionProfileId::default_profile(),
                Some(model_id.clone()),
                ctx,
            );
        },
    );
}

#[test]
fn profile_base_model_is_used_when_no_explicit_pin() {
    App::test((), |mut app| async move {
        let preferences = setup_agent_mode_resolution_test(&mut app);
        set_default_profile_base_model(&mut app, "claude-opus");
        let surface_id = EntityId::new();

        preferences.read(&app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_base_model(ctx, Some(surface_id))
                    .id
                    .as_str(),
                "claude-opus"
            );
        });
    })
}

#[test]
fn explicit_pin_takes_precedence_over_profile_model() {
    App::test((), |mut app| async move {
        let preferences = setup_agent_mode_resolution_test(&mut app);
        set_default_profile_base_model(&mut app, "claude-opus");
        let surface_id = EntityId::new();

        preferences.update(&mut app, |preferences, ctx| {
            preferences.set_agent_mode_llm_override(surface_id, LLMId::from("auto"), ctx);
        });

        preferences.read(&app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_base_model(ctx, Some(surface_id))
                    .id
                    .as_str(),
                "auto"
            );
        });
    })
}

#[test]
fn unavailable_profile_model_falls_back_and_keeps_the_file_value() {
    App::test((), |mut app| async move {
        let preferences = setup_agent_mode_resolution_test(&mut app);
        set_default_profile_base_model(&mut app, "removed-model");
        let surface_id = EntityId::new();

        preferences.read(&app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_base_model(ctx, Some(surface_id))
                    .id
                    .as_str(),
                "auto"
            );
        });

        let config = app.read(|ctx| {
            crate::settings::AISettings::as_ref(ctx)
                .execution_profiles
                .clone()
        });
        let default = config
            .profile(&crate::ai::execution_profiles::ExecutionProfileId::default_profile())
            .unwrap();
        assert_eq!(
            default.base_model.clone().map(|id| id.to_string()),
            Some("removed-model".to_string())
        );
    })
}

#[test]
fn normal_selection_writes_the_profile_without_a_terminal_pin() {
    App::test((), |mut app| async move {
        let preferences = setup_agent_mode_resolution_test(&mut app);
        let surface_id = EntityId::new();

        preferences.update(&mut app, |preferences, ctx| {
            preferences.set_agent_mode_profile_model(&LLMId::from("claude-opus"), surface_id, ctx);
        });

        preferences.read(&app, |preferences, _| {
            assert_eq!(
                preferences.base_llm_for_terminal_view.get(&surface_id),
                None
            );
        });

        let config = app.read(|ctx| {
            crate::settings::AISettings::as_ref(ctx)
                .execution_profiles
                .clone()
        });
        let default = config
            .profile(&crate::ai::execution_profiles::ExecutionProfileId::default_profile())
            .unwrap();
        assert_eq!(
            default.base_model.clone().map(|id| id.to_string()),
            Some("claude-opus".to_string())
        );

        preferences.read(&app, |preferences, ctx| {
            assert_eq!(
                preferences
                    .get_active_base_model(ctx, Some(surface_id))
                    .id
                    .as_str(),
                "claude-opus"
            );
        });
    })
}
