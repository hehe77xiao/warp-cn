//! Execution profile management for Settings → AI: the profile list widget
//! and the profile editor modal.
//!
//! Profiles are local (`agents.execution_profiles`); there is no cloud sync.

use warpui::elements::{
    ChildView, ClippedScrollStateHandle, ClippedScrollable, Container, CrossAxisAlignment, Empty,
    Flex, MainAxisAlignment, MainAxisSize, ParentElement, ScrollbarWidth, Shrinkable, Stack, Text,
};
use warpui::units::Pixels;
use warpui::{
    AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

use super::settings_page::{CONTENT_FONT_SIZE, SettingsWidget};
use super::warp_agent_page::WarpAgentPageView;
use crate::ai::execution_profiles::{
    AIExecutionProfile, ActionPermission, AskUserQuestionPermission, ExecutionProfileId,
    RunAgentsPermission, WriteToPtyPermission,
};
use crate::ai::llms::{LLMId, LLMPreferences};
use crate::appearance::Appearance;
use crate::editor::{EditorOptions, EditorView};
use crate::settings::{AISettings, AgentModeCommandExecutionPredicate};
use crate::view_components::action_button::{
    ActionButton, ButtonSize, DangerSecondaryTheme, PrimaryTheme, SecondaryTheme,
};
use crate::view_components::dropdown::DropdownEvent;
use crate::view_components::{Dropdown, DropdownItem};

/// Renders the local execution-profile collection. Row action buttons are
/// pre-created on the parent view and synced by profile count.
pub struct ExecutionProfilesWidget;

impl SettingsWidget for ExecutionProfilesWidget {
    type View = WarpAgentPageView;

    fn search_terms(&self) -> &str {
        "execution profiles agent profile model permissions allowlist denylist context window"
    }

    fn render(
        &self,
        view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let config = AISettings::as_ref(app).execution_profiles.clone();
        let mut list = Flex::column().with_spacing(8.);
        for (index, (id, profile)) in config.profiles().enumerate() {
            let mut name_row = Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(4.);
            name_row.add_child(
                Text::new_inline(
                    profile.name.clone(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .finish(),
            );
            if id.is_default() {
                name_row.add_child(
                    Text::new_inline(
                        warp_i18n::t!("settings-ai-execution-profile-default-tag").to_string(),
                        appearance.ui_font_family(),
                        CONTENT_FONT_SIZE * 0.85,
                    )
                    .with_color(appearance.theme().disabled_ui_text_color().into())
                    .finish(),
                );
            }
            let model_usable = profile
                .base_model
                .as_ref()
                .is_none_or(|id| LLMPreferences::as_ref(app).get_llm_info(id, app).is_some());
            if !model_usable {
                name_row.add_child(
                    Text::new_inline(
                        warp_i18n::t!("settings-ai-execution-profile-model-stale").to_string(),
                        appearance.ui_font_family(),
                        CONTENT_FONT_SIZE * 0.85,
                    )
                    .with_color(appearance.theme().ui_warning_color().into())
                    .finish(),
                );
            }

            let edit_button = view
                .execution_profile_edit_button(index)
                .map(|button| button.as_ref(app).render(app))
                .unwrap_or_else(|| Empty::new().finish());
            let delete_button = if id.is_default() {
                Empty::new().finish()
            } else {
                view.execution_profile_delete_button(index)
                    .map(|button| button.as_ref(app).render(app))
                    .unwrap_or_else(|| Empty::new().finish())
            };
            let buttons = Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(8.)
                .with_child(edit_button)
                .with_child(delete_button)
                .finish();

            let row = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(Shrinkable::new(1., name_row.finish()).finish())
                .with_child(buttons)
                .finish();
            list.add_child(row);
        }
        list.finish()
    }
}

#[derive(Debug)]
pub enum ExecutionProfileEditorEvent {
    Save(ExecutionProfileId, AIExecutionProfile),
    Close,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExecutionProfileEditorAction {
    SetBaseModel(Option<LLMId>),
    SetApplyCodeDiffs(ActionPermission),
    SetReadFiles(ActionPermission),
    SetExecuteCommands(ActionPermission),
    SetWriteToPty(WriteToPtyPermission),
    SetMcpPermissions(ActionPermission),
    SetAskUserQuestion(AskUserQuestionPermission),
    SetRunAgents(RunAgentsPermission),
    AddCommandAllowlist,
    AddCommandDenylist,
    AddDirectory,
    RemoveCommandAllowlist(usize),
    RemoveCommandDenylist(usize),
    RemoveDirectory(usize),
    Save,
    Cancel,
}

/// Editor modal body for one execution profile. Holds a working copy of the
/// profile; `Save` emits the edited copy to the parent page, which persists it.
pub struct ExecutionProfileEditorModal {
    profile_id: ExecutionProfileId,
    profile: AIExecutionProfile,
    model_choices: Vec<(LLMId, String)>,
    name_editor: ViewHandle<EditorView>,
    base_model_dropdown: ViewHandle<Dropdown<ExecutionProfileEditorAction>>,
    apply_code_diffs_dropdown: ViewHandle<Dropdown<ExecutionProfileEditorAction>>,
    read_files_dropdown: ViewHandle<Dropdown<ExecutionProfileEditorAction>>,
    execute_commands_dropdown: ViewHandle<Dropdown<ExecutionProfileEditorAction>>,
    write_to_pty_dropdown: ViewHandle<Dropdown<ExecutionProfileEditorAction>>,
    mcp_permissions_dropdown: ViewHandle<Dropdown<ExecutionProfileEditorAction>>,
    ask_user_question_dropdown: ViewHandle<Dropdown<ExecutionProfileEditorAction>>,
    run_agents_dropdown: ViewHandle<Dropdown<ExecutionProfileEditorAction>>,
    context_window_editor: ViewHandle<EditorView>,
    command_allowlist_input: ViewHandle<EditorView>,
    command_denylist_input: ViewHandle<EditorView>,
    directory_input: ViewHandle<EditorView>,
    remove_allowlist_buttons: Vec<ViewHandle<ActionButton>>,
    remove_denylist_buttons: Vec<ViewHandle<ActionButton>>,
    remove_directory_buttons: Vec<ViewHandle<ActionButton>>,
    save_button: ViewHandle<ActionButton>,
    cancel_button: ViewHandle<ActionButton>,
    scroll_state: ClippedScrollStateHandle,
}

impl ExecutionProfileEditorModal {
    pub fn new(
        profile_id: ExecutionProfileId,
        profile: AIExecutionProfile,
        ctx: &mut ViewContext<Self>,
    ) -> Self {
        let model_choices = LLMPreferences::as_ref(ctx)
            .get_base_llm_choices_for_agent_mode(ctx)
            .map(|info| (info.id.clone(), info.display_name.clone()))
            .collect();

        let name_editor = Self::create_editor(ctx);
        let context_window_editor = Self::create_editor(ctx);
        let command_allowlist_input = Self::create_editor(ctx);
        let command_denylist_input = Self::create_editor(ctx);
        let directory_input = Self::create_editor(ctx);

        let base_model_dropdown = Self::create_dropdown(ctx);
        let apply_code_diffs_dropdown = Self::create_dropdown(ctx);
        let read_files_dropdown = Self::create_dropdown(ctx);
        let execute_commands_dropdown = Self::create_dropdown(ctx);
        let write_to_pty_dropdown = Self::create_dropdown(ctx);
        let mcp_permissions_dropdown = Self::create_dropdown(ctx);
        let ask_user_question_dropdown = Self::create_dropdown(ctx);
        let run_agents_dropdown = Self::create_dropdown(ctx);
        for dropdown in [
            &base_model_dropdown,
            &apply_code_diffs_dropdown,
            &read_files_dropdown,
            &execute_commands_dropdown,
            &write_to_pty_dropdown,
            &mcp_permissions_dropdown,
            &ask_user_question_dropdown,
            &run_agents_dropdown,
        ] {
            // Re-render the body when a popup opens/closes so the outer Stack
            // can attach it as an overlay child that paints on top.
            ctx.subscribe_to_view(dropdown, |_, _, event, ctx| {
                if matches!(event, DropdownEvent::ToggleExpanded | DropdownEvent::Close) {
                    ctx.notify();
                }
            });
        }

        let save_button = ctx.add_typed_action_view(|_| {
            ActionButton::new(
                warp_i18n::t!("settings-ai-execution-profile-save").to_string(),
                PrimaryTheme,
            )
            .on_click(|ctx| {
                ctx.dispatch_typed_action(ExecutionProfileEditorAction::Save);
            })
        });
        let cancel_button = ctx.add_typed_action_view(|_| {
            ActionButton::new(
                warp_i18n::t!("settings-ai-execution-profile-cancel").to_string(),
                SecondaryTheme,
            )
            .on_click(|ctx| {
                ctx.dispatch_typed_action(ExecutionProfileEditorAction::Cancel);
            })
        });

        let mut me = Self {
            profile_id,
            profile: Default::default(),
            model_choices,
            name_editor,
            base_model_dropdown,
            apply_code_diffs_dropdown,
            read_files_dropdown,
            execute_commands_dropdown,
            write_to_pty_dropdown,
            mcp_permissions_dropdown,
            ask_user_question_dropdown,
            run_agents_dropdown,
            context_window_editor,
            command_allowlist_input,
            command_denylist_input,
            directory_input,
            remove_allowlist_buttons: Vec::new(),
            remove_denylist_buttons: Vec::new(),
            remove_directory_buttons: Vec::new(),
            save_button,
            cancel_button,
            scroll_state: Default::default(),
        };
        me.load_profile(profile, ctx);
        me
    }

    /// Loads `profile` into the working copy and re-syncs every control.
    pub fn load_profile(&mut self, profile: AIExecutionProfile, ctx: &mut ViewContext<Self>) {
        self.profile = profile;
        self.scroll_state.scroll_to(Pixels::zero());
        self.name_editor.update(ctx, |editor, ctx| {
            editor.set_buffer_text(self.profile.name.as_str(), ctx);
        });
        self.context_window_editor.update(ctx, |editor, ctx| {
            match self.profile.context_window_limit {
                Some(limit) => editor.set_buffer_text(&limit.to_string(), ctx),
                None => editor.set_buffer_text("", ctx),
            }
        });

        let mut base_items = vec![DropdownItem::new(
            warp_i18n::t!("settings-ai-execution-profile-model-default").to_string(),
            ExecutionProfileEditorAction::SetBaseModel(None),
        )];
        base_items.extend(self.model_choices.iter().map(|(id, name)| {
            DropdownItem::new(
                name.clone(),
                ExecutionProfileEditorAction::SetBaseModel(Some(id.clone())),
            )
        }));
        self.base_model_dropdown.update(ctx, |dropdown, ctx| {
            dropdown.set_items(base_items, ctx);
            dropdown.set_selected_by_action(
                ExecutionProfileEditorAction::SetBaseModel(self.profile.base_model.clone()),
                ctx,
            );
        });

        let action_items = |action: fn(ActionPermission) -> ExecutionProfileEditorAction| {
            vec![
                DropdownItem::new(
                    warp_i18n::t!("settings-ai-agent-decides").to_string(),
                    action(ActionPermission::AgentDecides),
                ),
                DropdownItem::new(
                    warp_i18n::t!("settings-ai-always-allow").to_string(),
                    action(ActionPermission::AlwaysAllow),
                ),
                DropdownItem::new(
                    warp_i18n::t!("settings-ai-always-ask").to_string(),
                    action(ActionPermission::AlwaysAsk),
                ),
            ]
        };
        for (dropdown, action, current) in [
            (
                &self.apply_code_diffs_dropdown,
                ExecutionProfileEditorAction::SetApplyCodeDiffs
                    as fn(ActionPermission) -> ExecutionProfileEditorAction,
                self.profile.apply_code_diffs,
            ),
            (
                &self.read_files_dropdown,
                ExecutionProfileEditorAction::SetReadFiles
                    as fn(ActionPermission) -> ExecutionProfileEditorAction,
                self.profile.read_files,
            ),
            (
                &self.execute_commands_dropdown,
                ExecutionProfileEditorAction::SetExecuteCommands
                    as fn(ActionPermission) -> ExecutionProfileEditorAction,
                self.profile.execute_commands,
            ),
            (
                &self.mcp_permissions_dropdown,
                ExecutionProfileEditorAction::SetMcpPermissions
                    as fn(ActionPermission) -> ExecutionProfileEditorAction,
                self.profile.mcp_permissions,
            ),
        ] {
            let items = action_items(action);
            dropdown.update(ctx, |dropdown, ctx| {
                dropdown.set_items(items.clone(), ctx);
                dropdown.set_selected_by_action(action(current), ctx);
            });
        }

        let pty_items = vec![
            DropdownItem::new(
                warp_i18n::t!("settings-ai-always-allow").to_string(),
                ExecutionProfileEditorAction::SetWriteToPty(WriteToPtyPermission::AlwaysAllow),
            ),
            DropdownItem::new(
                warp_i18n::t!("settings-ai-ask-on-first-write").to_string(),
                ExecutionProfileEditorAction::SetWriteToPty(WriteToPtyPermission::AskOnFirstWrite),
            ),
            DropdownItem::new(
                warp_i18n::t!("settings-ai-always-ask").to_string(),
                ExecutionProfileEditorAction::SetWriteToPty(WriteToPtyPermission::AlwaysAsk),
            ),
        ];
        self.write_to_pty_dropdown.update(ctx, |dropdown, ctx| {
            dropdown.set_items(pty_items, ctx);
            dropdown.set_selected_by_action(
                ExecutionProfileEditorAction::SetWriteToPty(self.profile.write_to_pty),
                ctx,
            );
        });

        let question_items = vec![
            DropdownItem::new(
                warp_i18n::t!("settings-ai-never-ask").to_string(),
                ExecutionProfileEditorAction::SetAskUserQuestion(AskUserQuestionPermission::Never),
            ),
            DropdownItem::new(
                warp_i18n::t!("settings-ai-ask-unless-auto-approve").to_string(),
                ExecutionProfileEditorAction::SetAskUserQuestion(
                    AskUserQuestionPermission::AskExceptInAutoApprove,
                ),
            ),
            DropdownItem::new(
                warp_i18n::t!("settings-ai-always-ask").to_string(),
                ExecutionProfileEditorAction::SetAskUserQuestion(
                    AskUserQuestionPermission::AlwaysAsk,
                ),
            ),
        ];
        self.ask_user_question_dropdown
            .update(ctx, |dropdown, ctx| {
                dropdown.set_items(question_items, ctx);
                dropdown.set_selected_by_action(
                    ExecutionProfileEditorAction::SetAskUserQuestion(
                        self.profile.ask_user_question,
                    ),
                    ctx,
                );
            });

        let run_agents_items = vec![
            DropdownItem::new(
                warp_i18n::t!("settings-ai-never").to_string(),
                ExecutionProfileEditorAction::SetRunAgents(RunAgentsPermission::NeverAllow),
            ),
            DropdownItem::new(
                warp_i18n::t!("settings-ai-always-allow").to_string(),
                ExecutionProfileEditorAction::SetRunAgents(RunAgentsPermission::AlwaysAllow),
            ),
            DropdownItem::new(
                warp_i18n::t!("settings-ai-always-ask").to_string(),
                ExecutionProfileEditorAction::SetRunAgents(RunAgentsPermission::AlwaysAsk),
            ),
        ];
        self.run_agents_dropdown.update(ctx, |dropdown, ctx| {
            dropdown.set_items(run_agents_items, ctx);
            dropdown.set_selected_by_action(
                ExecutionProfileEditorAction::SetRunAgents(self.profile.run_agents),
                ctx,
            );
        });

        self.sync_list_buttons(ctx);
        ctx.notify();
    }

    fn create_editor(ctx: &mut ViewContext<Self>) -> ViewHandle<EditorView> {
        ctx.add_typed_action_view(|ctx| {
            EditorView::new(
                EditorOptions {
                    autogrow: true,
                    soft_wrap: true,
                    ..Default::default()
                },
                ctx,
            )
        })
    }

    /// Dropdowns render their popup externally on the modal's outermost Stack
    /// so it paints after all form content (same pattern as the custom
    /// endpoint modal's schema dropdown).
    fn create_dropdown(
        ctx: &mut ViewContext<Self>,
    ) -> ViewHandle<Dropdown<ExecutionProfileEditorAction>> {
        ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_render_popup_externally(true, ctx);
            dropdown.set_match_menu_width_to_top_bar(true, ctx);
            dropdown
        })
    }

    fn sync_list_buttons(&mut self, ctx: &mut ViewContext<Self>) {
        self.remove_allowlist_buttons = (0..self.profile.command_allowlist.len())
            .map(|index| {
                ctx.add_typed_action_view(|_| {
                    ActionButton::new("×".to_string(), DangerSecondaryTheme)
                        .with_size(ButtonSize::Small)
                        .on_click(move |ctx| {
                            ctx.dispatch_typed_action(
                                ExecutionProfileEditorAction::RemoveCommandAllowlist(index),
                            );
                        })
                })
            })
            .collect();
        self.remove_denylist_buttons = (0..self.profile.command_denylist.len())
            .map(|index| {
                ctx.add_typed_action_view(|_| {
                    ActionButton::new("×".to_string(), DangerSecondaryTheme)
                        .with_size(ButtonSize::Small)
                        .on_click(move |ctx| {
                            ctx.dispatch_typed_action(
                                ExecutionProfileEditorAction::RemoveCommandDenylist(index),
                            );
                        })
                })
            })
            .collect();
        self.remove_directory_buttons = (0..self.profile.directory_allowlist.len())
            .map(|index| {
                ctx.add_typed_action_view(|_| {
                    ActionButton::new("×".to_string(), DangerSecondaryTheme)
                        .with_size(ButtonSize::Small)
                        .on_click(move |ctx| {
                            ctx.dispatch_typed_action(
                                ExecutionProfileEditorAction::RemoveDirectory(index),
                            );
                        })
                })
            })
            .collect();
    }

    fn take_command_input(
        &self,
        input: &ViewHandle<EditorView>,
        ctx: &mut ViewContext<Self>,
    ) -> Option<AgentModeCommandExecutionPredicate> {
        let text = input.as_ref(ctx).buffer_text(ctx).trim().to_string();
        if text.is_empty() {
            return None;
        }
        let predicate = AgentModeCommandExecutionPredicate::new_regex(&text).ok();
        if predicate.is_none() {
            log::warn!("Invalid command pattern: {text}");
        }
        input.update(ctx, |editor, ctx| {
            editor.set_buffer_text("", ctx);
        });
        predicate
    }
}

impl Entity for ExecutionProfileEditorModal {
    type Event = ExecutionProfileEditorEvent;
}

impl View for ExecutionProfileEditorModal {
    fn ui_name() -> &'static str {
        "ExecutionProfileEditorModal"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let mut column = Flex::column().with_spacing(4.);

        let add_label = |label: String, column: &mut Flex| {
            column.add_child(
                Container::new(
                    Text::new_inline(
                        label.to_string(),
                        appearance.ui_font_family(),
                        CONTENT_FONT_SIZE,
                    )
                    .finish(),
                )
                .with_margin_top(12.)
                .finish(),
            );
        };

        add_label(warp_i18n::t!("ai-ui-profile-name").to_string(), &mut column);
        column.add_child(ChildView::new(&self.name_editor).finish());

        add_label(
            warp_i18n::t!("settings-ai-base-model").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.base_model_dropdown).finish());

        add_label(
            warp_i18n::t!("settings-ai-apply-code-diffs").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.apply_code_diffs_dropdown).finish());

        add_label(
            warp_i18n::t!("settings-ai-read-files").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.read_files_dropdown).finish());

        add_label(
            warp_i18n::t!("settings-ai-execute-commands").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.execute_commands_dropdown).finish());

        add_label(
            warp_i18n::t!("settings-ai-interact-running-commands").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.write_to_pty_dropdown).finish());

        add_label(
            warp_i18n::t!("settings-ai-call-mcp-servers").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.mcp_permissions_dropdown).finish());

        add_label(
            warp_i18n::t!("settings-ai-ask-questions").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.ask_user_question_dropdown).finish());

        add_label(
            warp_i18n::t!("settings-ai-run-agents").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.run_agents_dropdown).finish());

        add_label(
            warp_i18n::t!("ai-ui-context-window-label").to_string(),
            &mut column,
        );
        column.add_child(ChildView::new(&self.context_window_editor).finish());

        add_label(
            warp_i18n::t!("settings-ai-execution-profile-command-allowlist").to_string(),
            &mut column,
        );
        for (index, predicate) in self.profile.command_allowlist.iter().enumerate() {
            let mut row = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center);
            row.add_child(
                Text::new_inline(
                    predicate.to_string(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE * 0.9,
                )
                .finish(),
            );
            if let Some(button) = self.remove_allowlist_buttons.get(index) {
                row.add_child(ChildView::new(button).finish());
            }
            column.add_child(row.finish());
        }
        column.add_child(ChildView::new(&self.command_allowlist_input).finish());

        add_label(
            warp_i18n::t!("settings-ai-execution-profile-command-denylist").to_string(),
            &mut column,
        );
        for (index, predicate) in self.profile.command_denylist.iter().enumerate() {
            let mut row = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center);
            row.add_child(
                Text::new_inline(
                    predicate.to_string(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE * 0.9,
                )
                .finish(),
            );
            if let Some(button) = self.remove_denylist_buttons.get(index) {
                row.add_child(ChildView::new(button).finish());
            }
            column.add_child(row.finish());
        }
        column.add_child(ChildView::new(&self.command_denylist_input).finish());

        add_label(
            warp_i18n::t!("settings-ai-execution-profile-directory-allowlist").to_string(),
            &mut column,
        );
        for (index, path) in self.profile.directory_allowlist.iter().enumerate() {
            let mut row = Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
                .with_cross_axis_alignment(CrossAxisAlignment::Center);
            row.add_child(
                Text::new_inline(
                    path.display().to_string(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE * 0.9,
                )
                .finish(),
            );
            if let Some(button) = self.remove_directory_buttons.get(index) {
                row.add_child(ChildView::new(button).finish());
            }
            column.add_child(row.finish());
        }
        column.add_child(ChildView::new(&self.directory_input).finish());

        let buttons_row = Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_main_axis_alignment(MainAxisAlignment::End)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(ChildView::new(&self.cancel_button).finish())
            .with_child(
                Container::new(ChildView::new(&self.save_button).finish())
                    .with_margin_left(12.)
                    .finish(),
            )
            .finish();
        // The form scrolls; the button row stays pinned at the bottom so long
        // lists never push Save off-screen.
        let theme = appearance.theme();
        let scrollable_content = ClippedScrollable::vertical(
            self.scroll_state.clone(),
            column.finish(),
            ScrollbarWidth::Custom(4.),
            theme.nonactive_ui_text_color().into(),
            theme.active_ui_text_color().into(),
            warpui::elements::Fill::None,
        )
        .with_overlayed_scrollbar()
        .finish();

        // Attach every open dropdown popup at the outermost Stack level so it
        // paints on top of all form content.
        let mut outer_stack = Stack::new();
        outer_stack.add_child(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_child(Shrinkable::new(1., scrollable_content).finish())
                .with_child(
                    Container::new(buttons_row)
                        .with_margin_top(16.)
                        .with_uniform_padding(12.)
                        .finish(),
                )
                .finish(),
        );
        for dropdown in [
            &self.base_model_dropdown,
            &self.apply_code_diffs_dropdown,
            &self.read_files_dropdown,
            &self.execute_commands_dropdown,
            &self.write_to_pty_dropdown,
            &self.mcp_permissions_dropdown,
            &self.ask_user_question_dropdown,
            &self.run_agents_dropdown,
        ] {
            if let Some((popup, positioning)) = dropdown.as_ref(app).render_menu_as_overlay() {
                outer_stack.add_positioned_overlay_child(popup, positioning);
            }
        }
        outer_stack.finish()
    }
}

impl TypedActionView for ExecutionProfileEditorModal {
    type Action = ExecutionProfileEditorAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            ExecutionProfileEditorAction::SetBaseModel(id) => {
                self.profile.base_model = id.clone();
            }
            ExecutionProfileEditorAction::SetApplyCodeDiffs(value) => {
                self.profile.apply_code_diffs = *value;
            }
            ExecutionProfileEditorAction::SetReadFiles(value) => {
                self.profile.read_files = *value;
            }
            ExecutionProfileEditorAction::SetExecuteCommands(value) => {
                self.profile.execute_commands = *value;
            }
            ExecutionProfileEditorAction::SetWriteToPty(value) => {
                self.profile.write_to_pty = *value;
            }
            ExecutionProfileEditorAction::SetMcpPermissions(value) => {
                self.profile.mcp_permissions = *value;
            }
            ExecutionProfileEditorAction::SetAskUserQuestion(value) => {
                self.profile.ask_user_question = *value;
            }
            ExecutionProfileEditorAction::SetRunAgents(value) => {
                self.profile.run_agents = *value;
            }
            ExecutionProfileEditorAction::AddCommandAllowlist => {
                if let Some(predicate) = self.take_command_input(&self.command_allowlist_input, ctx)
                {
                    self.profile.command_allowlist.push(predicate);
                    self.sync_list_buttons(ctx);
                }
            }
            ExecutionProfileEditorAction::AddCommandDenylist => {
                if let Some(predicate) = self.take_command_input(&self.command_denylist_input, ctx)
                {
                    self.profile.command_denylist.push(predicate);
                    self.sync_list_buttons(ctx);
                }
            }
            ExecutionProfileEditorAction::AddDirectory => {
                let path = self
                    .directory_input
                    .as_ref(ctx)
                    .buffer_text(ctx)
                    .trim()
                    .to_string();
                if !path.is_empty() {
                    self.profile
                        .directory_allowlist
                        .push(std::path::PathBuf::from(path));
                    self.directory_input.update(ctx, |editor, ctx| {
                        editor.set_buffer_text("", ctx);
                    });
                    self.sync_list_buttons(ctx);
                }
            }
            ExecutionProfileEditorAction::RemoveCommandAllowlist(index) => {
                if *index < self.profile.command_allowlist.len() {
                    self.profile.command_allowlist.remove(*index);
                    self.sync_list_buttons(ctx);
                }
            }
            ExecutionProfileEditorAction::RemoveCommandDenylist(index) => {
                if *index < self.profile.command_denylist.len() {
                    self.profile.command_denylist.remove(*index);
                    self.sync_list_buttons(ctx);
                }
            }
            ExecutionProfileEditorAction::RemoveDirectory(index) => {
                if *index < self.profile.directory_allowlist.len() {
                    self.profile.directory_allowlist.remove(*index);
                    self.sync_list_buttons(ctx);
                }
            }
            ExecutionProfileEditorAction::Save => {
                self.profile.name = self
                    .name_editor
                    .as_ref(ctx)
                    .buffer_text(ctx)
                    .trim()
                    .to_string();
                if self.profile.name.is_empty() {
                    self.profile.name =
                        warp_i18n::t!("settings-ai-execution-profile-default-tag").to_string();
                }
                self.profile.context_window_limit = self
                    .context_window_editor
                    .as_ref(ctx)
                    .buffer_text(ctx)
                    .trim()
                    .parse::<u32>()
                    .ok();
                ctx.emit(ExecutionProfileEditorEvent::Save(
                    self.profile_id.clone(),
                    self.profile.clone(),
                ));
            }
            ExecutionProfileEditorAction::Cancel => {
                ctx.emit(ExecutionProfileEditorEvent::Close);
            }
        }
        ctx.notify();
    }
}
