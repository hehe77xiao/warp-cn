## ADDED Requirements

### Requirement: Profile 权限必须受 policy 硬上限约束

系统 SHALL 从当前 active profile 读取 agent autonomy 权限，并 MUST 将 plan/sandbox policy 作为硬上限。Profile MUST NOT 放开 policy 禁止或强制询问的动作。

#### Scenario: Profile 允许但 policy 禁止

- **WHEN** profile 将 `execute_commands` 设为 `always_allow`
- **AND** policy denylist 包含 `rm`
- **THEN** `rm` MUST 仍然需要用户确认

#### Scenario: Policy 强制权限

- **WHEN** policy 对 `read_files` 强制 `always_ask`
- **THEN** 无论 profile 如何配置，读取文件 MUST 按 `always_ask` 处理

### Requirement: Allowlist 与 denylist 必须按安全规则合并

系统 MUST 将 policy 与 profile 的命令 denylist 取并集。Profile allowlist MUST 只在 policy 允许范围内生效；policy 明确提供 allowlist 时 MUST 以 policy 为准。

#### Scenario: 用户添加 allowlist

- **WHEN** policy 未强制 allowlist
- **AND** profile allowlist 包含 `cargo test`
- **THEN** `cargo test` MUST 可按 profile 的 `execute_commands` 语义自动执行

#### Scenario: Allowlist 命中 denylist

- **WHEN** 某命令同时出现在 profile allowlist 和 policy denylist
- **THEN** denylist MUST 胜出

### Requirement: Fast Forward 只能放宽当前对话且受 policy 限制

会话级 auto-execute / run to completion MUST 只影响当前对话，可以放宽 profile 权限，但 MUST NOT 突破 policy 强制 AlwaysAsk 或 policy denylist。

#### Scenario: Fast Forward 放宽 profile

- **WHEN** 当前对话启用 auto-execute
- **AND** profile 对某动作要求 `always_ask`
- **THEN** 该动作可在当前对话自动执行

#### Scenario: Fast Forward 不能突破 policy

- **WHEN** 当前对话启用 auto-execute
- **AND** policy 对某命令强制询问
- **THEN** 该命令 MUST 仍然询问用户

### Requirement: Speed bump 必须写入当前 profile

权限 speed bump 中直接选择权限 MUST 写入当前 active profile，MUST NOT 维护与 profile 平行的 session-only 权限来源。

#### Scenario: 修改 write-to-PTY 权限

- **WHEN** 用户在 speed bump 中把 write-to-PTY 改为 `always_allow`
- **THEN** 当前 active profile 的 `write_to_pty` MUST 持久化为 `always_allow`
- **AND** 使用该 profile 的其他会话 MUST 立即读取新值

### Requirement: Profile 编辑必须立即生效

用户编辑 profile 后，正在使用该 profile 的会话 MUST 在下一次权限判定时读取新值，MUST NOT 等待新会话或重启。

#### Scenario: 编辑执行权限

- **WHEN** 用户把活动 profile 的 `execute_commands` 从 `always_ask` 改为 `always_allow`
- **THEN** 使用该 profile 的会话下一次命令权限判定 MUST 使用 `always_allow`