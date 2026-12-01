//! Team-scoped reads of workspace settings, plus the [`TeamScope`] types that name which team a
//! read is for.
//!
//! [`TeamScope`] names the team a read is for. No window in this fork selects a team, so every
//! scope resolves teamless and settings are read from `current_workspace()`.

use std::rc::Rc;

use warpui::{AppContext, Entity, SingletonEntity, ViewContext, WeakViewHandle, WindowId};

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

/// Resolves a [`TeamContext`] on demand from a view captured up front. See
/// [`UserWorkspaces::team_context_resolver`].
pub type TeamContextResolver = Rc<dyn for<'a> Fn(&'a AppContext) -> TeamContext<'a>>;
pub(crate) type TeamContextForOperationResolver =
    Rc<dyn Fn(&AppContext) -> TeamContextForOperation>;

impl UserWorkspaces {
    /// Captures the team selected in `ctx`'s window as an operation's
    /// [`TeamContextForOperation`]. Always succeeds -- a window with no team selected still yields
    /// a scope whose `team_uid()` is `None`.
    pub fn team_context_for_operation<T: Entity>(
        &self,
        ctx: &ViewContext<T>,
    ) -> TeamContextForOperation {
        self.team_context_for_window_operation(ctx.window_id())
    }
    /// Captures the team selected in a headless frontend's window.
    pub fn team_context_for_window_operation(
        &self,
        _window_id: WindowId,
    ) -> TeamContextForOperation {
        TeamContextForOperation { team_uid: None }
    }

    pub(crate) fn team_context<'a, T: Entity>(
        &'a self,
        _view: &WeakViewHandle<T>,
        _app: &AppContext,
    ) -> TeamContext<'a> {
        TeamContext { team_uid: None }
    }

    pub(crate) fn team_context_for_view<T: Entity>(&self, ctx: &ViewContext<T>) -> TeamContext<'_> {
        self.team_context_for_window_id(ctx.window_id())
    }

    /// Captures `view` as a reusable source of [`TeamContext`], for consumers that cannot name
    /// a view at the boundaries where they need one.
    pub fn team_context_resolver<T: Entity>(view: WeakViewHandle<T>) -> TeamContextResolver {
        Rc::new(move |app| Self::as_ref(app).team_context(&view, app))
    }

    pub(crate) fn team_context_for_operation_resolver(
        resolver: TeamContextResolver,
    ) -> TeamContextForOperationResolver {
        Rc::new(move |app| TeamContextForOperation {
            team_uid: resolver(app).team_uid(),
        })
    }

    /// A resolver for tests that build a model without a window to resolve against.
    #[cfg(any(test, feature = "test-util"))]
    pub fn teamless_context_resolver_for_test() -> TeamContextResolver {
        Rc::new(|_| TeamContext { team_uid: None })
    }
    #[cfg(any(test, feature = "test-util"))]
    pub fn teamless_context_for_operation_for_test() -> TeamContextForOperation {
        TeamContextForOperation { team_uid: None }
    }

    fn team_context_for_window_id(&self, _window_id: WindowId) -> TeamContext<'_> {
        TeamContext { team_uid: None }
    }

    pub fn team_context_for_window(&self, window_id: WindowId) -> TeamContext<'_> {
        self.team_context_for_window_id(window_id)
    }

    /// [`Self::team_context_for_view`] for tests, which build scopes for bare windows rather
    /// than standing up a view for each one. Production exchanges a view or a [`ViewContext`]
    /// for a scope; this is `#[cfg(test)]` precisely so that contract holds.
    #[cfg(test)]
    pub(crate) fn team_context_for_window_for_test(&self, window_id: WindowId) -> TeamContext<'_> {
        self.team_context_for_window_id(window_id)
    }

    /// The self-hosted worker host slug configured for the current workspace. The scope is
    /// kept only so call sites keep their shape; no scope names a team in this fork.
    pub(crate) fn default_host_slug<S: TeamScope + ?Sized>(&self, _scope: &S) -> Option<&str> {
        self.current_workspace()
            .and_then(|workspace| workspace.settings.default_host_slug.as_deref())
    }
}
