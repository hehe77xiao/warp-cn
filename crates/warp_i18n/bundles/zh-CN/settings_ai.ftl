# AI / 智能体设置页字符串（Warp 智能体、配置文件、知识库、第三方 CLI 智能体）。
# Keys MUST start with `settings-ai-`.

settings-ai-remote-session-disallowed = 您的组织不允许在活动窗格包含远程会话内容时使用 AI
settings-ai-next-command-description = 让 AI 根据您的命令历史、输出和常见工作流建议下一条要运行的命令。
settings-ai-command-prediction = AI 命令预测
settings-ai-command-prediction-description = 按下 ctrl-shift-space 时，使用您已配置的第三方模型预测下一条命令。您的命令历史与输出摘要会被发送到该第三方模型。当存在文本或块选区时，ctrl-shift-space 仍用于把选区附加为智能体上下文。
settings-ai-command-prediction-unavailable = 请先配置直连模型服务商、自带 API Key，或配置自定义端点（URL + API Key），之后才能启用此项。
settings-ai-command-prediction-model = 预测模型
settings-ai-command-prediction-model-description = 预测快捷键使用的模型。选择自定义端点的模型会使用该端点的 URL 与 API Key；其余模型会发送给已配置的服务商。
settings-ai-command-prediction-model-auto = 自动（使用已配置服务商的模型）
settings-ai-prompt-suggestions-description = 让 AI 根据最近的命令及其输出，在输入框中以内联横幅形式建议自然语言提示词。
settings-ai-code-banners-description = 让 AI 根据最近的命令及其输出，在区块列表中以内联横幅形式建议代码差异和查询。
settings-ai-autosuggestions-description = 让 AI 根据最近的命令及其输出建议自然语言自动补全。
settings-ai-git-autogen-description = 让 AI 生成提交消息和 Pull Request 标题与描述。
settings-ai-commands-placeholder = 命令，以逗号分隔
settings-ai-agent-decides = 智能体决定
settings-ai-always-allow = 始终允许
settings-ai-always-ask = 始终询问
settings-ai-show-use-agent-footer = 显示"使用智能体"页脚
settings-ai-hide-use-agent-footer = 隐藏"使用智能体"页脚
settings-ai-edit = 编辑
settings-ai-models = 模型
settings-ai-permissions = 权限
settings-ai-base-model = 基础模型：
settings-ai-full-terminal-use = 完整终端使用：
settings-ai-computer-use = 计算机使用：
settings-ai-apply-code-diffs = 应用代码差异：
settings-ai-read-files = 读取文件：
settings-ai-execute-commands = 执行命令：
settings-ai-interact-running-commands = 与运行中的命令交互：
settings-ai-ask-questions = 提问：
settings-ai-call-mcp-servers = 调用 MCP 服务器：
settings-ai-call-web-tools = 调用网页工具：
settings-ai-auto-sync-plans = 自动同步计划到 Warp 云盘：
settings-ai-ask-on-first-write = 首次写入时询问
settings-ai-never = 从不
settings-ai-never-ask = 从不询问
settings-ai-ask-unless-auto-approve = 除非自动批准否则询问
settings-ai-on = 开启
settings-ai-off = 关闭
settings-ai-none = 无
settings-ai-directory-allowlist = 目录允许列表：
settings-ai-command-allowlist = 命令允许列表：
settings-ai-command-denylist = 命令拒绝列表：
settings-ai-mcp-allowlist = MCP 允许列表：
settings-ai-mcp-denylist = MCP 拒绝列表：
settings-ai-unknown = 未知

# 设置区块 / 切换项标题


settings-ai-learn-more = 了解更多


settings-ai-input-hint-text = 显示输入提示文本
settings-ai-show-agent-tips = 显示智能体提示
settings-ai-include-agent-cmds-history = 在历史中包含智能体执行的命令

settings-ai-natural-lang-detection = 自然语言检测
settings-ai-natural-lang-detection-desc = 启用自然语言检测后，将识别终端输入中的自然语言并自动切换到智能体模式以执行 AI 查询。
settings-ai-natural-lang-denylist = 自然语言拒绝列表
settings-ai-natural-lang-denylist-desc = 此列表中的命令永不触发自然语言检测。
settings-ai-let-us-know = 告诉我们
settings-ai-autodetect-prompts-terminal = 在终端输入中自动检测智能体提示词
settings-ai-autodetect-cmds-agent = 在智能体输入中自动检测终端命令

settings-ai-voice-input = 语音输入
settings-ai-voice-input-desc = 语音输入允许你直接对终端说话来控制 Warp（由
settings-ai-voice-input-key = 语音输入激活键
settings-ai-voice-input-key-tip = 按住以激活。

settings-ai-show-conv-history = 在工具面板中显示会话历史
settings-ai-thinking-display = 智能体思考显示
settings-ai-thinking-display-desc = 控制推理 / 思考轨迹的显示方式。
settings-ai-existing-conv-layout = 打开已有智能体会话时的首选布局

settings-ai-attribution-toggle = 启用智能体署名
settings-ai-attribution-section = 智能体署名

settings-ai-cloud-computer-use = 在云端智能体中使用计算机
settings-ai-experimental = 实验性
settings-ai-cloud-computer-use-desc = 在 Warp 应用启动的云端智能体会话中启用计算机使用。

settings-ai-openai-key = OpenAI API 密钥
settings-ai-anthropic-key = Anthropic API 密钥
settings-ai-google-key = Google API 密钥
settings-ai-upgrade-build = 升级到 Build 套餐
settings-ai-credit-fallback = Warp 额度回退


settings-ai-active-ai = 活动 AI
settings-ai-next-command = 下一条命令
settings-ai-split-pane = 拆分窗格
settings-ai-prompt-suggestions = 提示词建议
settings-ai-suggested-code-banners = 代码建议横幅
settings-ai-natural-lang-autosuggestions = 自然语言自动建议
settings-ai-warp-agent = Warp 智能体
settings-ai-create-account-prompt = 要使用 AI 功能，请创建账户。

# 命令面板 suffix
settings-ai-cmd-suffix-ai = AI
settings-ai-cmd-suffix-terminal-cmd-autodetect-agent = 智能体输入框中的终端命令自动识别
settings-ai-cmd-suffix-natural-language-detection = 自然语言检测
settings-ai-cmd-suffix-agent-prompt-autodetect-terminal = 终端输入中的智能体提示自动识别
settings-ai-cmd-suffix-prompt-suggestions = 提示词建议
settings-ai-cmd-suffix-code-suggestions = 代码建议
settings-ai-cmd-suffix-natural-language-autosuggestions = 自然语言自动建议
settings-ai-cmd-suffix-voice-input = 语音输入
settings-ai-cmd-suffix-git-operations-autogen = 提交与拉取请求生成
settings-ai-cmd-suffix-include-agent-commands-in-history = 在历史记录中包含智能体执行的命令
settings-ai-cmd-suffix-conversation-history-in-tools-panel = 工具面板中的对话历史
settings-ai-cmd-suffix-auto-spawn-third-party-mcp = 自动启动第三方智能体的服务器
settings-ai-cmd-suffix-warp-credit-fallback = Warp 额度回退
settings-ai-supergrok-connect-description = 连接你的 SuperGrok 订阅，即可通过你的 xAI 账户在 Warp Agent 中使用 Grok 模型。
settings-ai-cmd-suffix-hash-trigger-command-search = AI 命令搜索的 '#' 触发符

# 执行配置档（本地 settings 持久化）
settings-ai-execution-profiles = 执行配置档
settings-ai-execution-profile-new = ＋ 新建配置档
settings-ai-execution-profile-default-tag = （默认）
settings-ai-execution-profile-model-default = 全局默认
settings-ai-execution-profile-model-stale = 模型不可用
settings-ai-execution-profile-command-allowlist = 允许的命令
settings-ai-execution-profile-command-denylist = 禁止的命令
settings-ai-execution-profile-directory-allowlist = 可读目录
settings-ai-execution-profile-save = 保存
settings-ai-execution-profile-cancel = 取消
settings-ai-run-agents = 运行子智能体：
settings-ai-execution-profile-delete = 删除
