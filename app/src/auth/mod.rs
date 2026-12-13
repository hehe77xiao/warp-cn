pub mod auth_manager;
mod auth_override_warning_body;
pub mod auth_override_warning_modal;
mod auth_view_body;
pub mod auth_view_modal;
mod auth_view_shared_helpers;
mod login_error_modal;
mod login_failure_notification;
pub mod login_slide;
pub mod needs_sso_link_view;
pub mod paste_auth_token_modal;
mod user_properties;
pub use warp_server_auth::{auth_state, credentials, user, user_uid};
#[cfg(target_family = "wasm")]
pub mod web_handoff;

use ::settings::Setting;
use ai::index::full_source_code_embedding::manager::CodebaseIndexManager;
pub use auth_manager::AuthManager;
pub use auth_state::AuthStateProvider;
use itertools::Itertools;
pub use login_failure_notification::LoginFailureReason;
#[cfg(feature = "tui")]
use url::Url;
pub use user_uid::UserUid;
#[cfg(feature = "tui")]
use warp_core::channel::ChannelState;
use warp_core::features::FeatureFlag;
use warp_core::user_preferences::GetUserPreferences as _;
use warp_errors::report_error;
use warpui::{AppContext, SingletonEntity};

use crate::ai::agent_conversations_model::AgentConversationsModel;
use crate::ai::blocklist::BlocklistAIHistoryModel;
use crate::ai::blocklist::agent_view::orchestration_pill_bar_model::OrchestrationPillBarModel;
use crate::ai::chatgpt_subscription::ChatGPTSubscriptionModel;
use crate::ai::execution_profiles::profiles::AIExecutionProfilesModel;
use crate::ai::llms::LLMPreferences;
#[cfg(not(target_family = "wasm"))]
use crate::ai::mcp::TemplatableMCPServerManager;
use crate::ai::request_usage_model::AIRequestUsageModel;
use crate::ai_assistant::requests::REQUEST_LIMIT_INFO_CACHE_KEY;
use crate::cloud_object::model::persistence::CloudModel;
use crate::root_view::RootView;
use crate::server::cloud_objects::update_manager::UpdateManager;
use crate::server::sync_queue::SyncQueue;
use crate::server::telemetry::TelemetryEvent;
use crate::settings::{
    AISettings, CRASH_REPORTING_ENABLED_DEFAULTS_KEY, PrivacySettings,
    TELEMETRY_ENABLED_DEFAULTS_KEY,
};
use crate::workspaces::update_manager::WorkspaceUpdateManager;
use crate::{GlobalResourceHandlesProvider, persistence, send_telemetry_sync_from_app_ctx};

pub fn init(app: &mut AppContext) {
    auth_view_modal::init(app);
    auth_view_body::init(app);
    auth_override_warning_body::init(app);
    login_slide::init(app);
    paste_auth_token_modal::init(app);
}

/// Returns the configured Warp web logout URL.
///
/// Keep this derived from the channel's server root so local and non-production
/// builds log out of the same web session they use for authentication.
#[cfg(feature = "tui")]
pub fn web_logout_url() -> String {
    format!(
        "{}/logout",
        ChannelState::server_root_url().trim_end_matches('/')
    )
}

/// Returns the configured Warp web logout URL with a validated browser continuation.
///
/// TUI logout only continues to the same Warp web origin's device page. This
/// keeps the logout endpoint from becoming an open redirect if an unexpected
/// device-authorization response reaches the client.
#[cfg(feature = "tui")]
pub fn web_logout_url_with_continue(continue_url: &str) -> Option<String> {
    let mut logout_url =
        Url::parse(&web_logout_url()).expect("configured Warp web logout URL must be valid");
    let continue_url = Url::parse(continue_url).ok()?;
    let has_required_query = continue_url
        .query_pairs()
        .any(|(key, value)| key == "user_code" && !value.is_empty())
        && continue_url
            .query_pairs()
            .any(|(key, value)| key == "source" && value == "warp-agent-cli");
    if continue_url.origin() != logout_url.origin()
        || continue_url.path() != "/device"
        || !continue_url.username().is_empty()
        || continue_url.password().is_some()
        || continue_url.fragment().is_some()
        || !has_required_query
    {
        return None;
    }
    logout_url
        .query_pairs_mut()
        .append_pair("continue", continue_url.as_str());
    Some(logout_url.into())
}

// Log out the user, clears workspace state, stops running processes, and deletes database.
pub fn log_out(app: &mut AppContext) {
    send_telemetry_sync_from_app_ctx!(TelemetryEvent::LogOut, app);

    CodebaseIndexManager::handle(app).update(app, |index_manager, ctx| {
        index_manager.reset_codebase_indexing(ctx);
    });

    let global_resource_handles = GlobalResourceHandlesProvider::as_ref(app).get();

    // As part of Logout v0, we remove sqlite3 so sessions and cloud objects don't persist between accounts.
    // TODO: Implement per-user scoping of sqlite3.
    persistence::remove(&global_resource_handles.model_event_sender);

    AuthManager::handle(app).update(app, |auth_manager, ctx| {
        auth_manager.log_out(ctx);
    });
    // Detach built-in Warp-hosted MCP servers; they authenticate with the
    // credentials that were just cleared.
    #[cfg(not(target_family = "wasm"))]
    TemplatableMCPServerManager::handle(app).update(app, |manager, ctx| {
        manager.sync_builtin_servers(false, ctx);
    });
    AIRequestUsageModel::handle(app).update(app, |usage_model, ctx| {
        usage_model.reset_server_availability(ctx);
    });
    if FeatureFlag::ChatGPTSubscription.is_enabled() {
        ChatGPTSubscriptionModel::handle(app).update(app, |model, ctx| model.reset(ctx));
    }
    BlocklistAIHistoryModel::handle(app).update(app, |history_model, _| {
        history_model.reset();
    });
    OrchestrationPillBarModel::handle(app).update(app, |pill_bar_model, _| {
        pill_bar_model.reset();
    });
    AgentConversationsModel::handle(app).update(app, |agent_conversations_model, _| {
        agent_conversations_model.reset();
    });
    CloudModel::handle(app).update(app, |cloud_model, _| {
        cloud_model.reset();
    });
    // Clear the sync queue so that we don't try to sync the old user's objects to the new user.
    SyncQueue::handle(app).update(app, |sync_queue, _| {
        sync_queue.clear();
    });

    // Stop the cloud object and workspace metadata polling loops that were started on login.
    UpdateManager::handle(app).update(app, |manager, _| {
        manager.stop_polling_for_updated_objects();
    });
    WorkspaceUpdateManager::handle(app).update(app, |manager, _| {
        manager.stop_polling_for_workspace_metadata_updates();
    });
    remove_cloud_persisted_settings(app);

    let settings_profiles_are_explicit = AISettings::as_ref(app)
        .execution_profiles
        .is_value_explicitly_set();
    AIExecutionProfilesModel::handle(app).update(app, |profiles, _| {
        profiles.reset(settings_profiles_are_explicit);
    });
    LLMPreferences::handle(app).update(app, |preferences, _| {
        preferences.reset_session_overrides();
    });

    // Dispatch the GUI root-view action on every open GUI window so its state can be updated
    // correctly. Other front-ends, such as the TUI, manage their logout transition separately.
    let window_ids = app.window_ids().collect_vec();
    for window_id in window_ids {
        if let Some(root_views) = app.views_of_type::<RootView>(window_id) {
            let Some(root_view) = root_views.first() else {
                continue;
            };
            app.dispatch_action(
                window_id,
                &[root_view.id()],
                "root_view:log_out",
                &(),
                log::Level::Info,
            );
        }
    }

    #[cfg(target_family = "wasm")]
    crate::platform::wasm::emit_event(crate::platform::wasm::WarpEvent::LoggedOut);
}

// Remove the cloud persisted settings from user defaults.
// When a user signs out, we remove cloud persisted settings of their account.
// This is so they do not experience the old settings when they log in with a different account.
// Partial deletion of user defaults is a stopgap for Logout v0. The correct solution is:
fn remove_cloud_persisted_settings(app: &mut AppContext) {
    if let Err(e) = app
        .private_user_preferences()
        .remove_value(TELEMETRY_ENABLED_DEFAULTS_KEY)
    {
        report_error!(
            anyhow::Error::new(e)
                .context("Failed to remove Telemetry Enabled Defaults Key from user defaults")
        );
    }

    if let Err(e) = app
        .private_user_preferences()
        .remove_value(CRASH_REPORTING_ENABLED_DEFAULTS_KEY)
    {
        report_error!(
            anyhow::Error::new(e).context(
                "Failed to remove Crash Reporting Enabled Defaults Key from user defaults"
            )
        );
    }

    if let Err(e) = app
        .private_user_preferences()
        .remove_value(REQUEST_LIMIT_INFO_CACHE_KEY)
    {
        report_error!(
            anyhow::Error::new(e)
                .context("Failed to remove Request Limit Defaults Key from user defaults")
        );
    }

    // Reset the Privacy Settings in the login screen to default values.
    PrivacySettings::handle(app).update(app, |privacy_settings, _| {
        privacy_settings.refresh_to_default();
    });
}

#[cfg(all(test, feature = "tui"))]
#[path = "mod_tests.rs"]
mod tests;
