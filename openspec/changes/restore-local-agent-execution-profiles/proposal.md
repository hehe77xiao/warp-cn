## Why

AI Execution Profiles 曾在 `544cc03a1` 中随 Warp Drive / cloud objects 一起被整体删除。当前构建只留下残缺入口：`warp agent profile list` 报 “execution profiles are not available in this build”，`agent run --profile` 仍把 ID 写入 `Task.profile` / `AgentConfigSnapshot.profile_id` 但没有解析器，权限块里的 “Open profile editor” 只写日志，旧 profile 权限退化成全局 scalar settings `agents.profiles.*`。

用户需要把“模型 + autonomy 权限 + 命令 allow/deny + 文件读权限”打包成本地可切换配置档，并且不重新引入已删除的云同步基础设施。

## What Changes

- **新增**本地 profile collection setting：`agents.execution_profiles`，存于当前 surface 的 `settings.toml`，GUI/TUI 共用 schema 但文件独立，不做云同步。
- **新增** `AIExecutionProfilesModel` 本地单例：负责 collection 读取、校验、创建、编辑、删除、默认 profile 解析、per-terminal session override 和变更事件。
- **新增**一次性迁移：collection 不存在时，从现有 `agents.profiles.*` scalar settings 合成 `default` profile；迁移后 collection 成为唯一权威来源，旧 scalar key 冻结但保留。
- **修改** `BlocklistAIPermissions`：权限判定读取当前 terminal session 的 active profile；plan/sandbox policy 是硬上限，profile 只能在允许范围内收紧。
- **修改**模型解析与模型选择器：显式 terminal/run override > active profile `base_model` > 全局 fallback；普通模型选择写入当前 profile，修复 “Default model updated” 假成功路径。
- **恢复**入口：Settings → AI profile 列表/编辑器、权限 speed bump 的 “打开当前 profile editor”、CLI `agent profile list`、`agent run --profile` 真实解析。
- **TUI**只读取本地 `default` profile，不提供 profile 选择 UI。
- **清理**死事件链、不可用 CLI 报错、孤儿 i18n/tips 和 “default model 不持久化” 的残留注释/假 toast。

第一版 profile 字段：`name`、`base_model`、`apply_code_diffs`、`read_files`、`execute_commands`、`write_to_pty`、`mcp_permissions`、`ask_user_question`、`run_agents`、`command_allowlist`、`command_denylist`、`directory_allowlist`、`context_window_limit`。

明确不恢复：coding/cli-agent/computer-use 独立模型、MCP per-server allow/deny、computer use 权限、web search、plan autosync 以及其他已删除云功能字段。

## Capabilities

### New Capabilities

- `agent-profile-storage`：本地 `settings.toml` profile collection、稳定 ID、默认 profile、一次性迁移和文件校验。
- `agent-profile-resolution`：全局 default、终端 session 内存 override、TUI default、CLI 显式 profile 解析与删除回落。
- `agent-profile-permissions`：profile 权限接入 `BlocklistAIPermissions`，policy 硬上限、Fast Forward、speed bump 写回和立即生效语义。
- `agent-profile-model`：profile `base_model` 解析、模型选择器写回、失效模型回落和 Set-as-default 持久化。
- `agent-profile-ui-cli`：Settings AI 页、权限 speed bump editor、CLI `agent profile list` 与 `agent run --profile`。

### Modified Capabilities

- `agent-autonomy`：从全局 scalar autonomy settings 迁移为 active-profile-backed autonomy，同时保持现有 plan/sandbox policy 行为。
- `agent-model-selection`：模型默认值从全局 fallback 迁移为 profile-aware 解析，保留显式 child/run override。

## Impact

- **无新增云依赖**：不恢复 Warp Drive、cloud objects、cloud preferences sync 或 legacy profile import。
- **代码面**：新增本地 `execution_profiles` 数据模型和单例；修改 `AISettings`、`BlocklistAIPermissions`、`LLMPreferences`、Settings AI 页、权限 speed bump、agent SDK/CLI profile 入口。
- **用户数据**：首次启动会把现有 `agents.profiles.*` scalar settings 合成 `default` profile；旧 key 保留但不再影响运行时。
- **权限风险**：profile 能改变 agent 自动执行边界，因此必须以 plan/sandbox policy 为硬上限，并覆盖合并矩阵测试。
- **迁移风险**：collection 文件非法时不能部分恢复，必须使用内置默认并显示 settings 错误，避免静默丢失权限配置。
- **测试**：需要覆盖文件 round-trip、迁移幂等、policy/profile 合并、模型回落、session override、CLI 未知 ID、speed bump 写回和 UI 入口。