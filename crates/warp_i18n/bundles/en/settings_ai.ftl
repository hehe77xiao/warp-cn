# AI / Agents settings page strings (WarpAgent, AgentProfiles, Knowledge, ThirdPartyCLIAgents).
# Keys MUST start with `settings-ai-`.

settings-ai-remote-session-disallowed = Your organization disallows AI when the active pane contains content from a remote session
settings-ai-next-command-description = Let AI suggest the next command to run based on your command history, outputs, and common workflows.
settings-ai-command-prediction = AI Command Prediction
settings-ai-command-prediction-description = Predict the next command with your configured third-party model when you press ctrl-shift-space. Your command history and output summaries are sent to that model. When text or blocks are selected, ctrl-shift-space attaches the selection as Agent Mode context instead.
settings-ai-command-prediction-unavailable = Configure a Direct LLM provider, a BYO API key, or a custom endpoint (URL + API key) to enable this.
settings-ai-command-prediction-model = Prediction Model
settings-ai-command-prediction-model-description = Model used by the prediction hotkey. A custom endpoint's model uses that endpoint's URL and API key; any other model is sent to the configured provider.
settings-ai-command-prediction-model-auto = Auto (configured provider's model)
settings-ai-prompt-suggestions-description = Let AI suggest natural language prompts, as inline banners in the input, based on recent commands and their outputs.
settings-ai-code-banners-description = Let AI suggest code diffs and queries as inline banners in the blocklist, based on recent commands and their outputs.
settings-ai-autosuggestions-description = Let AI suggest natural language autosuggestions, based on recent commands and their outputs.
settings-ai-git-autogen-description = Let AI generate commit messages and pull request titles and descriptions.
settings-ai-commands-placeholder = Commands, comma separated
settings-ai-agent-decides = Agent decides
settings-ai-always-allow = Always allow
settings-ai-always-ask = Always ask
settings-ai-show-use-agent-footer = Show "Use Agent" footer
settings-ai-hide-use-agent-footer = Hide "Use Agent" footer
settings-ai-edit = Edit
settings-ai-models = MODELS
settings-ai-permissions = PERMISSIONS
settings-ai-base-model = Base model:
settings-ai-full-terminal-use = Full terminal use:
settings-ai-computer-use = Computer use:
settings-ai-apply-code-diffs = Apply code diffs:
settings-ai-read-files = Read files:
settings-ai-execute-commands = Execute commands:
settings-ai-interact-running-commands = Interact with running commands:
settings-ai-ask-questions = Ask questions:
settings-ai-call-mcp-servers = Call MCP servers:
settings-ai-call-web-tools = Call web tools:
settings-ai-auto-sync-plans = Auto-sync plans to Warp Drive:
settings-ai-ask-on-first-write = Ask on first write
settings-ai-never = Never
settings-ai-never-ask = Never ask
settings-ai-ask-unless-auto-approve = Ask unless auto-approve
settings-ai-on = On
settings-ai-off = Off
settings-ai-none = None
settings-ai-directory-allowlist = Directory allowlist:
settings-ai-command-allowlist = Command allowlist:
settings-ai-command-denylist = Command denylist:
settings-ai-mcp-allowlist = MCP allowlist:
settings-ai-mcp-denylist = MCP denylist:
settings-ai-unknown = Unknown

# Section / toggle headings


settings-ai-learn-more = Learn more


settings-ai-input-hint-text = Show input hint text
settings-ai-show-agent-tips = Show agent tips
settings-ai-include-agent-cmds-history = Include agent-executed commands in history

settings-ai-natural-lang-detection = Natural language detection
settings-ai-natural-lang-detection-desc = Enabling natural language detection will detect when natural language is written in the terminal input, and then automatically switch to Agent Mode for AI queries.
settings-ai-natural-lang-denylist = Natural language denylist
settings-ai-natural-lang-denylist-desc = Commands listed here will never trigger natural language detection.
settings-ai-let-us-know = Let us know
settings-ai-autodetect-prompts-terminal = Autodetect agent prompts in terminal input
settings-ai-autodetect-cmds-agent = Autodetect terminal commands in agent input

settings-ai-voice-input = Voice Input
settings-ai-voice-input-desc = Voice input allows you to control Warp by speaking directly to your terminal (powered by
settings-ai-voice-input-key = Key for Activating Voice Input
settings-ai-voice-input-key-tip = Press and hold to activate.

settings-ai-show-conv-history = Show conversation history in tools panel
settings-ai-thinking-display = Agent thinking display
settings-ai-thinking-display-desc = Controls how reasoning/thinking traces are displayed.
settings-ai-existing-conv-layout = Preferred layout when opening existing agent conversations

settings-ai-attribution-toggle = Enable agent attribution
settings-ai-attribution-section = Agent Attribution

settings-ai-cloud-computer-use = Computer use in Cloud Agents
settings-ai-experimental = Experimental
settings-ai-cloud-computer-use-desc = Enable computer use in cloud agent conversations started from the Warp app.

settings-ai-openai-key = OpenAI API Key
settings-ai-anthropic-key = Anthropic API Key
settings-ai-google-key = Google API Key
settings-ai-upgrade-build = Upgrade to the Build plan
settings-ai-credit-fallback = Warp credit fallback


settings-ai-active-ai = Active AI
settings-ai-next-command = Next Command
settings-ai-split-pane = Split Pane
settings-ai-prompt-suggestions = Prompt Suggestions
settings-ai-suggested-code-banners = Suggested Code Banners
settings-ai-natural-lang-autosuggestions = Natural Language Autosuggestions
settings-ai-warp-agent = Warp Agent
settings-ai-create-account-prompt = To use AI features, please create an account.

# Command palette suffixes
settings-ai-cmd-suffix-ai = AI
settings-ai-cmd-suffix-terminal-cmd-autodetect-agent = terminal command autodetection in agent input
settings-ai-cmd-suffix-natural-language-detection = natural language detection
settings-ai-cmd-suffix-agent-prompt-autodetect-terminal = agent prompt autodetection in terminal input
settings-ai-cmd-suffix-prompt-suggestions = prompt suggestions
settings-ai-cmd-suffix-code-suggestions = code suggestions
settings-ai-cmd-suffix-natural-language-autosuggestions = natural language autosuggestions
settings-ai-cmd-suffix-voice-input = voice input
settings-ai-cmd-suffix-git-operations-autogen = commit and pull request generation
settings-ai-cmd-suffix-include-agent-commands-in-history = include agent-executed commands in history
settings-ai-cmd-suffix-conversation-history-in-tools-panel = conversation history in tools panel
settings-ai-cmd-suffix-auto-spawn-third-party-mcp = Auto-spawn servers from third-party agents
settings-ai-cmd-suffix-warp-credit-fallback = Warp credit fallback
settings-ai-supergrok-connect-description = Connect your SuperGrok plan to use Grok models in the Warp Agent through your xAI account.
settings-ai-cmd-suffix-hash-trigger-command-search = '#' trigger for AI command search

# Execution profiles (local settings-backed)
settings-ai-execution-profiles = Execution Profiles
settings-ai-execution-profile-new = + New profile
settings-ai-execution-profile-default-tag = (default)
settings-ai-execution-profile-model-default = Global default
settings-ai-execution-profile-model-stale = model unavailable
settings-ai-execution-profile-command-allowlist = Allowed commands
settings-ai-execution-profile-command-denylist = Denied commands
settings-ai-execution-profile-directory-allowlist = Readable directories
settings-ai-execution-profile-save = Save
settings-ai-execution-profile-cancel = Cancel
settings-ai-run-agents = Run agents:
settings-ai-execution-profile-delete = Delete
