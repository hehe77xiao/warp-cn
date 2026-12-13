use std::sync::Arc;

use chrono::Utc;
use cloud_object_client::MockObjectClient;
use cloud_object_models::{CloudAIFact, CloudFolderModel};
use lazy_static::lazy_static;
use warp_server_client::ids::FolderId;
use warpui::{App, ModelHandle};

use super::*;
use crate::ai::facts::{AIFact, AIMemory, CloudAIFactModel};
use crate::auth::auth_manager::AuthManager;
use crate::auth::user::TEST_USER_UID;
use crate::auth::{AuthStateProvider, UserUid};
use crate::cloud_object::model::actions::ObjectActions;
use crate::cloud_object::model::view::{
    CloudViewModel, EDITOR_TIMEOUT_DURATION_MINUTES, EditorState,
};
use crate::cloud_object::{
    CloudObjectMetadata, CloudObjectPermissions, CloudObjectStatuses, CloudObjectSyncStatus,
    CloudWorkflowModel, NumInFlightRequests, ObjectIdType, Owner, ServerMetadata,
    ServerPermissions,
};
use crate::features::FeatureFlag;
use crate::notebooks::{CloudNotebookModel, NotebookId};
use crate::server::ids::{ServerId, ServerIdAndType};
use crate::server::server_api::ServerApiProvider;
use crate::server::server_api::object::ObjectClient;
use crate::server::server_api::workspace::MockWorkspaceClient;
use crate::server::sync_queue::SyncQueue;
use crate::server::telemetry::context_provider::AppTelemetryContextProvider;
use crate::system::SystemStats;
use crate::workspaces::user_profiles::UserProfiles;
use crate::workspaces::user_workspaces::UserWorkspaces;
use crate::workspaces::workspace::{Workspace, WorkspaceUid};
use crate::{NetworkStatus, UpdateManager};

fn create_cloud_model(
    app: &mut App,
    objects: Vec<Box<dyn CloudObject>>,
) -> ModelHandle<CloudModel> {
    // Make sure to register the CloudModel singleton - some CloudObject methods
    // find it and other dependencies via the AppContext.
    app.add_singleton_model(|_ctx| CloudModel::new(None, objects, None))
}

lazy_static! {
    static ref TEST_WORKSPACE: Workspace = {
        Workspace::from_local_cache(
            WorkspaceUid::from(ServerId::from(1)),
            "Test Workspace".to_string(),
            None,
        )
    };
}

fn initialize_app(
    app: &mut App,
    cached_objects: Vec<Box<dyn CloudObject>>,
    cloud_object_server_api_mock: Arc<impl ObjectClient>,
) {
    let workspace_client_mock = Arc::new(MockWorkspaceClient::new());

    // Add the necessary singleton models to the App
    app.add_singleton_model(|_| NetworkStatus::new());
    app.add_singleton_model(|_| SystemStats::new());
    app.add_singleton_model(|_| ServerApiProvider::new_for_test());
    app.add_singleton_model(|_| AuthStateProvider::new_for_test());
    app.add_singleton_model(AppTelemetryContextProvider::new_context_provider);
    app.add_singleton_model(AuthManager::new_for_test);
    app.add_singleton_model(|ctx| {
        UserWorkspaces::mock(
            workspace_client_mock.clone(),
            vec![TEST_WORKSPACE.clone()],
            ctx,
        )
    });
    app.add_singleton_model(SyncQueue::mock);
    app.add_singleton_model(|_ctx| CloudModel::new(None, cached_objects, None));
    app.add_singleton_model(|_| UpdateManager::new(None, cloud_object_server_api_mock));
    app.add_singleton_model(|_| UserProfiles::new(Vec::new()));
    app.add_singleton_model(CloudViewModel::new);
    app.add_singleton_model(|_| ObjectActions::new(Vec::new()));
}

fn mock_server_metadata() -> ServerMetadata {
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
    }
}

fn mock_server_permissions(owner: Owner) -> ServerPermissions {
    ServerPermissions {
        space: owner,
        guests: Vec::new(),
        permissions_last_updated_ts: Utc::now().into(),
        anyone_link_sharing: None,
    }
}

fn mock_permissions() -> CloudObjectPermissions {
    CloudObjectPermissions {
        owner: Owner::mock_current_user(),
        guests: Vec::new(),
        permissions_last_updated_ts: None,
        anyone_with_link: None,
    }
}

fn mock_server_workflows(
    start_id: i64,
    owner: Owner,
    number_of_workflows: i64,
) -> Vec<ServerWorkflow> {
    (0..number_of_workflows)
        .map(|idx| {
            ServerWorkflow::new(
                SyncId::ServerId((start_id + idx).into()),
                CloudWorkflowModel::new(Workflow::new(
                    format!("w{}", start_id + idx),
                    format!("c{}", start_id + idx),
                )),
                mock_server_metadata(),
                mock_server_permissions(owner),
            )
        })
        .collect()
}

fn mock_server_notebooks() -> Vec<ServerNotebook> {
    let owner = Owner::mock_current_user();
    vec![
        ServerNotebook::new(
            SyncId::ServerId(1.into()),
            CloudNotebookModel {
                title: "t1".to_string(),
                data: "d1".to_string(),
                ai_document_id: None,
                conversation_id: None,
            },
            mock_server_metadata(),
            mock_server_permissions(owner),
        ),
        ServerNotebook::new(
            SyncId::ServerId(2.into()),
            CloudNotebookModel {
                title: "t2".to_string(),
                data: "d2".to_string(),
                ai_document_id: None,
                conversation_id: None,
            },
            mock_server_metadata(),
            mock_server_permissions(owner),
        ),
        ServerNotebook::new(
            SyncId::ServerId(3.into()),
            CloudNotebookModel {
                title: "t3".to_string(),
                data: "d3".to_string(),
                ai_document_id: None,
                conversation_id: None,
            },
            mock_server_metadata(),
            mock_server_permissions(owner),
        ),
        ServerNotebook::new(
            SyncId::ServerId(4.into()),
            CloudNotebookModel {
                title: "t4".to_string(),
                data: "d4".to_string(),
                ai_document_id: None,
                conversation_id: None,
            },
            mock_server_metadata(),
            mock_server_permissions(owner),
        ),
    ]
}

fn mock_cloud_folder(id: SyncId, name: String, folder_id: Option<SyncId>) -> CloudFolder {
    CloudFolder::new(
        id,
        CloudFolderModel {
            name,
            is_open: true,
            is_warp_pack: false,
        },
        CloudObjectMetadata {
            pending_changes_statuses: CloudObjectStatuses {
                content_sync_status: CloudObjectSyncStatus::NoLocalChanges,
                has_pending_metadata_change: false,
                has_pending_permissions_change: false,
                pending_untrash: false,
                pending_delete: false,
            },
            folder_id,
            revision: Default::default(),
            metadata_last_updated_ts: Default::default(),
            current_editor_uid: Default::default(),
            trashed_ts: Default::default(),
            is_welcome_object: false,
            creator_uid: None,
            last_editor_uid: None,
            last_task_run_ts: None,
        },
        mock_permissions(),
    )
}

fn mock_cloud_notebook(id: SyncId, title: String, folder_id: Option<SyncId>) -> CloudNotebook {
    CloudNotebook::new(
        id,
        CloudNotebookModel {
            title,
            data: "test".into(),
            ai_document_id: None,
            conversation_id: None,
        },
        CloudObjectMetadata {
            pending_changes_statuses: CloudObjectStatuses {
                content_sync_status: CloudObjectSyncStatus::NoLocalChanges,
                has_pending_metadata_change: false,
                has_pending_permissions_change: false,
                pending_untrash: false,
                pending_delete: false,
            },
            folder_id,
            revision: Default::default(),
            metadata_last_updated_ts: Default::default(),
            current_editor_uid: Default::default(),
            trashed_ts: Default::default(),
            is_welcome_object: false,
            creator_uid: None,
            last_editor_uid: None,
            last_task_run_ts: None,
        },
        mock_permissions(),
    )
}

fn mock_trashed_cloud_folder(id: SyncId, name: String, folder_id: Option<SyncId>) -> CloudFolder {
    let mut folder = mock_cloud_folder(id, name, folder_id);
    folder.metadata.trashed_ts = Some(ServerTimestamp::from_unix_timestamp_micros(10).unwrap());
    folder
}

#[test]
fn test_update_with_deleted_objects() {
    let workflows = mock_server_workflows(
        5,
        Owner::User {
            user_uid: UserUid::new("other_user"),
        },
        3,
    );
    let notebooks = mock_server_notebooks();

    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(
            &mut app,
            workflows
                .iter()
                .map(|workflow| CloudWorkflow::new_from_server(workflow.clone()))
                .map(|o| Box::new(o) as Box<dyn CloudObject>)
                .collect(),
        );
        cloud_model.update(&mut app, |model, ctx| {
            for notebook in notebooks.clone() {
                model.upsert_from_server_notebook(notebook, ctx);
            }
        });

        // Validate there's some notebooks and workflows in memory
        cloud_model.read(&app, |cloud_model, _| {
            assert_eq!(
                3,
                cloud_model.get_all_active_and_inactive_workflows().count()
            );
            assert_eq!(
                4,
                cloud_model.get_all_active_and_inactive_notebooks().count()
            );
            assert_eq!(7, cloud_model.as_cloud_objects().count());
        });

        // Apply the "update from server"
        cloud_model.update(&mut app, |cloud_model, ctx| {
            // Set 3rd notebook to have pending changes. This should keep it in memory,
            // even though it's not returned from the server.
            let notebook_id: SyncId = SyncId::ServerId(3.into());
            if let Some(object) = cloud_model.get_notebook_mut(&notebook_id) {
                object.set_pending_content_changes_status(CloudObjectSyncStatus::InFlight(
                    NumInFlightRequests(1),
                ));
            }
            cloud_model.update_objects(notebooks.into_iter().take(2), ctx);
            cloud_model.update_objects(workflows.into_iter().take(2), ctx);
        });

        cloud_model.read(&app, |cloud_model, _| {
            // expected: 3rd workflow was removed on the server, and so we don't want it in
            // memory
            assert_eq!(
                2,
                cloud_model.get_all_active_and_inactive_workflows().count()
            );
            // expected: 3rd notebook has local changes, so we want to keep it, but 4th
            // doesn't and also wasn't returned from the server, so we want to remove it.
            assert_eq!(
                3,
                cloud_model.get_all_active_and_inactive_notebooks().count()
            );
            assert_eq!(5, cloud_model.as_cloud_objects().count());
        });
    })
}

#[test]
fn test_update_object_server_id_for_notebook() {
    let client_id = ClientId::new();
    let server_id: NotebookId = 1.into();
    let notebooks: Vec<Box<dyn CloudObject>> = vec![Box::new(CloudNotebook::new(
        SyncId::ClientId(client_id),
        CloudNotebookModel {
            title: "t1".to_string(),
            data: "d1".to_string(),
            ai_document_id: None,
            conversation_id: None,
        },
        CloudObjectMetadata {
            pending_changes_statuses: CloudObjectStatuses {
                content_sync_status: CloudObjectSyncStatus::NoLocalChanges,
                has_pending_metadata_change: false,
                has_pending_permissions_change: false,
                pending_untrash: false,
                pending_delete: false,
            },
            folder_id: Default::default(),
            revision: Default::default(),
            metadata_last_updated_ts: Default::default(),
            current_editor_uid: Default::default(),
            trashed_ts: Default::default(),
            is_welcome_object: false,
            creator_uid: None,
            last_editor_uid: None,
            last_task_run_ts: None,
        },
        mock_permissions(),
    ))];

    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, notebooks);
        cloud_model.update(&mut app, |model, ctx| {
            model.update_object_after_server_creation(
                client_id,
                ServerCreationInfo {
                    creator_uid: None,
                    permissions: ServerPermissions::mock_personal(),
                    server_id_and_type: ServerIdAndType {
                        id: server_id.to_server_id(),
                        id_type: ObjectIdType::Notebook,
                    },
                },
                ctx,
            )
        });

        cloud_model.read(&app, |model, _| {
            let notebook = model
                .get_notebook(&SyncId::ServerId(server_id.into()))
                .unwrap();
            assert_eq!(notebook.id, SyncId::ServerId(server_id.into()));
        });
    })
}

#[test]
fn test_create_json_object() {
    let client_id = ClientId::default();
    let id = SyncId::ClientId(client_id);
    let json_object: Box<dyn CloudObject> = Box::new(CloudAIFact::new(
        id,
        CloudAIFactModel::new(AIFact::Memory(AIMemory {
            name: Some("test_storage_key".to_owned()),
            content: "{\"test_key\": \"test_value\"}".to_owned(),
            is_autogenerated: false,
            suggested_logging_id: None,
        })),
        CloudObjectMetadata {
            pending_changes_statuses: CloudObjectStatuses {
                content_sync_status: CloudObjectSyncStatus::NoLocalChanges,
                has_pending_metadata_change: false,
                has_pending_permissions_change: false,
                pending_untrash: false,
                pending_delete: false,
            },
            folder_id: Default::default(),
            revision: Default::default(),
            metadata_last_updated_ts: Default::default(),
            current_editor_uid: Default::default(),
            trashed_ts: Default::default(),
            is_welcome_object: false,
            creator_uid: None,
            last_editor_uid: None,
            last_task_run_ts: None,
        },
        mock_permissions(),
    ));

    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, vec![json_object]);
        cloud_model.read(&app, |model, _| {
            let json_object: &CloudAIFact =
                model.get_object_of_type(&id).expect("model should exist");
            let AIFact::Memory(memory) = json_object.model().json_model() else {
                panic!("expected an AI fact object")
            };
            assert_eq!(memory.name, Some("test_storage_key".to_owned()));
        });
    })
}

#[test]
fn test_update_object_server_id_for_workflow() {
    let client_id = ClientId::new();
    let server_id: ServerId = 1.into();
    let workflows: Vec<Box<dyn CloudObject>> = vec![Box::new(CloudWorkflow::new(
        SyncId::ServerId(1.into()),
        CloudWorkflowModel::new(Workflow::new("w1", "c1")),
        CloudObjectMetadata {
            pending_changes_statuses: CloudObjectStatuses {
                content_sync_status: CloudObjectSyncStatus::NoLocalChanges,
                has_pending_metadata_change: false,
                has_pending_permissions_change: false,
                pending_untrash: false,
                pending_delete: false,
            },
            folder_id: Default::default(),
            revision: Default::default(),
            metadata_last_updated_ts: Default::default(),
            current_editor_uid: Default::default(),
            trashed_ts: Default::default(),
            is_welcome_object: false,
            creator_uid: None,
            last_editor_uid: None,
            last_task_run_ts: None,
        },
        mock_permissions(),
    ))];
    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, workflows);
        cloud_model.update(&mut app, |model, ctx| {
            model.update_object_after_server_creation(
                client_id,
                ServerCreationInfo {
                    creator_uid: None,
                    permissions: ServerPermissions::mock_personal(),
                    server_id_and_type: ServerIdAndType {
                        id: server_id,
                        id_type: ObjectIdType::Workflow,
                    },
                },
                ctx,
            )
        });

        cloud_model.read(&app, |model, _| {
            let workflow = model.get_workflow(&SyncId::ServerId(server_id)).unwrap();
            assert_eq!(workflow.id, SyncId::ServerId(server_id));
        });
    })
}

#[test]
fn test_update_object_server_id_for_folder() {
    let client_id = ClientId::new();
    let server_id: FolderId = 1.into();
    let folders: Vec<Box<dyn CloudObject>> = vec![Box::new(CloudFolder::new(
        SyncId::ServerId(1.into()),
        CloudFolderModel::new("test", false),
        CloudObjectMetadata {
            pending_changes_statuses: CloudObjectStatuses {
                content_sync_status: CloudObjectSyncStatus::NoLocalChanges,
                has_pending_metadata_change: false,
                has_pending_permissions_change: false,
                pending_untrash: false,
                pending_delete: false,
            },
            folder_id: Default::default(),
            revision: Default::default(),
            metadata_last_updated_ts: Default::default(),
            current_editor_uid: Default::default(),
            trashed_ts: Default::default(),
            is_welcome_object: false,
            creator_uid: None,
            last_editor_uid: None,
            last_task_run_ts: None,
        },
        mock_permissions(),
    ))];
    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, folders);
        cloud_model.update(&mut app, |model, ctx| {
            model.update_object_after_server_creation(
                client_id,
                ServerCreationInfo {
                    creator_uid: None,
                    permissions: ServerPermissions::mock_personal(),
                    server_id_and_type: ServerIdAndType {
                        id: server_id.to_server_id(),
                        id_type: ObjectIdType::Folder,
                    },
                },
                ctx,
            )
        });

        cloud_model.read(&app, |model, _| {
            let folder = model
                .get_folder_by_uid(&SyncId::ServerId(server_id.into()).uid())
                .unwrap();
            assert_eq!(folder.id, SyncId::ServerId(server_id.into()));
        });
    })
}

fn base_mock_cloud_object_server_api() -> MockObjectClient {
    MockObjectClient::new()
}

#[test]
fn test_object_editor_timeout() {
    App::test((), |mut app| async move {
        // Setup the app and APIs
        let cloud_object_server_api_mock = base_mock_cloud_object_server_api();
        initialize_app(&mut app, Vec::new(), Arc::new(cloud_object_server_api_mock));
        let notebook_id: SyncId = SyncId::ServerId(1.into());
        let cloud_notebook = mock_cloud_notebook(notebook_id, "test1".into(), None);

        CloudModel::handle(&app).update(&mut app, |model, _ctx| {
            // Add a notebook to CloudModel
            model.add_object(notebook_id, cloud_notebook.clone());

            let notebook = model
                .get_notebook_mut(&notebook_id)
                .expect("notebook should exist");

            // Set the editor to be somebody else.
            notebook.metadata.current_editor_uid = Some("ian@warp.dev".to_string());
        });

        let current_editor = CloudViewModel::handle(&app).read(&app, |view_model, ctx| {
            view_model
                .object_current_editor(&notebook_id.uid(), ctx)
                .expect("expect editor to be set")
        });
        // Assert that the current editor is an active other user
        assert_eq!(current_editor.state, EditorState::OtherUserActive);

        CloudModel::handle(&app).update(&mut app, |model, _ctx| {
            let notebook = model
                .get_notebook_mut(&notebook_id)
                .expect("notebook should exist");

            // Set the notebook timesteps to be more than the timeout
            let timeout_timestamp = Utc::now()
                - chrono::Duration::minutes(EDITOR_TIMEOUT_DURATION_MINUTES)
                - chrono::Duration::seconds(1);
            notebook.metadata.revision = Some(Revision::from(timeout_timestamp));
            notebook.metadata.metadata_last_updated_ts = Some(timeout_timestamp.into());
        });

        let current_editor = CloudViewModel::handle(&app).read(&app, |view_model, ctx| {
            view_model
                .object_current_editor(&notebook_id.uid(), ctx)
                .expect("expect editor to be set")
        });
        // Assert that the current editor is an idle other user
        assert_eq!(current_editor.state, EditorState::OtherUserIdle);
    });
}

#[test]
fn test_breadcrumbs() {
    let folder_1_id: SyncId = SyncId::ServerId(1.into());
    let folder_2_id: SyncId = SyncId::ServerId(2.into());
    let folder_3_id: SyncId = SyncId::ServerId(3.into());

    let folders = vec![
        mock_cloud_folder(folder_1_id, "test1".to_string(), None),
        mock_cloud_folder(folder_2_id, "test2".to_string(), Some(folder_1_id)),
        mock_cloud_folder(folder_3_id, "test3".to_string(), Some(folder_2_id)),
    ]
    .into_iter()
    .map(|f| Box::new(f) as Box<dyn CloudObject>)
    .collect::<Vec<_>>();

    App::test((), |mut app| async move {
        let cloud_object_server_api_mock = base_mock_cloud_object_server_api();
        initialize_app(
            &mut app,
            folders.clone(),
            Arc::new(cloud_object_server_api_mock),
        );

        CloudModel::handle(&app).read(&app, |_, ctx| {
            assert_eq!("Personal".to_string(), folders[0].breadcrumbs(ctx));
            assert_eq!("Personal / test1".to_string(), folders[1].breadcrumbs(ctx));
            assert_eq!(
                "Personal / test1 / test2".to_string(),
                folders[2].breadcrumbs(ctx)
            );
        });
    });
}

#[test]
fn test_shared_personal_object() {
    let _guard = FeatureFlag::SharedWithMe.override_enabled(true);
    App::test((), |mut app| async move {
        initialize_app(
            &mut app,
            Vec::new(),
            Arc::new(base_mock_cloud_object_server_api()),
        );

        let other_user = UserUid::new("other_user");
        let shared_notebook_id = SyncId::ServerId(123.into());
        let shared_notebook = CloudNotebook::new(
            shared_notebook_id,
            CloudNotebookModel {
                title: "Shared Notebook".to_string(),
                data: "Hello".to_string(),
                ai_document_id: None,
                conversation_id: None,
            },
            CloudObjectMetadata::new_from_server(mock_server_metadata()),
            CloudObjectPermissions {
                owner: Owner::User {
                    user_uid: other_user,
                },
                guests: Vec::new(),
                permissions_last_updated_ts: None,
                anyone_with_link: None,
            },
        );

        CloudModel::handle(&app).update(&mut app, |cloud_model, ctx| {
            cloud_model.add_object(shared_notebook_id, shared_notebook);

            let space = cloud_model
                .get_notebook(&shared_notebook_id)
                .expect("Notebook is in CloudModel")
                .space(ctx);
            assert_eq!(space, Space::Shared);
        });
    });
}

#[test]
fn test_unshared_personal_object() {
    let _guard = FeatureFlag::SharedWithMe.override_enabled(true);
    App::test((), |mut app| async move {
        initialize_app(
            &mut app,
            Vec::new(),
            Arc::new(base_mock_cloud_object_server_api()),
        );

        let shared_notebook_id = SyncId::ServerId(123.into());
        let shared_notebook = CloudNotebook::new(
            shared_notebook_id,
            CloudNotebookModel {
                title: "Shared Notebook".to_string(),
                data: "Hello".to_string(),
                ai_document_id: None,
                conversation_id: None,
            },
            CloudObjectMetadata::new_from_server(mock_server_metadata()),
            CloudObjectPermissions {
                owner: Owner::User {
                    user_uid: UserUid::new(TEST_USER_UID),
                },
                guests: Vec::new(),
                permissions_last_updated_ts: None,
                anyone_with_link: None,
            },
        );

        CloudModel::handle(&app).update(&mut app, |cloud_model, ctx| {
            cloud_model.add_object(shared_notebook_id, shared_notebook);

            let space = cloud_model
                .get_notebook(&shared_notebook_id)
                .expect("Notebook is in CloudModel")
                .space(ctx);
            assert_eq!(space, Space::Personal);
        });
    });
}

#[test]
fn test_shared_object_in_unshared_folder() {
    let _guard = FeatureFlag::SharedWithMe.override_enabled(true);
    App::test((), |mut app| async move {
        initialize_app(
            &mut app,
            Vec::new(),
            Arc::new(base_mock_cloud_object_server_api()),
        );

        let other_user = UserUid::new("other_user");
        let unshared_folder_id = SyncId::ServerId(567.into());
        let shared_notebook_id = SyncId::ServerId(123.into());
        let mut shared_notebook = CloudNotebook::new(
            shared_notebook_id,
            CloudNotebookModel {
                title: "Shared Notebook".to_string(),
                data: "Hello".to_string(),
                ai_document_id: None,
                conversation_id: None,
            },
            CloudObjectMetadata::new_from_server(mock_server_metadata()),
            CloudObjectPermissions {
                owner: Owner::User {
                    user_uid: other_user,
                },
                guests: Vec::new(),
                permissions_last_updated_ts: None,
                anyone_with_link: None,
            },
        );
        shared_notebook.metadata_mut().folder_id = Some(unshared_folder_id);

        CloudModel::handle(&app).update(&mut app, |cloud_model, ctx| {
            cloud_model.add_object(shared_notebook_id, shared_notebook);
            let notebook = cloud_model
                .get_notebook(&shared_notebook_id)
                .expect("Notebook is in CloudModel");

            // Check space-based APIs.
            assert_eq!(notebook.space(ctx), Space::Shared);
            assert!(notebook.is_in_space(Space::Shared, ctx));

            // Check location-based APIs.
            assert_eq!(
                notebook.location(cloud_model, ctx),
                CloudObjectLocation::Space(Space::Shared)
            );
            assert!(notebook.metadata.folder_id.is_some());

            // Despite the missing parent folder, the notebook is not trashed.
            assert!(!notebook.is_trashed(cloud_model));

            // Check that iteration APIs include the notebook where it's expected.
            assert!(
                cloud_model
                    .active_cloud_objects_in_space(Space::Shared, ctx)
                    .any(|obj| obj.uid() == notebook.uid())
            );
            assert!(
                cloud_model
                    .active_cloud_objects_in_location_without_descendents(
                        CloudObjectLocation::Space(Space::Shared),
                        ctx
                    )
                    .any(|obj| obj.uid() == notebook.uid())
            );
            assert_eq!(
                cloud_model
                    .trashed_cloud_objects_in_space(Space::Shared, ctx)
                    .count(),
                0
            );
            assert_eq!(
                cloud_model
                    .trashed_cloud_objects_in_location_without_descendents(
                        CloudObjectLocation::Space(Space::Shared),
                        ctx
                    )
                    .count(),
                0
            );

            let folder_location = CloudObjectLocation::Folder(unshared_folder_id);
            assert_eq!(
                cloud_model
                    .active_cloud_objects_in_location_without_descendents(folder_location, ctx)
                    .count(),
                0
            );
            assert_eq!(
                cloud_model
                    .trashed_cloud_objects_in_location_without_descendents(folder_location, ctx)
                    .count(),
                0
            );
        });
    });
}

/// Helper: compute active UIDs using the naive (non-memoized) is_trashed approach.
fn naive_active_object_uids(model: &CloudModel) -> HashSet<String> {
    model
        .as_cloud_objects()
        .filter(|obj| !obj.is_trashed(model))
        .map(|obj| obj.uid())
        .collect()
}

#[test]
fn active_object_uids_matches_naive_with_no_trashed_objects() {
    let folder_id = SyncId::ServerId(1.into());
    let objects: Vec<Box<dyn CloudObject>> = vec![
        Box::new(mock_cloud_folder(folder_id, "Folder".into(), None)),
        Box::new(mock_cloud_notebook(
            SyncId::ServerId(2.into()),
            "Notebook".into(),
            Some(folder_id),
        )),
    ];

    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, objects);
        cloud_model.read(&app, |model, _| {
            assert_eq!(model.active_object_uids(), naive_active_object_uids(model));
            assert_eq!(model.active_object_uids().len(), 2);
        });
    });
}

#[test]
fn active_object_uids_matches_naive_with_directly_trashed_object() {
    let trashed_folder_id = SyncId::ServerId(1.into());
    let active_notebook_id = SyncId::ServerId(2.into());
    let objects: Vec<Box<dyn CloudObject>> = vec![
        Box::new(mock_trashed_cloud_folder(
            trashed_folder_id,
            "Trashed Folder".into(),
            None,
        )),
        Box::new(mock_cloud_notebook(
            active_notebook_id,
            "Active Notebook".into(),
            None,
        )),
    ];

    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, objects);
        cloud_model.read(&app, |model, _| {
            let active = model.active_object_uids();
            assert_eq!(active, naive_active_object_uids(model));
            assert_eq!(active.len(), 1);
            assert!(active.contains(&active_notebook_id.uid()));
            assert!(!active.contains(&trashed_folder_id.uid()));
        });
    });
}

#[test]
fn active_object_uids_matches_naive_with_indirectly_trashed_children() {
    // A trashed folder with a non-trashed notebook inside it.
    // The notebook should be considered trashed (indirectly) by both approaches.
    let trashed_folder_id = SyncId::ServerId(1.into());
    let child_notebook_id = SyncId::ServerId(2.into());
    let active_notebook_id = SyncId::ServerId(3.into());
    let objects: Vec<Box<dyn CloudObject>> = vec![
        Box::new(mock_trashed_cloud_folder(
            trashed_folder_id,
            "Trashed Folder".into(),
            None,
        )),
        Box::new(mock_cloud_notebook(
            child_notebook_id,
            "Child in Trashed Folder".into(),
            Some(trashed_folder_id),
        )),
        Box::new(mock_cloud_notebook(
            active_notebook_id,
            "Top-level Notebook".into(),
            None,
        )),
    ];

    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, objects);
        cloud_model.read(&app, |model, _| {
            let active = model.active_object_uids();
            assert_eq!(active, naive_active_object_uids(model));
            assert_eq!(active.len(), 1);
            assert!(active.contains(&active_notebook_id.uid()));
        });
    });
}

#[test]
fn active_object_uids_matches_naive_with_nested_trashed_folder() {
    // folder_a (trashed) -> folder_b (not trashed) -> notebook (not trashed)
    // Both folder_b and notebook should be indirectly trashed.
    let folder_a_id = SyncId::ServerId(1.into());
    let folder_b_id = SyncId::ServerId(2.into());
    let notebook_id = SyncId::ServerId(3.into());
    let active_notebook_id = SyncId::ServerId(4.into());
    let objects: Vec<Box<dyn CloudObject>> = vec![
        Box::new(mock_trashed_cloud_folder(
            folder_a_id,
            "Folder A (trashed)".into(),
            None,
        )),
        Box::new(mock_cloud_folder(
            folder_b_id,
            "Folder B".into(),
            Some(folder_a_id),
        )),
        Box::new(mock_cloud_notebook(
            notebook_id,
            "Deeply nested".into(),
            Some(folder_b_id),
        )),
        Box::new(mock_cloud_notebook(
            active_notebook_id,
            "Active".into(),
            None,
        )),
    ];

    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, objects);
        cloud_model.read(&app, |model, _| {
            let active = model.active_object_uids();
            assert_eq!(active, naive_active_object_uids(model));
            assert_eq!(active.len(), 1);
            assert!(active.contains(&active_notebook_id.uid()));
        });
    });
}

#[test]
fn active_object_uids_matches_naive_with_empty_model() {
    App::test((), |mut app| async move {
        let cloud_model = create_cloud_model(&mut app, vec![]);
        cloud_model.read(&app, |model, _| {
            let active = model.active_object_uids();
            assert_eq!(active, naive_active_object_uids(model));
            assert!(active.is_empty());
        });
    });
}
