use std::collections::HashMap;

use persistence::model::PRIMARY_AGENT_CATEGORY;
use warp_multi_agent_api as api;

fn charged_usage_metadata()
-> warp_multi_agent_api::response_event::stream_finished::ConversationUsageMetadata {
    use warp_multi_agent_api::response_event::stream_finished;

    stream_finished::ConversationUsageMetadata {
        credits_spent: 4.5,
        total_charges: Some(api::RequestCharges {
            usage_by_category: HashMap::from([(
                PRIMARY_AGENT_CATEGORY.to_string(),
                api::ChargedUsage {
                    direct_api_inference_usage: HashMap::from([(
                        "gpt-5.5".to_string(),
                        api::InferenceUsage {
                            token_count: Some(api::TokenCount {
                                input: 1000,
                                ..Default::default()
                            }),
                            token_cost: Some(api::TokenCost {
                                input_cost_in_cents: 45.0,
                                input_cost_in_credits: 4.5,
                                ..Default::default()
                            }),
                            ..Default::default()
                        },
                    )]),
                    ..Default::default()
                },
            )]),
        }),
        ..Default::default()
    }
}
