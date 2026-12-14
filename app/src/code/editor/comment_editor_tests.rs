use std::sync::Arc;

use warp_core::ui::appearance::Appearance;
use warpui::platform::WindowStyle;
use warpui::{App, SingletonEntity, ViewHandle};

use crate::auth::AuthStateProvider;
use crate::editor::{EditorOptions, EditorView, InteractionState, TextOptions};
use crate::server::server_api::workspace::MockWorkspaceClient;
use crate::settings_view::keybindings::KeybindingChangedNotifier;
use crate::test_util::settings::initialize_settings_for_tests;
use crate::vim_registers::VimRegisters;
use crate::workspace::ToastStack;
use crate::workspace::sync_inputs::SyncedInputState;
use crate::workspaces::user_workspaces::UserWorkspaces;

/// Initialize the singletons the comment editor's `EditorView` depends on.
fn initialize_editor_app(app: &mut App) {
    initialize_settings_for_tests(app);
    app.add_singleton_model(|_| Appearance::mock());
    app.add_singleton_model(|_| ToastStack);
    app.add_singleton_model(|_| SyncedInputState::mock());
    app.add_singleton_model(|_| VimRegisters::new());
    app.add_singleton_model(|_| KeybindingChangedNotifier::mock());
    app.add_singleton_model(|_| AuthStateProvider::new_for_test());
    let workspace_client_mock = Arc::new(MockWorkspaceClient::new());
    app.add_singleton_model(|ctx| UserWorkspaces::mock(workspace_client_mock.clone(), vec![], ctx));
}

fn create_editable_test_editor(
    app: &mut App,
    initial_content: Option<&str>,
) -> ViewHandle<EditorView> {
    initialize_editor_app(app);
    let content = initial_content.map(|s| s.to_string());
    let (_, editor) = app.add_window(WindowStyle::NotStealFocus, |ctx| {
        let text_options = TextOptions::ui_text(None, &Appearance::as_ref(ctx));
        let options = EditorOptions {
            text: text_options,
            autogrow: true,
            soft_wrap: true,
            ..Default::default()
        };
        let mut editor = EditorView::new(options, ctx);
        if let Some(content) = content.as_deref() {
            editor.set_buffer_text(content, ctx);
        }
        editor
    });
    editor
}

#[test]
fn test_editable_comment_editor_round_trips_buffer_text() {
    App::test((), |mut app| async move {
        let editor = create_editable_test_editor(&mut app, None);

        editor.read(&app, |editor, ctx| {
            assert!(editor.is_empty(ctx));
            assert_eq!(editor.interaction_state(ctx), InteractionState::Editable);
        });

        editor.update(&mut app, |editor, ctx| {
            editor.set_buffer_text("hello from the comment editor", ctx);
        });

        editor.read(&app, |editor, ctx| {
            assert!(!editor.is_empty(ctx));
            assert_eq!(editor.buffer_text(ctx), "hello from the comment editor");
        });

        editor.update(&mut app, |editor, ctx| {
            editor.set_buffer_text("", ctx);
        });

        editor.read(&app, |editor, ctx| {
            assert!(editor.is_empty(ctx));
        });
    });
}

#[test]
fn test_editable_comment_editor_initial_content_is_loaded() {
    App::test((), |mut app| async move {
        let editor = create_editable_test_editor(&mut app, Some("initial draft"));
        editor.read(&app, |editor, ctx| {
            assert_eq!(editor.buffer_text(ctx), "initial draft");
        });
    });
}

#[test]
fn test_readonly_comment_editor_keeps_content_and_is_selectable() {
    App::test((), |mut app| async move {
        initialize_editor_app(&mut app);
        let (_, editor) = app.add_window(WindowStyle::NotStealFocus, |ctx| {
            let text_options = TextOptions::ui_text(None, &Appearance::as_ref(ctx));
            let options = EditorOptions {
                text: text_options,
                autogrow: true,
                soft_wrap: true,
                ..Default::default()
            };
            let mut editor = EditorView::new(options, ctx);
            editor.set_buffer_text("```rust\nfn main() {}\n```", ctx);
            editor.set_interaction_state(InteractionState::Selectable, ctx);
            editor
        });

        editor.read(&app, |editor, ctx| {
            assert_eq!(editor.buffer_text(ctx), "```rust\nfn main() {}\n```");
            assert_eq!(editor.interaction_state(ctx), InteractionState::Selectable);
        });
    });
}
