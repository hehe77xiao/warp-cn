use super::*;

#[test]
fn adds_version_to_bare_host() {
    assert_eq!(
        api_url("https://api.openai.com", "v1", "chat/completions"),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        api_url("https://api.openai.com/", "v1", "chat/completions"),
        "https://api.openai.com/v1/chat/completions"
    );
}

#[test]
fn keeps_existing_version_segment() {
    assert_eq!(
        api_url("https://api.openai.com/v1", "v1", "chat/completions"),
        "https://api.openai.com/v1/chat/completions"
    );
    assert_eq!(
        api_url(
            "https://ark.cn-beijing.volces.com/api/v3",
            "v1",
            "chat/completions"
        ),
        "https://ark.cn-beijing.volces.com/api/v3/chat/completions"
    );
    assert_eq!(
        api_url("https://proxy.example.com/v1beta", "v1beta", "models"),
        "https://proxy.example.com/v1beta/models"
    );
}

#[test]
fn keeps_full_endpoint_url() {
    assert_eq!(
        api_url(
            "https://ark.cn-beijing.volces.com/api/v3/chat/completions",
            "v1",
            "chat/completions"
        ),
        "https://ark.cn-beijing.volces.com/api/v3/chat/completions"
    );
}

#[test]
fn hosts_are_not_mistaken_for_versions() {
    assert_eq!(
        api_url("https://api.deepseek.com", "v1", "models"),
        "https://api.deepseek.com/v1/models"
    );
    assert_eq!(
        api_url("https://v2.example.com", "v1", "models"),
        "https://v2.example.com/v1/models"
    );
}

#[test]
fn gemini_version_is_used_for_the_default_host() {
    assert_eq!(
        api_url(
            "https://generativelanguage.googleapis.com",
            "v1beta",
            "models/gemini-2.5-flash:streamGenerateContent"
        ),
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:streamGenerateContent"
    );
}

fn prediction_request(
    prefix: Option<&str>,
    history: &str,
    messages: Vec<String>,
) -> GenerateAIInputSuggestionsRequest {
    GenerateAIInputSuggestionsRequest {
        context_messages: messages,
        history_context: history.to_owned(),
        system_context: Some(r#"{"os":"macos","shell":"zsh"}"#.to_owned()),
        prefix: prefix.map(str::to_owned),
        ..Default::default()
    }
}

fn prompt_for(request: &GenerateAIInputSuggestionsRequest) -> NextCommandPrompt {
    build_next_command_prompt(request, &[])
}

#[test]
fn prediction_prompt_carries_every_context_section() {
    let prompt = prompt_for(&prediction_request(
        Some("git "),
        r#"{"command":"git status","pwd":"/repo","exit_code":0}"#,
        vec![r#"{"input":"ls","output":"a b c"}"#.to_owned()],
    ));

    assert!(prompt.user_prompt.contains(r#"{"command":"git status"#));
    assert!(prompt.user_prompt.contains(r#"{"input":"ls"#));
    assert!(prompt.user_prompt.contains("macos"));
    assert!(prompt.user_prompt.contains("git "));
    assert!(
        prompt.user_prompt.contains("MUST start with this prefix"),
        "a prefix trigger has to constrain the answer"
    );
}

#[test]
fn prediction_prompt_includes_directory_history() {
    let prompt = build_next_command_prompt(
        &prediction_request(None, "", vec![]),
        &["git status".to_owned(), "cargo build".to_owned()],
    );

    assert!(
        prompt
            .user_prompt
            .contains("Recent commands in the current directory")
    );
    assert!(prompt.user_prompt.contains("git status"));
    assert!(prompt.user_prompt.contains("cargo build"));
}

#[test]
fn prediction_prompt_states_no_prefix_for_zero_state() {
    let prompt = prompt_for(&prediction_request(None, "", vec![]));

    assert!(prompt.user_prompt.contains("(empty)"));
    assert!(!prompt.user_prompt.contains("## Command history"));
    assert!(!prompt.user_prompt.contains("## Recent blocks"));
}

#[test]
fn prediction_prompt_keeps_the_newest_history_lines() {
    let history = (0..200)
        .map(|i| format!("line-{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let prompt = prompt_for(&prediction_request(None, &history, vec![]));

    assert!(prompt.user_prompt.contains("line-199"));
    assert!(!prompt.user_prompt.contains("line-0\n"));
}

#[test]
fn prediction_prompt_caps_an_oversized_section() {
    let history = "x".repeat(MAX_HISTORY_CONTEXT_CHARS * 3);
    let prompt = prompt_for(&prediction_request(None, &history, vec![]));

    assert!(prompt.user_prompt.contains("(truncated)"));
}

#[test]
fn prediction_payload_accepts_plain_and_fenced_commands() {
    assert_eq!(
        parse_next_command_payload("git status").unwrap(),
        "git status"
    );
    assert_eq!(
        parse_next_command_payload("```sh\ngit status\n```").unwrap(),
        "git status"
    );
    assert_eq!(
        parse_next_command_payload("```bash\ngit status\n```").unwrap(),
        "git status"
    );
    assert_eq!(
        parse_next_command_payload("```\ngit status\n```").unwrap(),
        "git status"
    );
    assert_eq!(
        parse_next_command_payload("`git status`").unwrap(),
        "git status"
    );
    assert_eq!(
        parse_next_command_payload("\n\n  ls -la  \n").unwrap(),
        "ls -la"
    );
    // A model that adds commentary still yields the command on the first line.
    assert_eq!(
        parse_next_command_payload("git status\nRun this to see changes.").unwrap(),
        "git status"
    );
}

#[test]
fn prediction_payload_rejects_non_commands() {
    assert!(parse_next_command_payload("").is_err());
    assert!(parse_next_command_payload("   \n  ").is_err());
    assert!(parse_next_command_payload(r#"{"command": "ls"}"#).is_err());
    assert!(parse_next_command_payload("[]").is_err());
    assert!(
        parse_next_command_payload(&"y".repeat(MAX_PREDICTED_COMMAND_CHARS + 1)).is_err(),
        "prose-length output is not a command"
    );
}
