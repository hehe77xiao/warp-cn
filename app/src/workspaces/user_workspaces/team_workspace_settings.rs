//! Team-scoped reads of workspace settings, plus the [`TeamScope`] types that name which team a
//! read is for.
//!
//! [`TeamScope`] names the team a read is for. Nothing derives one from a window or view any
//! more -- [`TeamContext::teamless`] is the only shape production mints -- so settings are read
//! from `current_workspace()`.

use std::rc::Rc;

use warpui::AppContext;

use super::UserWorkspaces;
use crate::server::ids::ServerId;

mod sealed {
    pub trait Sealed {}
}

/// Reads a [`TeamContextForOperation`] or [`TeamContext`]'s team.
///
/// Application code obtains a [`TeamContext`] or [`TeamContextForOperation`] from a view-bound
/// context, handle, or window. Neither type can be copied or cloned. `TeamContext` is borrow-bound
/// to an immediate read, while `TeamContextForOperation` is owned so one operation can move it
/// across an asynchronous boundary without re-resolving against a different window team.
///
/// Sealed: only this module implements [`sealed::Sealed`], so a scope can never be minted
/// outside [`UserWorkspaces`].
#[allow(private_bounds)]
pub trait TeamScope: sealed::Sealed {
    fn team_uid(&self) -> Option<ServerId>;
}

/// The team selected when a view-scoped operation starts.
pub struct TeamContextForOperation {
    team_uid: Option<ServerId>,
}

impl sealed::Sealed for TeamContextForOperation {}

impl TeamScope for TeamContextForOperation {
    fn team_uid(&self) -> Option<ServerId> {
        self.team_uid
    }
}

#[cfg(test)]
impl TeamContextForOperation {
    pub(crate) fn new_for_test(team_uid: ServerId) -> Self {
        Self {
            team_uid: Some(team_uid),
        }
    }
}

/// The team a view renders as, borrowed for the duration of a single read.
///
/// It is resolved at the point of use so policy reads follow the view between windows.
pub struct TeamContext<'a> {
    team_uid: Option<&'a ServerId>,
}

impl sealed::Sealed for TeamContext<'_> {}

impl TeamScope for TeamContext<'_> {
    fn team_uid(&self) -> Option<ServerId> {
        self.team_uid.copied()
    }
}

impl TeamContext<'_> {
    /// The scope every read resolves to: no window in this fork selects a team.
    pub fn teamless() -> Self {
        Self { team_uid: None }
    }
}

impl TeamContextForOperation {
    /// See [`TeamContext::teamless`]. Owned so one operation can carry it across an
    /// asynchronous boundary.
    pub fn teamless() -> Self {
        Self { team_uid: None }
    }
}

/// The scope a headless invocation acts as. Only personal remains: teams are removed from this
/// fork, so a headless run never names one.
#[cfg(not(target_family = "wasm"))]
pub enum HeadlessTeamScope {
    Personal,
}

#[cfg(not(target_family = "wasm"))]
#[cfg(not(target_family = "wasm"))]
impl sealed::Sealed for HeadlessTeamScope {}

#[cfg(not(target_family = "wasm"))]
impl TeamScope for HeadlessTeamScope {
    fn team_uid(&self) -> Option<ServerId> {
        None
    }
}

pub struct ResolvedTeamScope(Option<ServerId>);

impl ResolvedTeamScope {
    pub fn from_scope(scope: &(impl TeamScope + ?Sized)) -> Self {
        Self(scope.team_uid())
    }

    pub fn from_uid(team_uid: Option<ServerId>) -> Self {
        Self(team_uid)
    }

    #[cfg(feature = "agent_mode_evals")]
    pub(crate) fn teamless() -> Self {
        Self(None)
    }
}

impl sealed::Sealed for ResolvedTeamScope {}

impl TeamScope for ResolvedTeamScope {
    fn team_uid(&self) -> Option<ServerId> {
        self.0
    }
}

/// A teamless [`TeamScope`] for tests that pass a scope without standing up a window.
#[cfg(test)]
pub(crate) struct TeamlessScopeForTest;

#[cfg(test)]
impl sealed::Sealed for TeamlessScopeForTest {}

#[cfg(test)]
impl TeamScope for TeamlessScopeForTest {
    fn team_uid(&self) -> Option<ServerId> {
        None
    }
}

/// Supplies a [`TeamContext`] at the points of use, for models that cannot name a view
/// there. See [`UserWorkspaces::teamless_context_resolver`].
pub type TeamContextResolver = Rc<dyn for<'a> Fn(&'a AppContext) -> TeamContext<'a>>;
pub(crate) type TeamContextForOperationResolver =
    Rc<dyn Fn(&AppContext) -> TeamContextForOperation>;

impl UserWorkspaces {
    /// A [`TeamContextResolver`] for models that cannot name a view at the boundary where
    /// they need a scope. Always teamless.
    pub fn teamless_context_resolver() -> TeamContextResolver {
        Rc::new(|_| TeamContext::teamless())
    }

    pub(crate) fn teamless_context_for_operation_resolver() -> TeamContextForOperationResolver {
        Rc::new(|_| TeamContextForOperation::teamless())
    }

    /// The self-hosted worker host slug configured for the current workspace. The scope is
    /// kept only so call sites keep their shape; no scope names a team in this fork.
    pub(crate) fn default_host_slug<S: TeamScope + ?Sized>(&self, _scope: &S) -> Option<&str> {
        self.current_workspace()
            .and_then(|workspace| workspace.settings.default_host_slug.as_deref())
    }
}
