//! Reads workspace settings that used to be resolved per team.

use super::UserWorkspaces;

impl UserWorkspaces {
    /// The self-hosted worker host slug configured for the current workspace.
    pub(crate) fn default_host_slug(&self) -> Option<&str> {
        self.current_workspace()
            .and_then(|workspace| workspace.settings.default_host_slug.as_deref())
    }
}
