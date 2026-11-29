use pathfinder_color::ColorU;
use warp_core::ui::theme::Fill;
use warpui::elements::{
    ConstrainedBox, Container, CornerRadius, CrossAxisAlignment, Flex, MouseStateHandle,
    ParentElement, Radius, Shrinkable,
};
use warpui::fonts::Weight;
use warpui::platform::Cursor;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::ui_components::text_input::TextInput;
use warpui::{Action, AppContext, Element, SingletonEntity, ViewHandle};

use crate::appearance::Appearance;
use crate::editor::EditorView;
use crate::ui_components::icons::Icon;

pub const INPUT_BOX_FONT_SIZE: f32 = 14.;
pub const TEAM_BLOCK_INITIAL_HEIGHT: f32 = 92.;
pub const SKIP_BUTTON_WIDTH: f32 = 60.;
pub const SKIP_BUTTON_HEIGHT: f32 = 40.;
const CREATE_BUTTON_WIDTH: f32 = 120.;
pub const BUTTON_GAP: f32 = 8.;
