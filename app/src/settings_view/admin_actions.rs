use warpui::AppContext;

use crate::channel::ChannelState;

/// Shared admin panel actions and utilities for settings views
pub struct AdminActions;

impl AdminActions {
    pub fn admin_panel_link_for_workspace() -> String {
        format!("{}/admin", ChannelState::server_root_url())
    }

    pub fn open_workspace_admin_panel(ctx: &mut AppContext) {
        let url = Self::admin_panel_link_for_workspace();
        ctx.open_url(&url);
    }

    /// Open the support email link
    pub fn contact_support(ctx: &mut AppContext) {
        ctx.open_url("mailto:support@warp.dev");
    }

    /// Open the contact sales page
    pub fn contact_sales(ctx: &mut AppContext) {
        ctx.open_url("https://warp.dev/contact-sales");
    }
}

#[cfg(test)]
#[path = "admin_actions_tests.rs"]
mod tests;
