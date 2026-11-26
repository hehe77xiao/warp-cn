# AI Command Prediction (Direct LLM) — Tech Spec

Companion to [`PRODUCT.md`](./PRODUCT.md). Behavior invariants are cited as `P<n>`.

All file references are pinned to commit `7dd7ea414398ca4f914f19bb089ed70e8255285c` on `Heartcoolman/warp-cn`; read them as `blob/7dd7ea414398ca4f914f19bb089ed70e8255285c/<path>#L<start>-L<end>` when a permalink is needed. Caveat: `app/src/server/direct_backend/common.rs` has uncommitted local edits at time of writing — re-read before editing.

## Context

### Current prediction cascade

`app/src/ai/predict/next_command_model.rs:367-602` — `generate_next_command_suggestion_with_prefix` runs a 5-stage cascade inside one spawned future:

1. `:429-492` rich-history vote. Counts next commands from similar SQLite history contexts; if sample count and likelihood clear a threshold (no prefix: 2 / 0.25; with prefix: 1 / 0.1), returns **without** any model call.
2. `:501-513` zero-state fallback → LLM.
3. `:518-534` most recent prefix-matching history command.
4. `:536-582` first local completer result.
5. `:584-596` LLM as last resort.

Supporting local sources: `:203-256` `get_similar_history_context` (SQLite via `persistence::commands::{get_same_commands_from_history, get_next_command, get_previous_commands}`); `:346-362` + `:839-864` reverse-chronological prefix match; `:779-833` `is_command_valid` (completer parse + filesystem arg validation).

Result shape: `:80-96` `NextCommandSuggestionState::Ready { request, response, request_duration_ms, is_from_ai, is_from_cycle, history_based_autosuggestion_state }`. `:634-644` discards any result that does not start with the request prefix.

### Why AI prediction is currently dead in warp-cn

`app/src/server/server_api.rs:1168-1203` — `generate_ai_input_suggestions` early-returns `Ok(Default::default())` when `FeatureFlag::DirectLlmBackend` is enabled (`:1174-1180`). That flag is in `RELEASE_FLAGS` (`crates/warp_features/src/lib.rs:1121-1145`, entry at `:1145`) and the `direct_llm_backend` cargo feature is in `app/Cargo.toml` `default` (`:514` list, entry at `:692`; feature definition at `:859-864`, which also pulls `skip_login`).

`generate_ai_input_suggestions` has exactly one caller — this model — so its cloud path can be left as-is and a separate direct path added without touching other consumers.

### The gating chain is live (verified, not a blocker)

- `app/src/settings/ai.rs:2251-2260` `is_any_ai_enabled` rejects anonymous/logged-out users. In `skip_login` builds `auth_state.rs:122-131` installs `User::test()` (`user.rs:173-190`, `anonymous_user_type: None`) plus test credentials, so `is_anonymous_or_logged_out()` (`auth_state.rs:357-359`) is **false**. Gate passes.
- `settings/ai.rs:2326-2330` `is_active_ai_enabled` also needs `AppExecutionMode::allows_active_ai()` (`crates/warp_core/src/execution_mode.rs:83-85`) — true for App/TUI.
- `app/src/workspaces/user_workspaces/billing_workspace_settings.rs:122-132` `is_next_command_enabled` uses `is_none_or`, so no-team (the skip_login case) passes.
- `app/src/network.rs:45` `is_online` is OS reachability, defaults to `Online`; it is not a Warp-cloud probe.

Net: local-history prediction already runs in warp-cn. Only the model call is stubbed.

### Direct LLM backend pattern to follow

`app/src/server/direct_backend/mod.rs:49-65` `LlmBackend` trait has three methods (`generate_dialogue_answer`, `generate_commands_from_natural_language`, `generate_metadata_for_command`). Implementations: `openai.rs:96`, `anthropic.rs:109`, `gemini.rs:143`. `active_backend(ctx)` (`mod.rs:79-87`) resolves provider config + keys and returns `Option<Arc<dyn LlmBackend>>`.

The fork's dispatch pattern is `app/src/ai_assistant/requests.rs:176-207`: resolve `active_backend(ctx)` **synchronously** before `ctx.spawn`, move the `Option` into the async block, early-return through the backend, else fall back to `server_api`. Reuse this shape — `active_backend` needs `AppContext`, which is unavailable inside the spawned future.

### Trigger and keybinding surface

- Zero-state entry: `app/src/terminal/input.rs:7084-7144` `maybe_predict_next_action_ai` (requires empty buffer, online, non-empty last block, not part of an agent interaction).
- Typing entry: `input.rs:9140-9354` `generate_autosuggestion_async`; `:9155-9176` diverts to the intelligent path when `FeatureFlag::PartialNextCommandSuggestions` is enabled. That cargo feature is declared at `app/Cargo.toml:909` and is **not** in `default`.
- `InputAction` enum: `input.rs:1155` (`CycleNextCommandSuggestion`); dispatch: `input.rs:15364`. Editable-binding registration site and pattern: `input.rs:2039-2066`.
- Ghost text affordances render at `app/src/editor/view/element.rs:1440-1474`; accept-key view at `app/src/editor/accept_autosuggestion_keybinding_view.rs`. There is **no** existing loading/pending state for suggestions.

### `ctrl-shift-space` ownership

Bound twice, both AI-related, both `EditableBinding`:

- `app/src/terminal/view/init.rs:746-766` and `:767-785` — `terminal:ask_ai_assistant` → `CustomAction::AttachSelectionAsAgentModeContext`, enabled when AgentMode is on (warp-cn default). Predicates require a selection: `TerminalView_BlockSelectionCardinality != None` (block case) or `ActiveBlockTextSelection | ActiveAltScreenSelection` (text case). Default keystroke: `app/src/util/bindings.rs:383-385`.
- `init.rs:819-827` — same binding name, enabled when AgentMode is **off**, predicate is bare `id!("Input") & IS_ANY_AI_ENABLED`.

The two sets are separable by a "no selection" predicate on the new binding. The AgentMode-off binding is not separable — documented as `P31`.

Precedent check: no binding in `app/src` uses a bare `space` keystroke, so text-producing keys stay out of the keymap.

## Proposed changes

### 1. `LlmBackend::predict_next_command`

Add a fourth method to `app/src/server/direct_backend/mod.rs:49-65`:

```rust
async fn predict_next_command(
    &self,
    context: NextCommandPrompt,
) -> anyhow::Result<String>;
```

Returns a single command string. Keep the existing `cfg_attr` wasm pattern on the trait. Because the trait is object-safe and implemented by all three providers, adding a method is a breaking change for `openai.rs:96`, `anthropic.rs:109`, `gemini.rs:143` — implement all three in the same change or the build fails.

Put the shared prompt assembly in `direct_backend/common.rs` (note: locally dirty) so providers differ only in wire format. Constrain output: `max_tokens` 512 (reasoning providers spend the budget on hidden thinking; 128 yields an empty `content`), temperature 0, and instruct "output exactly one shell command, no prose, no markdown fences". Reuse the JSON-shape guard already applied at `next_command_model.rs:112-115` (reject leading `{`).

### 2. Prompt payload

Reuse the existing request struct `app/src/ai/predict/generate_ai_input_suggestions/api/request.rs:16-46` as the context carrier — it already holds `context_messages`, `history_context`, `system_context`, `prefix`, `block_context`. Build the prompt from it locally; do not send it to any cloud endpoint.

Sanitize before assembly (P28): drop history entries whose command text matches a credential-feature list (`password`, `passwd`, `token`, `secret`, `key`, `credential`, `api_key`, `Authorization`). Put the filter next to `get_similar_history_context` (`next_command_model.rs:203-256`) so both the vote and the prompt see the same filtered set, and cap entry count and per-entry length.

### 3. ServerApi

Leave `generate_ai_input_suggestions` (`server_api.rs:1168-1203`) returning empty under DirectLlmBackend — it keeps the cloud path inert for every other consumer. Add a sibling that resolves the direct backend, following `ai_assistant/requests.rs:176-207`: resolve `active_backend(ctx)` synchronously, move it into the future, call `predict_next_command`, and on `None` return an empty response so the caller degrades silently (P24).

### 4. `NextCommandModel`

- Add a `force_ai: bool` parameter to `generate_next_command_suggestion_with_prefix` (`:367`). When true, skip the threshold short-circuit at `:429-492` and go straight to the direct call.
- Remove the automatic LLM fallbacks at `:501-513` and `:584-596` so the default path is local-only (P2). Keep the history vote, prefix-matched history, and completer stages intact (P4).
- Wrap the direct call in a 15 s timeout; on expiry return the local cascade's result (P23). Reuse `next_command_abort_handle` (`:152`, `:273-277`) for cancel-on-retypes and cancel-on-toggle-off (P12, P22, P9).
- Add a pending state to `NextCommandSuggestionState` (`:80-96`) so the view can render the placeholder (P16). Keep `is_from_ai` (`:91`) as the source marker for telemetry.
- Preserve the prefix check at `:634-644` (P20).

### 5. Keybinding

Register in `app/src/terminal/input.rs:2039-2066` style:

```rust
EditableBinding::new(
    "terminal:predict_next_command_with_ai",
    BindingDescription::fluent("binding-terminal-view-predict-next-command-with-ai"),
    InputAction::PredictNextCommandWithAI,
)
.with_group(bindings::BindingGroup::WarpAi.as_str())
.with_key_binding("ctrl-shift-space")
.with_context_predicate(
    id!("Input")
        & !id!("ActiveBlockTextSelection")
        & !id!("ActiveAltScreenSelection")
        & eq!("TerminalView_BlockSelectionCardinality", "None")
        & id!(flags::IS_ANY_AI_ENABLED)
        & id!(flags::IS_AI_COMMAND_PREDICTION_ENABLED),
)
```

Add `PredictNextCommandWithAI` to the `InputAction` enum (`input.rs:1155`) and handle it at the dispatch site (`input.rs:15364`), reusing the entry checks from `maybe_predict_next_action_ai` (`input.rs:7084-7122`) except the empty-buffer requirement (P14).

Do not modify the existing `init.rs:746-804` bindings, `util/bindings.rs:383-385`, the macOS menu entry at `app/src/app_menus.rs:504`, or the integration test at `crates/integration/src/test/ai_assistant.rs:15-44` — that test selects a block first, so its predicate branch is disjoint from the new binding (P11).

### 6. Setting

Declare in `app/src/settings/ai.rs` following `:1274-1283` (`type: bool`, `default: false`, `sync_to_cloud: SyncToCloud::Globally(RespectUserSyncSetting::Yes)`, `surface: GUI`, a `toml_path` under `agents.warp_agent.active_ai.`, description naming the third-party disclosure). Add a getter mirroring `is_intelligent_autosuggestions_enabled` (`:2352-2354`) that also requires `is_active_ai_enabled` and a resolvable direct backend (P6).

Expose the toggle on the AI page (`app/src/settings_view/warp_agent_page.rs`, widget sites at `:2269`, `:2639`, `:3277`) and register the palette pair per AGENTS.md using `ToggleSettingActionPair::new(description_suffix, toggle_action, context_prefix, context_boolean_flag)` (`app/src/settings_view/mod.rs:881-907`, usage sample `warp_agent_page.rs:147-160`). Add the flag constant to `app/src/settings_view/mod.rs` `pub mod flags` (near `:670`) and reference it from the keybinding predicate (P7).

### 7. Cargo feature

Add `partial_next_command_suggestions` (`app/Cargo.toml:909`) to `default` so the typing path reaches the intelligent cascade (P14). Accepted consequence: with the feature on and the new setting off, typing suggestions switch from the plain-local algorithm at `input.rs:9178-9342` to the rich-history vote at `next_command_model.rs:429-492`. This is a global behavior change, not scoped to the hotkey.

### 8. i18n

Add `binding-terminal-view-predict-next-command-with-ai` to `crates/warp_i18n/bundles/{en,zh-CN}/bindings.ftl`, and the setting label, description, and placeholder text to `crates/warp_i18n/bundles/{en,zh-CN}/settings_ai.ftl` (that bundle holds the existing AI setting strings, e.g. `settings-ai-active-ai`). The zh-CN setting description must state the third-party disclosure (P30) and that `ctrl-shift-space` yields to selection-attach when a selection exists (P11).

## End-to-end flow

```mermaid
flowchart TD
  K["ctrl-shift-space"] --> P{"no selection?"}
  P -- "selection exists" --> A["AttachSelectionAsAgentModeContext (unchanged)"]
  P -- "none" --> G{"prediction setting ON AND backend resolvable?"}
  G -- "no" --> N["no-op"]
  G -- "yes" --> PH["set pending state, render placeholder"]
  PH --> V{"force_ai"}
  V -- "false" --> H["local cascade: history vote / prefix / completer"]
  V -- "true" --> L["direct backend predict_next_command, 15s timeout"]
  L -- "ok" --> CK{"starts with prefix?"}
  CK -- "yes" --> R["Ready is_from_ai=true, ghost text"]
  CK -- "no" --> H
  L -- "timeout / error" --> H
  H --> S["Ready is_from_ai=false"]
  R --> T["accept key inserts buffer"]
  T --> C["state cleared on next keystroke / block completion"]
```

## Testing and validation

Follow the Implementation Validation Order in `AGENTS.md`: smallest targeted `cargo check` while editing, then targeted `cargo nextest`, then clippy on touched packages, then formatters last. No full `./script/presubmit` unless explicitly requested.

### Unit tests

Extend `app/src/ai/predict/next_command_model_tests.rs` (existing history-vote samples at `:13-202` show the fixture shape) and inject a scripted `LlmBackend` so no network is needed:

- `force_ai = true` bypasses the history threshold and issues exactly one backend call (P10, P12).
- `force_ai = false` issues **zero** backend calls when the vote misses (P2) — this is the regression guard for the removed fallbacks.
- Backend result not starting with the prefix is discarded and the local cascade is used (P20).
- Backend result starting with `{` is discarded (P21).
- 15 s timeout path returns the local result and emits no error state (P23, P24).
- Sanitizer drops entries containing each credential keyword and keeps benign entries (P28).
- Pending state transitions to Ready, and is cleared by typing, block completion, and setting-off (P16, P22, P9, P13).
- `predict_next_command` prompt assembly: assert the sanitized, capped context string is what reaches the backend.

Put provider-level coverage in `app/src/server/direct_backend/common.rs`, which already has a test module (`:247`); `openai.rs`, `anthropic.rs`, and `gemini.rs` carry no test scaffolding today, so assert the shared prompt/request construction (single-command constraint, `max_tokens`, temperature) in `common.rs` tests rather than inventing per-provider harnesses.

### Integration tests

`crates/integration/src/test/ai_assistant.rs:15-44` must keep passing unchanged — it is the P11 guard that selection-attach still wins on `ctrl-shift-space` with a selection.

Add a GUI integration test: focus input with no selection, empty buffer, setting on, stubbed backend → press `ctrl-shift-space` → assert ghost text present → press accept → assert buffer text. Add a negative case with the setting off asserting the buffer is untouched.

### Manual verification

Run `./script/run` on macOS with `WARP_CN_DIRECT_PROVIDER`, `WARP_CN_API_KEY`, `WARP_CN_BASE_URL`, `WARP_CN_MODEL` set (`direct_backend/mod.rs:102-128` is the env path — fastest way to prove the wire format without the settings UI).

Checklist: zero-state hotkey produces a suggestion and Tab accepts it; prefix hotkey produces a prefix-respecting suggestion; selection + hotkey still attaches Agent context; setting off makes the hotkey inert; no key configured makes the setting un-toggleable and the hotkey inert; killing network makes the hotkey inert with no placeholder; a slow provider shows the placeholder then silently falls back to local.

Confirm the keybinding is not swallowed by macOS: System Settings → Keyboard → Keyboard Shortcuts → Input Sources must not list `⌃⇧Space`. If Warp receives no event, check the keymap log before assuming a code defect.

### Regression surface to re-check

Local-history suggestions with the setting off (P4); command-correction suggestions; completer fallback; the `is_from_ai` telemetry field still distinguishes sources; AgentMode-off builds show the documented keybinding boundary (P31).

## Parallelization

M1 is sequential: the trait method, the three provider impls, `ServerApi`, the model, the action, and the binding are one compile-coupled chain — a partial fan-out leaves the workspace unbuildable.

M3 provider work parallelizes well once the trait and one reference impl exist: three local agents in separate worktrees (`tools.opencode.worktree_create`, names `predict-openai`, `predict-anthropic`, `predict-gemini`), each owning exactly one file under `app/src/server/direct_backend/`, one PR each, on top of the merged M1 branch. `common.rs` stays owned by the integrating agent to avoid three-way conflicts on shared prompt code.

The setting + i18n work (items 6 and 8) is file-disjoint from the model work and can run in parallel with M1 in a third worktree, merging last.

## Risks and mitigations

- **Prompt quality is unknown.** The upstream prompt lives in Warp cloud and is not visible to this client, so the prompt is authored locally. Mitigation: land M1 behind the default-off setting, iterate on prompt text with the env-var path before touching the settings UI, and keep the local cascade as the fallback so a bad prompt degrades to today's behavior.
- **Keybinding swallowed by macOS.** `⌃⇧Space` has no documented system default, but input-source and accessibility configs vary. Mitigation: it is an `EditableBinding`, so the user can rebind in Settings → 快捷键, and the conflict indicator at `app/src/settings_view/keybindings.rs:132` surfaces collisions.
- **Enabling `partial_next_command_suggestions` changes default local behavior** for all warp-cn users, not only hotkey users. Mitigation: call it out in the changelog entry; if quality regresses, the feature can be dropped from `default` independently of the rest of this spec.
- **Trait extension breaks all providers at once.** Mitigation: single commit for trait + three impls; `cargo check -p app --all-targets` before anything else.
- **Timeout/abort races.** A late LLM response must not overwrite a newer local suggestion. Mitigation: the existing `abort_handle` (`next_command_model.rs:152`) plus the `request.prefix` / state identity check in `on_next_command_suggestion_result` (`:604-670`).
- **Sanitizer under-matches.** Keyword lists miss real secrets. Mitigation: treat the filter as best-effort, state the disclosure in the setting text (P30), and cap context size so a miss has bounded blast radius.
- **Ghost-text placeholder is new rendering surface.** `editor/view/element.rs:1440-1474` has no pending state. Mitigation: reuse the existing autosuggestion hint slot and icon layout rather than introducing a new positioned element.

## Follow-ups

- Sticky "always prefer AI" mode and multi-candidate cycling (needs `CycleNextCommandSuggestion`, whose impl at `next_command_model.rs:279-281` is an empty stub).
- Per-surface model override (a small fast model for prediction, separate from the Agent Mode provider).
- Runtime detection of an OS-intercepted hotkey with an in-app hint.
- Cleanup of the now-unused cloud `generate_ai_input_suggestions` path if Warp cloud prediction stays disabled.
