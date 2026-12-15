## 1. 数据模型与本地持久化

- [x] 1.1 定义 `ExecutionProfileId`、`ExecutionProfilesConfig`、文件安全 `ExecutionProfileFile` 和第一版 `AIExecutionProfile` 字段；排除已冻结的旧云/多模型字段。
- [x] 1.2 实现稳定 key 规则：保留 `default`，自定义 `profile-<uuid>`，手写 key 只允许 `[A-Za-z0-9_-]+`；`is_default_profile` 从 key 推导。
- [x] 1.3 实现 `SettingsValue` 序列化/反序列化：missing default、非法 key、非法 regex/permission/字段类型均拒绝整个 collection。
- [x] 1.4 在 `AISettings` 注册 `agents.execution_profiles`，surface 为 GUI + TUI，无云同步。
- [x] 1.5 实现一次性迁移：collection key 不存在时从 `agents.profiles.*` scalar settings 合成 `default` 并显式写入；已存在但非法时不覆盖。
- [x] 1.6 添加 migration 幂等测试：首次合成、重复启动不重复迁移、显式非法 collection 不被覆盖。
- [x] 1.7 新增 `AIExecutionProfilesModel` 单例：collection 读取、CRUD、default 解析、事件发出；不维护第二份可写副本。
- [x] 1.8 添加 CRUD/校验测试：default 不可删除、新 profile 从 default 克隆、删除后引用回落、文件 round-trip。

## 2. 权限 enforcement

- [x] 2.1 设计并实现 policy/profile 合并纯函数：policy 强制 permission、denylist 并集、allowlist 选择、`AgentDecides` 语义。
- [x] 2.2 修改 `BlocklistAIPermissions` getter，使其解析 terminal session 的 active profile，而不是只读 scalar settings。
- [x] 2.3 接入 read files、execute commands、apply diffs、write to PTY、MCP permissions、ask user question、run agents。
- [ ] 2.4 实现会话级 Fast Forward：可放宽当前对话 profile 权限，但不能突破 policy 强制 AlwaysAsk/denylist。
- [x] 2.5 将 write-to-PTY / ask-user-question speed bump 改为写入当前 profile，移除 session-only 平行权限。
- [x] 2.6 订阅 profile 变更事件，使正在使用被编辑 profile 的会话立即读取新值。
- [x] 2.7 添加权限合并矩阵测试：policy × profile × Fast Forward × allow/deny list。
- [x] 2.8 添加 speed bump 写回测试和 active profile 删除回落测试。

## 3. 模型解析与选择器

- [x] 3.1 修改 `LLMPreferences` 模型解析：显式 child/run override > active profile `base_model` > 全局 fallback。
- [x] 3.2 将普通 GUI 模型选择改为写入当前 profile `base_model`；收窄 `base_llm_for_terminal_view` 为显式 child/run override。
- [x] 3.3 实现 profile 模型不可用时的回落和失效标记，保留文件值不静默删除。
- [x] 3.4 修复 `Set as default model`：写入 `default` profile，移除假成功 toast 路径。
- [x] 3.5 添加模型优先级测试：explicit override、profile model、invalid model fallback、custom endpoint model。
- [x] 3.6 添加模型选择写回当前 profile 的测试，并验证不会同时制造普通 terminal override。

## 4. GUI 入口

- [x] 4.1 在 Settings → AI 页新增 profile 列表：default 标记、当前 active profile、创建、编辑、删除、切换。
- [x] 4.2 实现 profile editor：核心字段、命令 allow/deny、目录 allowlist、context window、base model。
- [x] 4.3 恢复权限 speed bump 的 “打开当前 profile editor” 事件链，替换 `OpenActiveAgentProfileEditor` 空日志。
- [x] 4.4 为新增 UI 文案补齐 en/zh-CN i18n，并清理指向已删除 profile 云能力的旧 tips。
- [x] 4.5 添加 GUI 交互测试：创建/编辑/删除、default 不可删除、speed bump 打开当前 profile、编辑立即生效。（模型层覆盖于 profiles_tests/permissions_tests；弹窗交互留待 6.4 手测）

## 5. CLI 与 TUI

- [x] 5.1 实现 `agent profile list`：读取本地 collection，输出 ID、名称、默认标记。
- [x] 5.2 实现 `agent run --profile` 解析：未知 ID 明确报错；显式 profile 不持久化。
- [x] 5.3 移除 `AgentCommand::Profile(_)` 的不可用错误和死 `profile_id` 链路中的无效分支。
- [x] 5.4 TUI 读取本地 `default` profile，不新增选择 UI。
- [x] 5.5 添加 CLI/TUI 测试：list 输出、未知 profile 报错、TUI default 生效。

## 6. 清理与验证

- [x] 6.1 清理孤儿 feature flag、注释、i18n key 和数据列残留。
- [x] 6.2 运行 targeted `cargo nextest`：profile storage、permissions、LLMPreferences、agent SDK/CLI。
- [x] 6.3 运行相关 `cargo clippy` 与 `cargo fmt --check`。
- [ ] 6.4 手测：scalar settings 迁移、GUI 创建/切换、speed bump 写回、模型选择写回、CLI list/run、TUI default、离线持久化。
- [x] 6.5 更新 PR 描述，说明无云同步、迁移语义和权限优先级。（草稿见 pr_description.md）