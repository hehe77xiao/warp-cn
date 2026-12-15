## ADDED Requirements

### Requirement: Settings AI 页必须提供 profile 管理

系统 SHALL 在 Settings → AI 页提供 execution profile 管理入口，包括 profile 列表、default 标记、当前 active profile、创建、编辑、删除和切换。

#### Scenario: 创建并切换 profile

- **WHEN** 用户创建一个新 profile 并把它设为当前终端 active profile
- **THEN** 新 profile MUST 出现在列表和选择器中
- **AND** 当前终端 MUST 立即使用该 profile

#### Scenario: 删除自定义 profile

- **WHEN** 用户删除一个非 default profile
- **THEN** 该 profile MUST 从列表和 `settings.toml` 移除
- **AND** default profile MUST 仍可编辑

### Requirement: 权限 speed bump 必须能打开当前 profile editor

权限请求中的 “Open profile editor” 入口 MUST 打开当前 active profile 的编辑器，MUST NOT 只记录日志或无响应。

#### Scenario: 从权限请求打开编辑器

- **WHEN** 用户在 agent 权限 speed bump 中选择打开 profile editor
- **THEN** 系统 MUST 打开当前 active profile 的编辑视图
- **AND** 编辑结果 MUST 写回该 profile

### Requirement: CLI 必须恢复 profile 命令

CLI SHALL 恢复 `agent profile list`，并让 `agent run --profile` 真正解析本地 profile。系统 MUST NOT 保留 “execution profiles are not available in this build” 这类不可用错误。

#### Scenario: CLI 列表与运行

- **WHEN** 用户运行 `agent profile list` 和 `agent run --profile <id>`
- **THEN** list MUST 输出本地 profiles
- **AND** run MUST 使用指定 profile 的模型和权限

### Requirement: 旧残留必须清理

实现 MUST 清理与旧 profile 云能力相关的死事件链、假成功路径、不可用 CLI 报错、过期注释和不再可达的 i18n/tips。

#### Scenario: 默认模型入口不再假成功

- **WHEN** 用户执行 `Set as default model`
- **THEN** 系统 MUST 持久化 default profile 模型
- **AND** MUST NOT 依赖 “不持久化” 的兼容注释或假成功 toast