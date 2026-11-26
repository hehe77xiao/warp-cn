use typed_path::TypedPathBuf;
use warp_completer::meta::SpannedItem;
use warp_completer::parsers::ParsedToken;
use warp_completer::signatures::CommandRegistry;
use warpui::App;

use super::*;
use crate::completer::SessionContext;
use crate::terminal::model::session::command_executor::testing::TestCommandExecutor;
use crate::terminal::model::session::{Session, SessionInfo};

#[test]
fn test_find_autosuggestion_from_history_same_directory() {
    let history_entries = [
        HistoryEntry::with_pwd_and_exit_code("cd Dotfiles", "/Users/tadej", 0),
        HistoryEntry::with_pwd_and_exit_code("cd Documents", "/Users/tadej", 0),
        HistoryEntry::command_only("cd Pictures"),
        HistoryEntry::with_pwd_and_exit_code("cd Downloads", "/Users/tadej/dev", 0),
    ];

    // We should return the most recent command from history that starts with the
    // buffer text and was executed in the current working directory.
    let autosuggestions = find_potential_autosuggestions_from_history(
        history_entries.iter(),
        "cd D",
        Some("/Users/tadej"),
    )
    .into_iter()
    .map(|history_entry| history_entry.command)
    .collect_vec();

    assert_eq!(
        autosuggestions,
        vec![
            "cd Documents".to_owned(),
            "cd Dotfiles".to_owned(),
            "cd Downloads".to_owned(),
        ]
    );
}

#[test]
fn test_find_autosuggestion_from_history_error_exit_code() {
    let history_entries = [
        HistoryEntry::with_pwd_and_exit_code("cd Dotfiles", "/Users/tadej", 0),
        HistoryEntry::with_pwd_and_exit_code("cd Documents", "/Users/tadej", 1),
        HistoryEntry::command_only("cd Pictures"),
        HistoryEntry::with_pwd_and_exit_code("cd Downloads", "/Users/tadej/dev", 0),
    ];

    // We want to return failed commands in case the user wants to run it again.
    let autosuggestions = find_potential_autosuggestions_from_history(
        history_entries.iter(),
        "cd D",
        Some("/Users/tadej"),
    )
    .into_iter()
    .map(|history_entry| history_entry.command)
    .collect_vec();

    assert_eq!(
        autosuggestions,
        vec![
            "cd Documents".to_owned(),
            "cd Dotfiles".to_owned(),
            "cd Downloads".to_owned(),
        ]
    );
}

#[test]
fn test_find_autosuggestion_from_history_no_working_dir() {
    let history_entries = [
        HistoryEntry::with_pwd_and_exit_code("cd Dotfiles", "/Users/tadej", 0),
        HistoryEntry::command_only("cd Pictures"),
        HistoryEntry::with_pwd_and_exit_code("cd Downloads", "/Users/tadej/dev", 0),
    ];

    // No working directory, so return the first successful command.
    let autosuggestions =
        find_potential_autosuggestions_from_history(history_entries.iter(), "cd D", None)
            .into_iter()
            .map(|history_entry| history_entry.command)
            .collect_vec();

    assert_eq!(
        autosuggestions,
        vec!["cd Downloads".to_owned(), "cd Dotfiles".to_owned(),]
    );
}

#[test]
fn test_find_autosuggestion_from_history_different_directory() {
    let history_entries = [
        HistoryEntry::with_pwd_and_exit_code("cd Dotfiles", "/Users/tadej", 0),
        HistoryEntry::with_pwd_and_exit_code("cd Documents", "/Users/tadej", 0),
        HistoryEntry::command_only("cd Pictures"),
        HistoryEntry::with_pwd_and_exit_code("cd Downloads", "/Users/tadej/dev", 0),
    ];

    // There are no commands in history that were executed in the current directory,
    // So we return the most recent command that starts with the buffer text.
    let autosuggestions = find_potential_autosuggestions_from_history(
        history_entries.iter(),
        "cd D",
        Some("/Users/jonas"),
    )
    .into_iter()
    .map(|history_entry| history_entry.command)
    .collect_vec();

    assert_eq!(
        autosuggestions,
        vec![
            "cd Downloads".to_owned(),
            "cd Documents".to_owned(),
            "cd Dotfiles".to_owned(),
        ]
    );

    // There isn't a current working directory, so return the most recent command that
    // starts with the buffer text.
    let autosuggestions =
        find_potential_autosuggestions_from_history(history_entries.iter(), "cd D", None)
            .into_iter()
            .map(|history_entry| history_entry.command)
            .collect_vec();

    assert_eq!(
        autosuggestions,
        vec![
            "cd Downloads".to_owned(),
            "cd Documents".to_owned(),
            "cd Dotfiles".to_owned(),
        ]
    );
}

#[test]
fn test_find_autosuggestion_from_history_no_matching_commands() {
    let history_entries = [
        HistoryEntry::with_pwd_and_exit_code("cd Dotfiles", "/Users/tadej", 0),
        HistoryEntry::with_pwd_and_exit_code("cd Documents", "/Users/tadej", 0),
        HistoryEntry::command_only("cd Pictures"),
        HistoryEntry::with_pwd_and_exit_code("cd Downloads", "/Users/tadej/dev", 0),
    ];

    let autosuggestions = find_potential_autosuggestions_from_history(
        history_entries.iter(),
        "cd Z",
        Some("/Users/jonas"),
    );

    assert_eq!(autosuggestions, vec![]);
}

#[test]
fn test_find_autosuggestion_from_history_matches_command_with_no_pwd() {
    let history_entries = [
        HistoryEntry::with_pwd_and_exit_code("cd Dotfiles", "/Users/tadej", 0),
        HistoryEntry::with_pwd_and_exit_code("cd Documents", "/Users/tadej", 0),
        HistoryEntry::command_only("cd Pictures"),
        HistoryEntry::with_pwd_and_exit_code("cd Downloads", "/Users/tadej/dev", 0),
    ];

    let autosuggestions = find_potential_autosuggestions_from_history(
        history_entries.iter(),
        "cd P",
        Some("/Users/tadej"),
    )
    .into_iter()
    .map(|history_entry| history_entry.command)
    .collect_vec();

    assert_eq!(autosuggestions, vec!["cd Pictures".to_owned()]);
}

#[test]
fn test_find_autosuggestion_from_history_with_no_pwd_and_no_working_directory() {
    let history_entries = [
        HistoryEntry::with_pwd_and_exit_code("cd Dotfiles", "/Users/tadej", 0),
        HistoryEntry::command_only("cd Documents"),
        HistoryEntry::with_pwd_and_exit_code("cd Downloads", "/Users/tadej", 0),
    ];

    // When no working directory is passed, it shouldn't consider a command with
    // no pwd to be executed in the "same" directory and prioritize it.
    let autosuggestions =
        find_potential_autosuggestions_from_history(history_entries.iter(), "cd D", None)
            .into_iter()
            .map(|history_entry| history_entry.command)
            .collect_vec();

    assert_eq!(
        autosuggestions,
        vec![
            "cd Downloads".to_owned(),
            "cd Documents".to_owned(),
            "cd Dotfiles".to_owned()
        ]
    );
}

fn test_session_context(cwd: TypedPathBuf, app: &App) -> SessionContext {
    let session = Session::new(
        SessionInfo::new_for_test(),
        Arc::new(TestCommandExecutor::default()),
    );
    app.read(|ctx| SessionContext::new(session, CommandRegistry::default().into(), cwd, ctx))
}

#[test]
fn test_feature_flag_arg_is_valid_with_no_whitespace_before_arg() {
    App::test((), |app| async move {
        let ctx = test_session_context(TypedPathBuf::from("/test/home/"), &app);

        let full_command = "cargo run --features=with_local_server,fast_dev";
        let with_local_server_arg = ParsedExpression::new(
            Expression::ValidatableArgument(vec![ArgType::Generator("feature_flags".into())]),
            ParsedToken::new("with_local_server".to_string()),
        )
        .spanned((21, 38));
        let fast_dev_arg = ParsedExpression::new(
            Expression::ValidatableArgument(vec![ArgType::Generator("feature_flags".into())]),
            ParsedToken::new("fast_dev".to_string()),
        )
        .spanned((39, 47));
        let is_valid = is_arg_valid(full_command, &with_local_server_arg, &ctx, None).await;
        assert!(is_valid);

        let is_valid = is_arg_valid(full_command, &fast_dev_arg, &ctx, None).await;
        assert!(is_valid);

        let is_valid = is_command_valid(full_command, Some(&ctx), None).await;
        assert!(is_valid);
    });
}

#[test]
fn credential_filter_drops_sensitive_history_entries() {
    for command in [
        "gh auth login --with-token",
        "echo $MY_SECRET",
        "ssh-keygen -t ed25519",
        "cat ~/.aws/credentials",
        "mysql --password=hunter2",
        "passwd root",
        "curl -H 'Authorization: Bearer abc' https://api.example.com",
        "export API_KEY=sk-123",
        "aws configure set aws_access_key_id AKIA...",
        "git config credential.helper store",
    ] {
        assert!(
            contains_credential_feature(command),
            "`{command}` must never reach a third-party model"
        );
    }
}

#[test]
fn credential_filter_keeps_benign_history_entries() {
    for command in [
        "git status",
        "cargo nextest run",
        "ls -la",
        "cd ~/code/rust",
        "docker compose up -d",
        "python -m venv .venv",
    ] {
        assert!(
            !contains_credential_feature(command),
            "`{command}` is benign and should stay in context"
        );
    }
}

#[test]
fn ai_pending_state_offers_no_acceptable_suggestion() {
    let pending = NextCommandSuggestionState::AiPending {
        prefix: Some("git ".to_owned()),
    };
    assert!(pending.is_ai_pending());
    assert!(!pending.is_ready());
    assert_eq!(pending.ai_pending_prefix(), Some("git "));
    assert_eq!(pending.command_suggestion(), None);

    let zero_state_pending = NextCommandSuggestionState::AiPending { prefix: None };
    assert_eq!(zero_state_pending.ai_pending_prefix(), None);
    assert_eq!(NextCommandSuggestionState::None.ai_pending_prefix(), None);
}

#[cfg(feature = "direct_llm_backend")]
mod ai_prediction {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use async_trait::async_trait;

    use super::*;
    use crate::ai_assistant::requests::GenerateDialogueResult;
    use crate::ai_assistant::utils::TranscriptPart;
    use crate::ai_assistant::{AIGeneratedCommand, GenerateCommandsFromNaturalLanguageError};
    use crate::server::direct_backend::LlmBackend;
    use crate::server::direct_backend::common::NextCommandPrompt;
    use crate::server::server_api::generated_command_metadata::{
        GeneratedCommandMetadata, GeneratedCommandMetadataError,
    };

    struct ScriptedBackend {
        answer: String,
        fails: bool,
        calls: AtomicUsize,
    }

    impl ScriptedBackend {
        fn answering(answer: &str) -> Self {
            Self {
                answer: answer.to_owned(),
                fails: false,
                calls: AtomicUsize::new(0),
            }
        }
    }

    #[cfg_attr(not(target_family = "wasm"), async_trait)]
    #[cfg_attr(target_family = "wasm", async_trait(?Send))]
    impl LlmBackend for ScriptedBackend {
        async fn generate_dialogue_answer(
            &self,
            _transcript: Vec<TranscriptPart>,
            _prompt: String,
        ) -> anyhow::Result<GenerateDialogueResult> {
            unimplemented!()
        }

        async fn generate_commands_from_natural_language(
            &self,
            _prompt: String,
        ) -> Result<Vec<AIGeneratedCommand>, GenerateCommandsFromNaturalLanguageError> {
            unimplemented!()
        }

        async fn generate_metadata_for_command(
            &self,
            _command: String,
        ) -> Result<GeneratedCommandMetadata, GeneratedCommandMetadataError> {
            unimplemented!()
        }

        async fn predict_next_command(&self, _prompt: NextCommandPrompt) -> anyhow::Result<String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if self.fails {
                return Err(anyhow::anyhow!("provider unavailable"));
            }
            Ok(self.answer.clone())
        }
    }

    fn request(prefix: Option<&str>) -> GenerateAIInputSuggestionsRequest {
        GenerateAIInputSuggestionsRequest {
            prefix: prefix.map(str::to_owned),
            ..Default::default()
        }
    }

    #[test]
    fn one_trigger_makes_exactly_one_backend_call() {
        let backend = Arc::new(ScriptedBackend::answering("git status"));
        let model: Arc<dyn LlmBackend> = backend.clone();

        App::test((), |app| async move {
            let prediction =
                NextCommandModel::try_direct_ai_prediction(Some(model), &request(None), &[], None)
                    .await;

            assert_eq!(prediction.as_deref(), Some("git status"));
            assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
        });
    }

    #[test]
    fn prefix_respecting_answer_is_accepted() {
        let backend = Arc::new(ScriptedBackend::answering("git status"));
        let model: Arc<dyn LlmBackend> = backend.clone();

        App::test((), |app| async move {
            let prediction = NextCommandModel::try_direct_ai_prediction(
                Some(model),
                &request(Some("git ")),
                &[],
                Some("git "),
            )
            .await;

            assert_eq!(prediction.as_deref(), Some("git status"));
        });
    }

    #[test]
    fn answer_that_ignores_the_prefix_is_discarded() {
        let backend = Arc::new(ScriptedBackend::answering("ls -la"));
        let model: Arc<dyn LlmBackend> = backend.clone();

        App::test((), |app| async move {
            let prediction = NextCommandModel::try_direct_ai_prediction(
                Some(model),
                &request(Some("git ")),
                &[],
                Some("git "),
            )
            .await;

            assert_eq!(prediction, None);
        });
    }

    #[test]
    fn backend_error_degrades_silently() {
        let backend = Arc::new(ScriptedBackend {
            answer: String::new(),
            fails: true,
            calls: AtomicUsize::new(0),
        });
        let model: Arc<dyn LlmBackend> = backend.clone();

        App::test((), |app| async move {
            let prediction =
                NextCommandModel::try_direct_ai_prediction(Some(model), &request(None), &[], None)
                    .await;

            assert_eq!(prediction, None);
            assert_eq!(backend.calls.load(Ordering::SeqCst), 1);
        });
    }

    #[test]
    fn no_backend_means_no_request() {
        App::test((), |app| async move {
            let prediction =
                NextCommandModel::try_direct_ai_prediction(None, &request(None), &[], None).await;

            assert_eq!(prediction, None);
        });
    }
}
