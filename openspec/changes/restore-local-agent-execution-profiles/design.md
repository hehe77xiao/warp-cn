## Context

本仓库是去云化后的 warp-cn fork。原 AI Execution Profiles 主体在 `544cc03a1` 中删除，约 8,059 行，包含 `app/src/ai/execution_profiles/**`、cloud-object persistence 和 GUI editor。

当前残留：

- `app/src/ai/agent_sdk/mod.rs:187`：`AgentCommand::Profile(_)` 直接返回不可用错误。
- `app/src/ai/agent_sdk/mod.rs:261`、`app/src/ai/agent_types.rs:185`：`--profile` ID 被写入 `Task.profile` / `profile_id`，但无解析器。
- `app/src/terminal/view.rs:18945`：`OpenActiveAgentProfileEditor` 只记录日志。
- `app/src/settings_view/warp_agent_page.rs:1193`：默认模型选择只弹成功 toast，不持久化。
- `app/src/settings/ai.rs:1388`：旧 profile 权限退化为全局 scalar settings `agents.profiles.*`。
- `app/src/ai/blocklist/permissions.rs:323`：权限读取 plan policy 和全局 scalar settings，没有 profile 层。
- `app/src/ai/llms.rs:743`：已有 per-terminal model override，注释仍引用旧 execution profile 语义。

`specs/file-backed-execution-profile-collection/TECH.md` 描述过文件化 profile collection，但依赖已删除的 cloud preference sync、legacy cloud object import 和 rollout flag，不能原样恢复。

## Goals / Non-Goals

**Goals:**

- 恢复本地可用的 execution profile：模型、核心 autonomy 权限、命令 allow/deny、目录 allowlist、context window。
- 使用当前 `settings.toml` 持久化，不引入云同步。
- 全局 default profile 可编辑；终端 session 可临时覆盖；TUI 只用 default；CLI 可显式选择。
- profile 权限受 plan/sandbox policy 硬上限约束。
- 权限 speed bump 和模型选择器写入当前 profile，编辑立即影响使用该 profile 的会话。
- 清理当前死入口和假成功路径。

**Non-Goals:**

- 不恢复 Warp Drive / cloud objects / cloud preference sync。
- 不恢复 coding/cli-agent/computer-use 独立模型字段。
- 不恢复 MCP per-server allow/deny、computer use、web search、plan autosync。
- 不做 TUI profile 选择 UI。
- 不持久化终端 session 的 profile override。
- 不允许 profile 突破 plan/sandbox policy。

## Decisions

### D1. 本地 collection setting

新增 `AISettings` 结构化设置 `agents.execution_profiles`：

```toml
[agents.execution_profiles.default]
name = "Default"
base_model = "..."
execute_commands = "always_ask"

[agents.execution_profiles.code-review]
name = "Code Review"
execute_commands = "always_allow"
```

- `default` 是保留 key，不可删除。
- GUI 创建的 profile 使用 `profile-<uuid>`；手写 key 只允许 `[A-Za-z0-9_-]+`。
- `is_default_profile` 从 key 推导，不信任序列化字段。
- GUI/TUI 共用 schema，但各自本地 `settings.toml` 独立；无云同步。

### D2. 一次性迁移

- 仅当 `agents.execution_profiles` key 不存在时迁移。
- 从 `agent_mode_command_execution_allowlist`、`agent_mode_command_execution_denylist`、`agent_mode_coding_file_read_allowlist` 和当前有效默认模型合成 `default`。
- 合成后显式写入 collection，之后不再重复迁移。
- 旧 scalar key 保留但冻结，不再作为运行时权限来源。
- collection 已存在但非法时不迁移、不覆盖：冷启动使用内置默认并显示 settings 错误；热更新保留 last-known-good 并抑制写回。

### D3. Profile 字段

第一版字段：

- `name`
- `base_model: Option<LLMId>`
- `apply_code_diffs`
- `read_files`
- `execute_commands`
- `write_to_pty`
- `mcp_permissions`
- `ask_user_question`
- `run_agents`
- `command_allowlist`
- `command_denylist`
- `directory_allowlist`
- `context_window_limit`

不恢复旧字段：`coding_model`、`cli_agent_model`、`computer_use_model`、`mcp_allowlist`、`mcp_denylist`、`computer_use`、`web_search_enabled`、`autosync_plans_to_warp_drive`。

### D4. Active profile 解析

```text
CLI 显式 --profile（不存在则报错）
        >
终端 session 内存 override
        >
default
```

- Session override 只存内存；重启后回到 `default`。
- TUI 只使用 `default`。
- 删除 session 正在使用的 profile 后，该 session 回落 `default`。
- profile 编辑立即影响正在使用该 profile 的会话。

### D5. 权限优先级

```text
plan/sandbox policy 硬上限
        >
会话级 Fast Forward（仅当前对话）
        >
当前 profile 权限
        >
全局 fallback
```

合并规则：

- policy 强制 permission 时，profile 不能覆盖。
- denylist 取 policy 与 profile 的并集。
- allowlist 只在 policy 允许范围内生效；policy 明确提供 allowlist 时以 policy 为准。
- 权限枚举按更严格方向合并；`AgentDecides` 保持现有敏感命令语义。
- 会话级 Fast Forward 可放宽当前对话的 profile 权限，但不能突破 policy 强制 AlwaysAsk 或 policy denylist。

### D6. Speed bump 与编辑语义

- 权限 speed bump 直接写入当前 profile，不再维护平行的 session-only 权限。
- “Open profile editor” 打开当前 active profile 的编辑器。
- profile 编辑发出更新事件，正在使用该 profile 的会话立即读取新值。

### D7. 模型解析与选择器

```text
显式 child/run override
        >
当前 profile.base_model
        >
全局 fallback
```

- 普通 GUI 模型选择写入当前 profile `base_model`。
- `base_llm_for_terminal_view` 收窄为显式 child/run override，不再承接普通终端选择。
- profile 模型不可用时回落全局 fallback，并在 UI 标记选择已失效；保留文件值，不静默删除。
- `Set as default model` 写入 `default` profile，移除假成功 toast。

### D8. CLI 与 TUI

- `agent profile list` 读取本地 collection，输出 ID、名称和默认标记。
- `agent run --profile ID` 真实解析 profile；未知 ID 明确报错，不静默回落。
- CLI 不持久化 profile 修改。
- TUI 读取自己的本地 `default` profile，不做选择 UI。

### D9. 清理范围

实现时一并处理：

- `AgentCommand::Profile(_)` 不可用错误。
- `Task.profile` / `profile_id` 无消费链路。
- `OpenActiveAgentProfileEditor` 空事件链。
- 默认模型 “不持久化” 注释和假成功 toast。
- 指向已删除功能的 i18n/tips 和孤儿 feature flag/数据列。

## Risks / Trade-offs

- **[R1] 权限配置被误用放开**：profile 允许更宽权限时可能扩大 agent 行为。Mitigation：policy 硬上限、denylist 并集、合并矩阵测试。
- **[R2] 迁移丢失旧配置**：如果 collection 已存在但非法，不能自动用 scalar settings 覆盖。Mitigation：显示 settings 错误并保留原始文件，用户可手动修复。
- **[R3] 模型选择语义混淆**：profile model 与 child/run override 同时存在时难以判断生效来源。Mitigation：统一解析入口和失效标记，测试优先级。
- **[R4] 文件整体校验过严**：一个非法 profile 会使整个 collection 无效。Mitigation：沿用现有 settings all-or-nothing 行为，并在 UI 明确错误 key。
- **[R5] 与上游合并冲突**：旧 execution profile 代码已删除，恢复时避免重新引入 cloud 依赖；以本地 settings 为中心重写，减少上游冲突面。

## Plan-phase Lock-in

- 存储：本地 `settings.toml`，无云。
- 迁移：一次性合成 `default`，旧 scalar key 冻结。
- 字段：核心完整集，不恢复旧云/多模型字段。
- 权限：policy 硬上限；Fast Forward 仅当前对话且受 policy 限制。
- 模型：显式 override > profile > fallback；GUI 选择写当前 profile。
- 入口：Settings AI 页、speed bump editor、CLI、模型选择器全部恢复。
- TUI：只用 default。
- Session override：仅内存。
- 未知 CLI profile：明确报错。
- profile 编辑：立即生效。

## Open Questions

无。需求已在讨论中锁定。