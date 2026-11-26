use super::*;

fn endpoint(
    url: &str,
    api_key: &str,
    schema: CustomEndpointSchema,
    models: Vec<(&str, &str)>,
) -> CustomEndpoint {
    CustomEndpoint {
        name: "gateway".to_owned(),
        url: url.to_owned(),
        api_key: api_key.to_owned(),
        schema,
        models: models
            .into_iter()
            .map(|(slug, config_key)| CustomEndpointModel {
                name: slug.to_owned(),
                alias: None,
                config_key: config_key.to_owned(),
            })
            .collect(),
    }
}

#[test]
fn config_key_selects_the_endpoint_url_key_and_slug() {
    let endpoints = [endpoint(
        "https://ark.example.com/api/v3",
        "sk-gateway",
        CustomEndpointSchema::OpenaiChatCompletions,
        vec![("glm-4.7", "cfg-1"), ("deepseek-v4", "cfg-2")],
    )];

    let provider =
        resolve_custom_endpoint_for_config_key(&endpoints, "cfg-2").expect("config key resolves");

    assert_eq!(provider.kind, DirectProviderKind::OpenAiCompatible);
    assert_eq!(provider.base_url, "https://ark.example.com/api/v3");
    assert_eq!(provider.api_key, "sk-gateway");
    assert_eq!(provider.model_id, "deepseek-v4");
}

#[test]
fn unknown_config_key_does_not_resolve() {
    let endpoints = [endpoint(
        "https://ark.example.com",
        "sk-gateway",
        CustomEndpointSchema::OpenaiChatCompletions,
        vec![("glm-4.7", "cfg-1")],
    )];

    assert!(resolve_custom_endpoint_for_config_key(&endpoints, "cfg-other").is_none());
}

#[test]
fn any_endpoint_skips_those_without_a_key_url_or_model() {
    let endpoints = [
        endpoint(
            "https://no-key.example.com",
            "   ",
            CustomEndpointSchema::OpenaiChatCompletions,
            vec![("glm-4.7", "cfg-1")],
        ),
        endpoint(
            "   ",
            "sk",
            CustomEndpointSchema::OpenaiChatCompletions,
            vec![],
        ),
        endpoint(
            "https://no-models.example.com",
            "sk",
            CustomEndpointSchema::OpenaiChatCompletions,
            vec![("   ", "cfg-2")],
        ),
        endpoint(
            "https://usable.example.com/",
            "sk-usable",
            CustomEndpointSchema::AnthropicMessages,
            vec![("claude-sonnet-4-6", "cfg-3")],
        ),
    ];

    let provider = resolve_any_custom_endpoint(&endpoints).expect("a usable endpoint exists");

    assert_eq!(provider.kind, DirectProviderKind::Anthropic);
    assert_eq!(provider.base_url, "https://usable.example.com");
    assert_eq!(provider.model_id, "claude-sonnet-4-6");
}

#[test]
fn responses_schema_has_no_client() {
    let endpoints = [endpoint(
        "https://responses.example.com",
        "sk",
        CustomEndpointSchema::OpenaiResponses,
        vec![("gpt-5", "cfg-1")],
    )];

    assert!(resolve_any_custom_endpoint(&endpoints).is_none());
    assert!(resolve_custom_endpoint_for_config_key(&endpoints, "cfg-1").is_none());
}

#[test]
fn no_endpoints_never_resolves() {
    assert!(resolve_any_custom_endpoint(&[]).is_none());
    assert!(resolve_custom_endpoint_for_config_key(&[], "cfg-1").is_none());
}
