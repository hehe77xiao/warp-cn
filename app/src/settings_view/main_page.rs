use pathfinder_color::ColorU;
use warp_core::channel::ChannelState;
use warp_core::context_flag::ContextFlag;
use warp_errors::report_error;
#[cfg(not(target_family = "wasm"))]
use warp_server_client::iap::{IapCredentialsState, IapManager, IapManagerEvent};
use warpui::elements::{
    Align, Container, CrossAxisAlignment, Element, Empty, Flex, MouseStateHandle, ParentElement,
    Shrinkable, Text,
};
use warpui::platform::Cursor;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Entity, ModelHandle, SingletonEntity, TypedActionView, View, ViewContext,
    ViewHandle,
};

use super::SettingsSection;
use super::settings_page::{
    MatchData, PageTitle, PageType, SettingsPageMeta, SettingsPageViewHandle, SettingsWidget,
};
use crate::appearance::Appearance;
use crate::autoupdate::{self, AutoupdateStage};
use crate::github_update::{self, GithubUpdateState, InstallableRelease};
use crate::workspace::WorkspaceAction;

const REGULAR_TEXT_FONT_SIZE: f32 = 12.;
const VERTICAL_MARGIN: f32 = 24.;
#[derive(Debug, Clone)]
pub enum MainPageAction {
    Relaunch,
    DownloadUpdate,
    CheckForUpdate,
    CheckGithubUpdate,
    InstallGithubUpdate(InstallableRelease),
    OpenUrl(String),
    #[cfg(not(target_family = "wasm"))]
    RefreshIapCredentials,
}

#[derive(Clone, Copy)]
pub enum MainSettingsPageEvent {
    CheckForUpdate,
}

pub struct MainSettingsPageView {
    page: PageType<Self>,
}

impl Entity for MainSettingsPageView {
    type Event = MainSettingsPageEvent;
}

impl TypedActionView for MainSettingsPageView {
    type Action = MainPageAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            MainPageAction::Relaunch => {
                autoupdate::initiate_relaunch_for_update(ctx);
            }
            MainPageAction::DownloadUpdate => {
                autoupdate::manually_download_new_version(ctx);
            }
            MainPageAction::CheckForUpdate => {
                ctx.emit(MainSettingsPageEvent::CheckForUpdate);
                ctx.notify();
            }
            MainPageAction::CheckGithubUpdate => {
                GithubUpdateState::trigger_check(ctx, true);
            }
            MainPageAction::InstallGithubUpdate(target) => {
                GithubUpdateState::trigger_install(ctx, target.clone());
            }
            MainPageAction::OpenUrl(url) => {
                ctx.open_url(url);
            }
            #[cfg(not(target_family = "wasm"))]
            MainPageAction::RefreshIapCredentials => {
                IapManager::handle(ctx).update(ctx, |manager, ctx| manager.start_refresh(ctx));
                ctx.notify();
            }
        }
    }
}

impl View for MainSettingsPageView {
    fn ui_name() -> &'static str {
        "MainSettingsPage"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        self.page.render(self, app)
    }
}

impl MainSettingsPageView {
    pub fn new(ctx: &mut ViewContext<MainSettingsPageView>) -> Self {
        let github_update_state_handle = GithubUpdateState::handle(ctx);
        ctx.observe(
            &github_update_state_handle,
            Self::handle_github_update_state_change,
        );

        let mut widgets: Vec<Box<dyn SettingsWidget<View = Self>>> = vec![];

        #[cfg(not(target_family = "wasm"))]
        if IapManager::as_ref(ctx).is_enabled() {
            widgets.push(Box::new(IapCredentialsWidget::default()));
            let iap_manager_handle = IapManager::handle(ctx);
            ctx.subscribe_to_model(&iap_manager_handle, |_, _, e, ctx| {
                if matches!(e, IapManagerEvent::StateChanged) {
                    ctx.notify();
                }
            })
        }

        // Fork uses the minisign-verified GitHub-release updater instead of
        // upstream's `VersionInfoWidget`; `GithubVersionInfoWidget` resolves
        // its own version string, so it is always registered.
        widgets.push(Box::new(GithubVersionInfoWidget::default()));

        let page = PageType::new_uncategorized(
            widgets,
            Some(PageTitle::new(warp_i18n::t_static!(
                "settings-account-title"
            ))),
        );

        MainSettingsPageView { page }
    }

    fn handle_github_update_state_change(
        &mut self,
        _: ModelHandle<GithubUpdateState>,
        ctx: &mut ViewContext<Self>,
    ) {
        ctx.notify();
    }
}

// Retained for upstream-merge compatibility. The fork uses
// `GithubVersionInfoWidget` instead; this widget is no longer registered.
#[allow(dead_code)]
#[derive(Default)]
struct VersionInfoWidget {
    copy_version_button_mouse_state: MouseStateHandle,
    version_info_cta_link_mouse_state: MouseStateHandle,
}

#[allow(dead_code)]
impl VersionInfoWidget {
    fn render_version_info(
        &self,
        version: &'static str,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let faded_text_color = appearance
            .theme()
            .active_ui_text_color()
            .with_opacity(60)
            .into();
        struct StatusContent {
            text: String,
            color: ColorU,
        }
        struct CallToActionContent {
            text: String,
            action: MainPageAction,
        }

        let (status_content, call_to_action_content) =
            if ContextFlag::PromptForVersionUpdates.is_enabled() {
                let ansi_red: ColorU = appearance.theme().terminal_colors().bright.red.into();
                match autoupdate::get_update_state(app) {
                    AutoupdateStage::NoUpdateAvailable => (
                        Some(StatusContent {
                            text: warp_i18n::t!("settings-account-up-to-date"),
                            color: faded_text_color,
                        }),
                        Some(CallToActionContent {
                            text: warp_i18n::t!("settings-account-check-for-updates"),
                            action: MainPageAction::CheckForUpdate,
                        }),
                    ),
                    AutoupdateStage::CheckingForUpdate => (
                        Some(StatusContent {
                            text: warp_i18n::t!("settings-account-checking-for-update"),
                            color: faded_text_color,
                        }),
                        None,
                    ),
                    AutoupdateStage::DownloadingUpdate => (
                        Some(StatusContent {
                            text: warp_i18n::t!("settings-account-downloading-update"),
                            color: faded_text_color,
                        }),
                        None,
                    ),
                    AutoupdateStage::UpdateReady { .. } => (
                        Some(StatusContent {
                            text: warp_i18n::t!("settings-account-update-available"),
                            color: ansi_red,
                        }),
                        Some(CallToActionContent {
                            text: warp_i18n::t!("settings-account-relaunch-warp"),
                            action: MainPageAction::Relaunch,
                        }),
                    ),
                    AutoupdateStage::Updating { .. } => (
                        Some(StatusContent {
                            text: warp_i18n::t!("settings-account-updating"),
                            color: faded_text_color,
                        }),
                        None,
                    ),
                    AutoupdateStage::UpdatedPendingRestart { .. } => (
                        Some(StatusContent {
                            text: warp_i18n::t!("settings-account-installed-update"),
                            color: faded_text_color,
                        }),
                        Some(CallToActionContent {
                            text: warp_i18n::t!("settings-account-relaunch-warp"),
                            action: MainPageAction::Relaunch,
                        }),
                    ),
                    AutoupdateStage::UnableToUpdateToNewVersion { .. } => (
                        Some(StatusContent {
                            text: warp_i18n::t!("settings-account-update-cannot-install"),
                            color: ansi_red,
                        }),
                        Some(CallToActionContent {
                            text: warp_i18n::t!("settings-account-update-warp-manually"),
                            // note: the handler for this action is a no-op
                            action: MainPageAction::DownloadUpdate,
                        }),
                    ),
                    AutoupdateStage::UnableToLaunchNewVersion { .. } => (
                        Some(StatusContent {
                            text: warp_i18n::t!("settings-account-update-cannot-launch"),
                            color: ansi_red,
                        }),
                        Some(CallToActionContent {
                            text: warp_i18n::t!("settings-account-update-warp-manually"),
                            // note: the handler for this action is a no-op
                            action: MainPageAction::DownloadUpdate,
                        }),
                    ),
                }
            } else {
                (None, None)
            };

        let mut first_row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Start)
            .with_child(
                Shrinkable::new(
                    1.0,
                    Align::new(
                        Text::new_inline(
                            warp_i18n::t!("settings-account-version"),
                            appearance.ui_font_family(),
                            REGULAR_TEXT_FONT_SIZE,
                        )
                        .with_color(faded_text_color)
                        .finish(),
                    )
                    .left()
                    .finish(),
                )
                .finish(),
            );
        if let Some(call_to_action_content) = call_to_action_content {
            first_row.add_child(
                appearance
                    .ui_builder()
                    .link(
                        call_to_action_content.text.into(),
                        None,
                        Some(Box::new(move |ctx| {
                            ctx.dispatch_typed_action(call_to_action_content.action.clone());
                        })),
                        self.version_info_cta_link_mouse_state.clone(),
                    )
                    .soft_wrap(false)
                    .build()
                    .finish(),
            );
        }

        let mut second_row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Start)
            .with_child(
                Shrinkable::new(
                    1.0,
                    Align::new(
                        Flex::row()
                            .with_cross_axis_alignment(CrossAxisAlignment::Start)
                            .with_child(
                                appearance
                                    .ui_builder()
                                    .copy_button(16., self.copy_version_button_mouse_state.clone())
                                    .build()
                                    .with_cursor(Cursor::PointingHand)
                                    .on_click(move |ctx, _, _| {
                                        ctx.dispatch_typed_action(WorkspaceAction::CopyVersion(
                                            version,
                                        ));
                                    })
                                    .finish(),
                            )
                            .with_child(
                                Container::new(
                                    Text::new_inline(
                                        version.to_string(),
                                        appearance.ui_font_family(),
                                        REGULAR_TEXT_FONT_SIZE,
                                    )
                                    .with_color(appearance.theme().active_ui_text_color().into())
                                    .finish(),
                                )
                                .with_margin_left(8.)
                                .finish(),
                            )
                            .finish(),
                    )
                    .left()
                    .finish(),
                )
                .finish(),
            );
        if let Some(status_content) = status_content {
            second_row.add_child(
                Text::new_inline(
                    status_content.text.to_string(),
                    appearance.ui_font_family(),
                    REGULAR_TEXT_FONT_SIZE,
                )
                .with_color(status_content.color)
                .finish(),
            );
        }

        let mut version_info = Flex::column();
        version_info.add_child(first_row.finish());
        version_info.add_child(
            Container::new(second_row.finish())
                .with_margin_top(5.)
                .finish(),
        );
        version_info.finish()
    }
}

impl SettingsWidget for VersionInfoWidget {
    type View = MainSettingsPageView;

    fn search_terms(&self) -> &str {
        "version update"
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        if let Some(version) = ChannelState::app_version() {
            Container::new(self.render_version_info(version, appearance, app))
                .with_margin_top(VERTICAL_MARGIN)
                .finish()
        } else {
            report_error!("Shouldn't render VersionInfoWidget without GIT_RELEASE_TAG");
            Empty::new().finish()
        }
    }
}

#[derive(Default)]
struct GithubVersionInfoWidget {
    copy_version_button_mouse_state: MouseStateHandle,
    version_info_cta_link_mouse_state: MouseStateHandle,
}

impl GithubVersionInfoWidget {
    fn render_version_info(
        &self,
        version: &'static str,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let faded_text_color = appearance
            .theme()
            .active_ui_text_color()
            .with_opacity(60)
            .into();
        let ansi_red: ColorU = appearance.theme().terminal_colors().bright.red.into();

        struct StatusContent {
            text: String,
            color: ColorU,
        }
        struct CallToActionContent {
            text: String,
            action: MainPageAction,
        }

        let (status_content, call_to_action_content) = match GithubUpdateState::as_ref(app) {
            GithubUpdateState::Idle => (
                None,
                Some(CallToActionContent {
                    text: warp_i18n::t!("settings-account-check-for-updates"),
                    action: MainPageAction::CheckGithubUpdate,
                }),
            ),
            GithubUpdateState::Checking => (
                Some(StatusContent {
                    text: warp_i18n::t!("settings-account-checking-for-update"),
                    color: faded_text_color,
                }),
                None,
            ),
            GithubUpdateState::UpToDate => (
                Some(StatusContent {
                    text: warp_i18n::t!("settings-account-up-to-date"),
                    color: faded_text_color,
                }),
                Some(CallToActionContent {
                    text: warp_i18n::t!("settings-account-check-for-updates"),
                    action: MainPageAction::CheckGithubUpdate,
                }),
            ),
            GithubUpdateState::UpdateAvailable {
                tag,
                html_url,
                installable,
            } => (
                Some(StatusContent {
                    text: warp_i18n::t!(
                        "settings-account-update-available-version",
                        version = tag.clone()
                    ),
                    color: ansi_red,
                }),
                // If the release ships a signed tarball and this build has a
                // baked pubkey, surface the in-app installer; otherwise fall
                // back to the browser link so users can still upgrade by
                // hand.
                Some(match installable.clone() {
                    Some(target) => CallToActionContent {
                        text: warp_i18n::t!("settings-account-download-and-install"),
                        action: MainPageAction::InstallGithubUpdate(target),
                    },
                    None => CallToActionContent {
                        text: warp_i18n::t!("settings-account-open-on-github"),
                        action: MainPageAction::OpenUrl(html_url.clone()),
                    },
                }),
            ),
            GithubUpdateState::Downloading {
                tag,
                downloaded_bytes,
                total_bytes,
            } => {
                let percent_str = match total_bytes {
                    Some(total) if *total > 0 => {
                        let pct = ((*downloaded_bytes).saturating_mul(100) / *total).min(100);
                        format!(" ({pct}%)")
                    }
                    _ => String::new(),
                };
                (
                    Some(StatusContent {
                        text: warp_i18n::t!(
                            "settings-account-downloading-update",
                            version = tag.clone(),
                            percent = percent_str,
                        ),
                        color: faded_text_color,
                    }),
                    None,
                )
            }
            GithubUpdateState::Installing { tag } => (
                Some(StatusContent {
                    text: warp_i18n::t!(
                        "settings-account-installing-update",
                        version = tag.clone()
                    ),
                    color: faded_text_color,
                }),
                None,
            ),
            GithubUpdateState::Error => (
                Some(StatusContent {
                    text: warp_i18n::t!("settings-account-update-check-failed"),
                    color: ansi_red,
                }),
                Some(CallToActionContent {
                    text: warp_i18n::t!("settings-account-check-for-updates"),
                    action: MainPageAction::CheckGithubUpdate,
                }),
            ),
        };

        let mut first_row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Start)
            .with_child(
                Shrinkable::new(
                    1.0,
                    Align::new(
                        Text::new_inline(
                            warp_i18n::t!("settings-account-version"),
                            appearance.ui_font_family(),
                            REGULAR_TEXT_FONT_SIZE,
                        )
                        .with_color(faded_text_color)
                        .finish(),
                    )
                    .left()
                    .finish(),
                )
                .finish(),
            );
        if let Some(call_to_action_content) = call_to_action_content {
            first_row.add_child(
                appearance
                    .ui_builder()
                    .link(
                        call_to_action_content.text.into(),
                        None,
                        Some(Box::new(move |ctx| {
                            ctx.dispatch_typed_action(call_to_action_content.action.clone());
                        })),
                        self.version_info_cta_link_mouse_state.clone(),
                    )
                    .soft_wrap(false)
                    .build()
                    .finish(),
            );
        }

        let mut second_row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Start)
            .with_child(
                Shrinkable::new(
                    1.0,
                    Align::new(
                        Flex::row()
                            .with_cross_axis_alignment(CrossAxisAlignment::Start)
                            .with_child(
                                appearance
                                    .ui_builder()
                                    .copy_button(16., self.copy_version_button_mouse_state.clone())
                                    .build()
                                    .with_cursor(Cursor::PointingHand)
                                    .on_click(move |ctx, _, _| {
                                        ctx.dispatch_typed_action(WorkspaceAction::CopyVersion(
                                            version,
                                        ));
                                    })
                                    .finish(),
                            )
                            .with_child(
                                Container::new(
                                    Text::new_inline(
                                        version.to_string(),
                                        appearance.ui_font_family(),
                                        REGULAR_TEXT_FONT_SIZE,
                                    )
                                    .with_color(appearance.theme().active_ui_text_color().into())
                                    .finish(),
                                )
                                .with_margin_left(8.)
                                .finish(),
                            )
                            .finish(),
                    )
                    .left()
                    .finish(),
                )
                .finish(),
            );
        // Group status text + last-checked timestamp into a single right-
        // hand column so they share the same Shrinkable constraint as the
        // version row above. Putting last-checked outside this column
        // would strand it on the far left when status_content wraps.
        // `CrossAxisAlignment::End` keeps the shorter of the two rows flush
        // against the right edge of the panel; default Start would left-align
        // last-checked under a wider status_content.
        let mut right_column = Flex::column().with_cross_axis_alignment(CrossAxisAlignment::End);
        let mut right_has_content = false;
        if let Some(status_content) = status_content {
            right_column.add_child(
                Text::new_inline(
                    status_content.text.to_string(),
                    appearance.ui_font_family(),
                    REGULAR_TEXT_FONT_SIZE,
                )
                .with_color(status_content.color)
                .finish(),
            );
            right_has_content = true;
        }
        if let Some(at_secs) = github_update::last_check_at_secs(app) {
            // chrono::Local renders in the user's wall-clock zone. Skip
            // the row on out-of-range timestamps (only reachable from a
            // corrupt cache); `i64::try_from` rather than `as` so a
            // wrap-around can't yield a valid-looking past timestamp.
            use chrono::TimeZone as _;
            if let Some(dt) = i64::try_from(at_secs)
                .ok()
                .and_then(|secs| chrono::Local.timestamp_opt(secs, 0).single())
            {
                let formatted = dt.format("%Y-%m-%d %H:%M").to_string();
                let line = warp_i18n::t!("settings-account-update-last-checked", time = formatted,);
                let mut container = Container::new(
                    Text::new_inline(line, appearance.ui_font_family(), REGULAR_TEXT_FONT_SIZE)
                        .with_color(faded_text_color)
                        .finish(),
                );
                if right_has_content {
                    container = container.with_margin_top(3.);
                }
                right_column.add_child(container.finish());
                right_has_content = true;
            }
        }
        if right_has_content {
            second_row.add_child(right_column.finish());
        }

        let mut version_info = Flex::column();
        version_info.add_child(first_row.finish());
        version_info.add_child(
            Container::new(second_row.finish())
                .with_margin_top(5.)
                .finish(),
        );
        version_info.finish()
    }
}

impl SettingsWidget for GithubVersionInfoWidget {
    type View = MainSettingsPageView;

    fn search_terms(&self) -> &str {
        "version update github"
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let version: &str = ChannelState::app_version()
            .or(option_env!("GIT_RELEASE_TAG"))
            .unwrap_or(concat!(env!("CARGO_PKG_VERSION"), "-dev"));
        Container::new(self.render_version_info(version, appearance, app))
            .with_margin_top(VERTICAL_MARGIN)
            .finish()
    }
}

/// Widget displaying IAP credential state and a refresh button. Only
/// visible on staging channels where IAP is active.
#[cfg(not(target_family = "wasm"))]
#[derive(Default)]
struct IapCredentialsWidget {
    refresh_button_mouse_state: MouseStateHandle,
}

#[cfg(not(target_family = "wasm"))]
impl SettingsWidget for IapCredentialsWidget {
    type View = MainSettingsPageView;

    fn search_terms(&self) -> &str {
        "iap staging gcloud proxy credentials"
    }

    fn render(
        &self,
        _view: &Self::View,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        // `is_enabled()` gates widget registration in `MainSettingsPageView::new`,
        // so `state()` should be `Some` here; bail out defensively though.
        let Some(state) = IapManager::as_ref(app).state() else {
            return Empty::new().finish();
        };
        let ansi_red: ColorU = appearance.theme().terminal_colors().bright.red.into();
        let disabled: ColorU = appearance.theme().disabled_ui_text_color().into();
        let active: ColorU = appearance.theme().active_ui_text_color().into();
        let (status_text, status_color): (String, ColorU) = match &state {
            IapCredentialsState::Missing => ("Not yet loaded".to_string(), disabled),
            IapCredentialsState::Refreshing { .. } => ("Refreshing…".to_string(), active),
            IapCredentialsState::Loaded(cached) => {
                let remaining = cached
                    .expires_at
                    .saturating_duration_since(instant::Instant::now());
                let mins = remaining.as_secs() / 60;
                (format!("Loaded (refreshes in ~{mins}m)"), active)
            }
            IapCredentialsState::Failed { message, .. } => (format!("Failed: {message}"), ansi_red),
        };

        let is_refreshing = matches!(state, IapCredentialsState::Refreshing { .. });

        let label = Align::new(
            Text::new_inline(
                "Staging IAP credentials".to_string(),
                appearance.ui_font_family(),
                REGULAR_TEXT_FONT_SIZE,
            )
            .with_color(appearance.theme().active_ui_text_color().into())
            .finish(),
        )
        .left()
        .finish();

        let status = Container::new(
            appearance
                .ui_builder()
                .paragraph(status_text)
                .with_style(UiComponentStyles {
                    font_color: Some(status_color),
                    font_size: Some(REGULAR_TEXT_FONT_SIZE),
                    ..Default::default()
                })
                .build()
                .finish(),
        )
        .with_margin_top(4.)
        .finish();

        let refresh_button = appearance
            .ui_builder()
            .button(
                ButtonVariant::Secondary,
                self.refresh_button_mouse_state.clone(),
            )
            .with_text_label(if is_refreshing {
                "Refreshing…".into()
            } else {
                "Refresh".into()
            })
            .with_style(UiComponentStyles {
                font_size: Some(12.),
                padding: Some(Coords::uniform(6.).left(16.).right(16.)),
                ..Default::default()
            })
            .build()
            .on_click(|ctx, _, _| {
                ctx.dispatch_typed_action(MainPageAction::RefreshIapCredentials);
            })
            .finish();

        let button_row = Container::new(Align::new(refresh_button).left().finish())
            .with_margin_top(8.)
            .finish();

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Start)
                .with_child(label)
                .with_child(status)
                .with_child(button_row)
                .finish(),
        )
        .with_margin_top(VERTICAL_MARGIN)
        .finish()
    }
}

impl SettingsPageMeta for MainSettingsPageView {
    fn section() -> SettingsSection {
        SettingsSection::Account
    }

    fn should_render(&self, _ctx: &AppContext) -> bool {
        true
    }

    fn update_filter(&mut self, query: &str, ctx: &mut ViewContext<Self>) -> MatchData {
        self.page.update_filter(query, ctx)
    }

    fn scroll_to_widget(&mut self, widget_id: &'static str) {
        self.page.scroll_to_widget(widget_id)
    }

    fn clear_highlighted_widget(&mut self) {
        self.page.clear_highlighted_widget();
    }
}

impl From<ViewHandle<MainSettingsPageView>> for SettingsPageViewHandle {
    fn from(view_handle: ViewHandle<MainSettingsPageView>) -> Self {
        SettingsPageViewHandle::Main(view_handle)
    }
}
