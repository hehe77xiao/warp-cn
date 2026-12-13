mod catalog;
#[cfg_attr(target_family = "wasm", expect(unused_imports))]
pub use crate::cloud_object_models::{
    AmbientAgentEnvironment, CloudAmbientAgentEnvironment, CloudAmbientAgentEnvironmentModel,
    GithubRepo, SourceRepo,
};
pub use catalog::CloudEnvironmentCatalog;
#[cfg(feature = "tui")]
pub use catalog::{CloudEnvironment, CloudEnvironmentCatalogEvent};

use crate::cloud_object::model::generic_string_model::StringModel;
use crate::cloud_object::model::json_model::JsonModel;
use crate::cloud_object::{
    GenericStringObjectFormat, GenericStringObjectUniqueKey, JsonObjectType,
};

/// Oz web app page for viewing and creating cloud environments.
#[cfg(feature = "tui")]
pub const OZ_ENVIRONMENTS_URL: &str = "https://oz.warp.dev/environments";

impl StringModel for AmbientAgentEnvironment {
    type CloudObjectType = CloudAmbientAgentEnvironment;

    fn model_type_name(&self) -> &'static str {
        "Cloud environment"
    }

    fn should_enforce_revisions() -> bool {
        true
    }

    fn model_format() -> GenericStringObjectFormat {
        GenericStringObjectFormat::Json(JsonObjectType::CloudEnvironment)
    }

    fn display_name(&self) -> String {
        self.name.clone()
    }

    fn uniqueness_key(&self) -> Option<GenericStringObjectUniqueKey> {
        None
    }

    fn should_show_activity_toasts() -> bool {
        false
    }

    fn warn_if_unsaved_at_quit() -> bool {
        true
    }
}

impl JsonModel for AmbientAgentEnvironment {
    fn json_object_type() -> JsonObjectType {
        JsonObjectType::CloudEnvironment
    }
}
