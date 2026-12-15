## ADDED Requirements

### Requirement: 本地 profile collection 必须持久化在 settings.toml

系统 SHALL 将 AI execution profiles 作为一个结构化本地 setting 存储在 `agents.execution_profiles`。GUI 与 TUI MUST 使用相同 schema，但各自 surface 的本地 `settings.toml` 独立。系统 MUST NOT 将 profile collection 同步到云。

#### Scenario: 新建自定义 profile

- **WHEN** 用户创建一个名为 `Code Review` 的 profile
- **THEN** collection MUST 包含 `default` 和 `profile-<uuid>` 两个条目
- **AND** 新 profile 的权限和模型 MUST 从 `default` 克隆
- **AND** 变更 MUST 写入当前 surface 的 `settings.toml`

#### Scenario: 无网络也能持久化

- **WHEN** 设备离线时用户编辑 profile
- **THEN** 编辑 MUST 成功写入本地文件
- **AND** MUST NOT 发起任何云同步请求

### Requirement: default profile 必须保留且不可删除

系统 MUST 使用保留 key `default` 标识默认 profile。`is_default_profile` MUST 从 key 推导，MUST NOT 信任序列化数据中的字段。

#### Scenario: 删除 default profile

- **WHEN** 用户尝试删除 `default`
- **THEN** 操作 MUST 被拒绝
- **AND** 现有 session MUST 继续使用 `default`

### Requirement: collection 必须整体校验

系统 MUST 要求 collection 包含 `default`，所有 key MUST 匹配 `[A-Za-z0-9_-]+`，所有 regex、permission 和字段类型 MUST 有效。任一非法条目 MUST 使整个 collection 无效。

#### Scenario: 冷启动遇到非法 collection

- **WHEN** 启动时 `agents.execution_profiles` 无法解析
- **THEN** 系统 MUST 使用内置默认 collection
- **AND** MUST 显示 settings 错误
- **AND** MUST NOT 静默覆盖原文件

#### Scenario: 热更新遇到非法 collection

- **WHEN** 文件监听发现新 collection 非法
- **THEN** 系统 MUST 保留 last-known-good collection
- **AND** MUST 抑制对该 key 的写回，直到文件修复

### Requirement: 旧 scalar settings 只能一次性迁移

系统 MUST 仅在 `agents.execution_profiles` key 不存在时，从 `agents.profiles.*` scalar settings 合成 `default` profile 并显式写入。迁移后系统 MUST 不再以 scalar settings 作为运行时权限来源。

#### Scenario: 首次升级

- **WHEN** 用户升级到包含本功能的构建且 collection 不存在
- **THEN** `default` MUST 从现有 allowlist、denylist、directory allowlist 和当前有效默认模型合成
- **AND** 写入后再次启动 MUST NOT 重复迁移

#### Scenario: 用户后续编辑 profile

- **WHEN** collection 已存在且用户修改 `default`
- **THEN** 新值 MUST 只写入 collection
- **AND** 旧 scalar key MUST NOT 再次覆盖该修改