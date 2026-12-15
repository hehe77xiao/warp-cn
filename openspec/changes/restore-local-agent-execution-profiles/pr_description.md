# 恢复本地 AI 执行配置档（execution profiles）

## 概述

恢复在云对象清除（`544cc03a1`）中整体删除的 AI Execution Profiles，以**纯本地** `settings.toml` 实现，不重新引入任何云同步基础设施。用户可以把"模型 + autonomy 权限 + 命令 allow/deny + 文件读权限"打包成本地可切换配置档。

规格与任务见 `openspec/changes/restore-local-agent-execution-profiles/`。

## 主要改动

### 存储与迁移
- 新增 `agents.execution_profiles` 结构化 setting（GUI/TUI 共用 schema、各自 surface 文件独立、无云同步）。
- 新增 `app/src/ai/execution_profiles/`：`ExecutionProfileId`（保留 `default`，自定义 `profile-<uuid>`，key 仅允许 `[A-Za-z0-9_-]+`）、`AIExecutionProfile`、`ExecutionProfilesConfig`（整体校验：缺 `default`、非法 key/regex/permission 均拒绝整个 collection）。
- 新增 `AIExecutionProfilesModel` 单例：collection 读取、CRUD、default 解析、per-terminal 内存 override、变更事件。
- 一次性迁移：collection key 不存在时从旧 `agents.profiles.*` scalar settings + 当前默认模型合成 `default` 并显式写入；旧 key 冻结保留；已存在但非法时不迁移不覆盖（沿用 settings all-or-nothing 错误展示）。

### 权限
- `BlocklistAIPermissions` 全部权限读取改为解析 terminal session 的 active profile；plan/sandbox policy 为硬上限。
- 合并规则提取为纯函数：policy 强制优先、denylist 并集、allowlist policy 优先、Unknown 回落。
- Speed bump（write-to-PTY / read files / ask question / allow-deny list）写回当前 profile，移除 session-only 平行权限；profile 编辑对使用中的会话立即生效。
- Fast Forward（auto-execute）语义保持不变：可放宽 profile，但受 policy denylist/强制约束。

### 模型
- 解析链：显式 child/run pin > active profile `base_model` > 全局 fallback；profile 模型不可用时回落且保留文件值。
- GUI 普通模型选择写当前 profile `base_model`；`base_llm_for_terminal_view` 收窄为显式 pin（child launch / driver / TUI menu / snapshot restore）。
- `Set as default model` 真实写入 `default` profile，移除假成功路径。

### GUI / CLI / TUI
- Settings → AI 新增 "Execution Profiles" 分类：列表（default 标记、失效模型警告）、新建/编辑/删除；编辑器 modal 覆盖名称、base model、7 项权限、context window、命令 allow/deny、目录 allowlist。
- 权限 speed bump 的 "Open profile editor" 恢复完整事件链（terminal → pane_group → workspace → settings modal），按 terminal session 解析 active profile。
- CLI：`agent profile list` 输出 ID/名称/默认标记（table/json/ndjson）；`agent run --profile ID` 真实解析，未知 ID 明确报错，profile `base_model` 参与模型解析，driver 设置 session override；CLI 不持久化 profile 修改。
- TUI 只读本地 `default` profile，无选择 UI。

### 清理
- 删除 "execution profiles are not available in this build" 报错链、`Task.profile` 死链路注释、4 个孤儿 i18n key（`command-slash-profile-desc`、`ai-ui-choose-execution-profile`、`ai-ui-manage-profiles`、`ai-ui-profiles`）。
- 修复阻塞 warp_tui 测试编译的云遗留 `mcp_menu_tests`（SyncedTemplate）。

## 明确不恢复

coding/cli-agent/computer-use 独立模型、MCP per-server allow/deny、computer use 权限、web search、plan autosync、cloud preference sync、legacy cloud profile import。

## 测试

- 新增 27 个单测：文件 round-trip/非法拒绝、迁移合成与幂等、CRUD/删除回落、policy×profile 合并矩阵、speed bump 写回、模型优先级/失效回落/写回、CLI profile 解析。
- `cargo nextest run -p warp --lib`：4847 测试，失败集与基线完全一致（19 个均为既有失败）。
- warp_tui：terminal_session_view 163/163、conversation_selection 10/10 通过。
- `./script/format` 已运行。

## 风险与迁移语义

- 首次启动把旧 scalar 权限合成为 `default` profile；此后 collection 为唯一权威来源，旧 key 不再影响运行时。
- collection 文件非法时冷启动使用内置默认并显示 settings 错误，不静默覆盖原文件。
- profile 能改变 agent 自动执行边界：policy 硬上限 + denylist 并集 + 合并矩阵测试兜底。

CHANGELOG-NEW-FEATURE: 恢复本地 AI 执行配置档（模型、权限、命令 allow/deny 打包为可切换配置）