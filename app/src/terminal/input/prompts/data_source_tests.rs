use std::sync::Arc;

use chrono::Utc;
use cloud_object_client::MockObjectClient;
use cloud_object_models::Workflow;
use itertools::Itertools;
use settings::manager::SettingsManager;
use warpui::{App, ModelHandle, SingletonEntity};

use super::*;
use crate::auth::AuthStateProvider;
use crate::cloud_object::model::view::CloudViewModel;
use crate::cloud_object::{
    CloudWorkflowModel, Owner, Revision, ServerMetadata, ServerPermissions, ServerWorkflow, Space,
    WorkflowId,
};
use crate::network::NetworkStatus;
use crate::search::data_source::Query;
use crate::server::cloud_objects::update_manager::UpdateManager;
use crate::server::ids::ServerId;
use crate::server::server_api::ServerApiProvider;
use crate::server::server_api::team::MockTeamClient;
use crate::server::server_api::workspace::MockWorkspaceClient;
use crate::server::sync_queue::SyncQueue;
use crate::settings::AISettings;
use crate::system::SystemStats;
use crate::workspaces::team_tester::TeamTesterStatus;
use crate::workspaces::user_profiles::UserProfiles;
use crate::workspaces::workspace::Workspace;

const TEAM_PROMPT_ID: i64 = 1;
const OTHER_TEAM_PROMPT_ID: i64 = 2;
const PERSONAL_PROMPT_ID: i64 = 3;

fn mock_server_prompt(id: WorkflowId, owner: Owner, name: &str) -> ServerWorkflow {
    ServerWorkflow::new(
        SyncId::ServerId(id.into()),
        CloudWorkflowModel::new(Workflow::AgentMode {
            name: name.to_owned(),
            query: format!("do {name}"),
            description: None,
            arguments: Vec::new(),
        }),
        ServerMetadata {
            uid: ServerId::default(),
            revision: Revision::now(),
            metadata_last_updated_ts: Utc::now().into(),
            trashed_ts: None,
            folder_id: None,
            is_welcome_object: false,
            creator_uid: None,
            last_editor_uid: None,
            current_editor_uid: None,
        },
        ServerPermissions {
            space: owner,
            guests: Vec::new(),
            anyone_link_sharing: None,
            permissions_last_updated_ts: Utc::now().into(),
        },
    )
}

fn team_uid_for_test(uid: i64) -> ServerId {
    ServerId::from(uid)
}

fn initialize_app(app: &mut App, workspaces: Vec<Workspace>) {
    app.add_singleton_model(|_| NetworkStatus::new());
    app.add_singleton_model(|_| SystemStats::new());
    let mock_team_client = Arc::new(MockTeamClient::new());
    let mock_workspace_client = Arc::new(MockWorkspaceClient::new());
    app.add_singleton_model(|ctx| {
        UserWorkspaces::mock(
            mock_team_client.clone(),
            mock_workspace_client.clone(),
            workspaces,
            ctx,
        )
    });
    app.add_singleton_model(TeamTesterStatus::new);
    app.add_singleton_model(SyncQueue::mock);
    app.add_singleton_model(CloudModel::mock);
    app.add_singleton_model(|ctx| UpdateManager::new(None, Arc::new(MockObjectClient::new()), ctx));
    app.add_singleton_model(|_| UserProfiles::new(Vec::new()));
    app.add_singleton_model(CloudViewModel::new);
    app.add_singleton_model(|_| ServerApiProvider::new_for_test());
    app.add_singleton_model(|_| SettingsManager::default());
    app.add_singleton_model(|_| AuthStateProvider::new_for_test());
    app.update(crate::settings::init_and_register_user_preferences);
    app.update(AISettings::register_and_subscribe_to_events);
}

/// Seeds one prompt in each of two team spaces and one personal prompt. Every name starts
/// with "a", so only the space filter can narrow a prefix search.
fn seed_prompts(app: &mut App, some_team: ServerId, other_team: ServerId) {
    CloudModel::handle(app).update(app, |model, ctx| {
        model.upsert_from_server_workflow(
            mock_server_prompt(
                TEAM_PROMPT_ID.into(),
                Owner::Team { team_uid: some_team },
                "align the release notes",
            ),
            ctx,
        );
        model.upsert_from_server_workflow(
            mock_server_prompt(
                OTHER_TEAM_PROMPT_ID.into(),
                Owner::Team { team_uid: other_team },
                "audit the other team's billing",
            ),
            ctx,
        );
        model.upsert_from_server_workflow(
            mock_server_prompt(
                PERSONAL_PROMPT_ID.into(),
                Owner::mock_current_user(),
                "annotate my scratch notes",
            ),
            ctx,
        );
    });
}

fn prompt_uid(id: i64) -> String {
    SyncId::ServerId(WorkflowId::from(id).into()).uid()
}

fn prompt_ids_for_query(
    data_source: &ModelHandle<PromptsMenuDataSource>,
    query: &str,
    app: &App,
) -> Vec<String> {
    app.read(|app| {
        data_source
            .as_ref(app)
            .run_query(&Query::from(query), app)
            .expect("prompts menu query should succeed")
            .iter()
            .map(|result| result.accept_result().id.uid())
            .sorted()
            .collect()
    })
}

/// The `#` menu's empty-query path reads the cloud model directly rather than going through the
/// Warp Drive data source, so it applies its own space filter.
#[test]
fn test_prompts_menu_empty_query_only_returns_personal_prompts() {
    App::test((), |mut app| async move {
        initialize_app(&mut app, vec![]);
        seed_prompts(
            &mut app,
            team_uid_for_test(123),
            team_uid_for_test(456),
        );

        let data_source = app.add_model(|_| PromptsMenuDataSource::new());

        assert_eq!(
            prompt_ids_for_query(&data_source, "", &app),
            vec![prompt_uid(PERSONAL_PROMPT_ID)]
        );
    })
}

/// The single-character path takes a separate prefix match that also reads the cloud model.
/// Every seeded name starts with "a", so only the space filter can narrow the result.
#[test]
fn test_prompts_menu_single_character_query_only_returns_personal_prompts() {
    App::test((), |mut app| async move {
        initialize_app(&mut app, vec![]);
        seed_prompts(
            &mut app,
            team_uid_for_test(123),
            team_uid_for_test(456),
        );

        let data_source = app.add_model(|_| PromptsMenuDataSource::new());

        assert_eq!(
            prompt_ids_for_query(&data_source, "a", &app),
            vec![prompt_uid(PERSONAL_PROMPT_ID)]
        );
    })
}

/// The normal search path delegates to the space-filtered Warp Drive data source.
#[test]
fn test_prompts_menu_search_query_only_returns_personal_prompts() {
    App::test((), |mut app| async move {
        initialize_app(&mut app, vec![]);
        CloudModel::handle(&app).update(&mut app, |model, ctx| {
            model.upsert_from_server_workflow(
                mock_server_prompt(
                    TEAM_PROMPT_ID.into(),
                    Owner::Team { team_uid: ServerId::from(123) },
                    "deployment runbook",
                ),
                ctx,
            );
            model.upsert_from_server_workflow(
                mock_server_prompt(
                    PERSONAL_PROMPT_ID.into(),
                    Owner::mock_current_user(),
                    "deployment scratchpad",
                ),
                ctx,
            );
        });

        let data_source = app.add_model(|_| PromptsMenuDataSource::new());

        assert_eq!(
            prompt_ids_for_query(&data_source, "deployment", &app),
            vec![prompt_uid(PERSONAL_PROMPT_ID)]
        );
    })
}

/// A teamless user still sees their personal prompts.
#[test]
fn test_prompts_menu_teamless_user_returns_personal_prompts() {
    App::test((), |mut app| async move {
        initialize_app(&mut app, vec![]);
        seed_prompts(
            &mut app,
            team_uid_for_test(123),
            team_uid_for_test(456),
        );

        let data_source = app.add_model(|_| PromptsMenuDataSource::new());

        app.read(|app| {
            assert_eq!(
                UserWorkspaces::as_ref(app).spaces(app),
                vec![Space::Personal]
            );
        });
        assert_eq!(
            prompt_ids_for_query(&data_source, "", &app),
            vec![prompt_uid(PERSONAL_PROMPT_ID)]
        );
    })
}
