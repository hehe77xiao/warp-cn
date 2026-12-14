//! Frontend-neutral orchestration domain: edit state, transitions,
//! validation, and catalog providers shared by the GUI orchestration
//! controls and the TUI orchestration card.
//!
//! Nothing in this module may depend on `warpui::elements` or any other
//! GUI rendering types; it only reads/writes app singletons through
//! `AppContext`.

mod config_state;
mod edit_state;
mod providers;
mod snapshots;
mod validation;

pub use config_state::{AuthSecretSelection, OrchestrationConfigState};
pub use edit_state::OrchestrationEditState;
pub use providers::resolve_auth_secret_selection_for_harness;
#[cfg_attr(not(feature = "tui"), allow(unused_imports))]
pub use providers::{ORCHESTRATION_WARP_WORKER_HOST, resolve_default_host_slug};
pub(crate) use providers::{
    can_execute_with_auth_secret, populate_default_auth_secret_for_execution,
};
pub(crate) use snapshots::AUTH_SECRET_INHERIT_LABEL;
#[cfg_attr(not(feature = "tui"), allow(unused_imports))]
pub use snapshots::oz_model_snapshot;
#[cfg_attr(not(feature = "tui"), allow(unused_imports))]
pub use snapshots::{OptionBadge, OptionRow, OptionSourceStatus};
pub use snapshots::{
    OptionFooter, OptionSnapshot, api_key_snapshot, harness_snapshot, model_snapshot,
};
pub use validation::{accept_disabled_reason_with_auth, should_show_auth_secret_picker};
#[cfg_attr(not(feature = "tui"), allow(unused_imports))]
pub use validation::{auth_secret_selection_required, harness_is_selectable};
