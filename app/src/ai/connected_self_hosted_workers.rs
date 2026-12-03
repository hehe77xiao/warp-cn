use warpui::{Entity, ModelContext, SingletonEntity};

use crate::auth::AuthStateProvider;
use crate::auth::auth_manager::{AuthManager, AuthManagerEvent};
use crate::network::{NetworkStatus, NetworkStatusEvent, NetworkStatusKind};
use crate::server::server_api::ai::ConnectedSelfHostedWorker;
use crate::workspaces::user_workspaces::{UserWorkspaces, UserWorkspacesEvent};
pub const WARP_WORKER_HOST: &str = "warp";

pub enum ConnectedSelfHostedWorkersEvent {
    Changed,
}

pub struct ConnectedSelfHostedWorkersModel {
    workers: Vec<ConnectedSelfHostedWorker>,
}

impl ConnectedSelfHostedWorkersModel {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        ctx.subscribe_to_model(&NetworkStatus::handle(ctx), |me, _, event, ctx| {
            if let NetworkStatusEvent::NetworkStatusChanged {
                new_status: NetworkStatusKind::Online,
            } = event
            {
                me.clear_workers(ctx);
            }
        });

        ctx.subscribe_to_model(&AuthManager::handle(ctx), |me, _, event, ctx| match event {
            AuthManagerEvent::AuthComplete => {
                me.clear_workers(ctx);
            }
            AuthManagerEvent::AuthFailed(_)
            | AuthManagerEvent::SkippedLogin
            | AuthManagerEvent::NeedsReauth => {
                me.clear_workers(ctx);
            }
            AuthManagerEvent::CreateAnonymousUserFailed
            | AuthManagerEvent::AttemptedLoginGatedFeature { .. }
            | AuthManagerEvent::LoginOverrideDetected(_)
            | AuthManagerEvent::MintCustomTokenFailed(_)
            | AuthManagerEvent::ReceivedDeviceAuthorizationCode { .. } => {}
        });

        ctx.subscribe_to_model(&UserWorkspaces::handle(ctx), |me, _, event, ctx| {
            if let UserWorkspacesEvent::WorkspaceMetadataChanged = event {
                me.clear_workers(ctx);
            }
        });

        Self {
            workers: Vec::new(),
        }
    }

    pub fn worker_hosts_excluding(&self, excluded: Option<&str>) -> Vec<String> {
        let mut hosts: Vec<String> = self
            .workers()
            .iter()
            .map(|worker| worker.worker_host.clone())
            .filter(|host| !host.trim().is_empty())
            .filter(|host| !host.eq_ignore_ascii_case(WARP_WORKER_HOST))
            .filter(|host| match excluded {
                Some(excluded) => !host.eq_ignore_ascii_case(excluded),
                None => true,
            })
            .collect();
        hosts.sort();
        hosts.dedup();
        hosts
    }

    pub fn refresh(&mut self, ctx: &mut ModelContext<Self>) {
        if !AuthStateProvider::as_ref(ctx).get().is_logged_in() {
            self.clear_workers(ctx);
        }
        // The connected-worker list is a team-scoped server endpoint and this fork resolves
        // no team, so there is nothing to fetch: the host pickers never show a connected
        // worker row. Re-wire a teamless fetch here if the fork grows that endpoint.
    }

    fn workers(&self) -> &[ConnectedSelfHostedWorker] {
        &self.workers
    }

    fn clear_workers(&mut self, ctx: &mut ModelContext<Self>) {
        if self.clear_worker_cache() {
            ctx.emit(ConnectedSelfHostedWorkersEvent::Changed);
        }
    }

    fn clear_worker_cache(&mut self) -> bool {
        if self.workers.is_empty() {
            return false;
        }
        self.workers.clear();
        true
    }
}

#[cfg(test)]
impl ConnectedSelfHostedWorkersModel {
    /// Test hook: set the connected workers and emit `Changed`.
    pub fn set_workers_for_test(&mut self, worker_hosts: &[&str], ctx: &mut ModelContext<Self>) {
        let workers = worker_hosts
            .iter()
            .map(|host| ConnectedSelfHostedWorker {
                worker_host: (*host).to_string(),
                connection_count: 1,
                connected_at: String::new(),
                last_seen_at: String::new(),
            })
            .collect();
        self.workers = workers;
        ctx.emit(ConnectedSelfHostedWorkersEvent::Changed);
    }
}

impl Entity for ConnectedSelfHostedWorkersModel {
    type Event = ConnectedSelfHostedWorkersEvent;
}

impl SingletonEntity for ConnectedSelfHostedWorkersModel {}

#[cfg(test)]
#[path = "connected_self_hosted_workers_tests.rs"]
mod tests;
