## ADDED Requirements

### Requirement: 终端会话必须解析 active profile

系统 SHALL 为每个终端会话解析 active profile。未显式覆盖时使用 `default`；显式覆盖只保存在内存中，重启后 MUST 回到 `default`。

#### Scenario: 会话切换 profile

- **WHEN** 用户把终端会话从 `default` 切换到 `code-review`
- **THEN** 该会话的后续权限和模型解析 MUST 使用 `code-review`
- **AND** 其他未覆盖会话 MUST 继续使用各自 active profile

#### Scenario: 重启后恢复 default

- **WHEN** 应用重启且会话没有新的显式 profile 选择
- **THEN** 会话 MUST 使用 `default`

### Requirement: TUI 只能使用 default profile

TUI MUST 读取本地 `default` profile，MUST NOT 提供 profile 选择 UI，也 MUST NOT 读取 GUI surface 的 settings 文件。

#### Scenario: TUI 启动

- **WHEN** TUI 启动且本地 collection 有效
- **THEN** TUI agent MUST 使用 TUI 本地 `default` profile

### Requirement: CLI 显式 profile 必须可解析且未知 ID 报错

CLI SHALL 支持 `agent profile list` 读取本地 collection，并支持 `agent run --profile ID` 解析指定 profile。显式 ID 不存在时命令 MUST 明确失败，MUST NOT 静默回落 `default`。

#### Scenario: 列出 profiles

- **WHEN** 用户运行 `agent profile list`
- **THEN** 输出 MUST 包含 profile ID、名称和默认标记

#### Scenario: 运行指定 profile

- **WHEN** 用户运行 `agent run --profile code-review`
- **THEN** 本次 agent run MUST 使用 `code-review` 的模型和权限
- **AND** CLI MUST NOT 把 profile 修改持久化

#### Scenario: 未知 profile

- **WHEN** 用户运行 `agent run --profile missing`
- **THEN** 命令 MUST 返回包含 profile ID 的错误
- **AND** agent MUST NOT 启动

### Requirement: 删除 profile 后引用必须回落 default

当用户删除一个正在被会话使用的非默认 profile 时，系统 MUST 立即让这些会话回落 `default`。

#### Scenario: 删除活动 profile

- **WHEN** 用户删除 `safe`，且某终端会话正在使用 `safe`
- **THEN** 该会话下一次权限/模型解析 MUST 使用 `default`
- **AND** UI MUST 显示当前 active profile 已变为 `default`