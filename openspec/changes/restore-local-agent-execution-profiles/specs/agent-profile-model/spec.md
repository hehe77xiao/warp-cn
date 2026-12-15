## ADDED Requirements

### Requirement: 模型解析必须遵循显式选择优先

系统 SHALL 按以下顺序解析 agent 模型：显式 child/run override > 当前 active profile `base_model` > 全局 fallback。

#### Scenario: Profile 模型生效

- **WHEN** 会话没有显式模型 override
- **AND** active profile 的 `base_model` 可用
- **THEN** agent 请求 MUST 使用该 profile 模型

#### Scenario: 显式 override 优先

- **WHEN** child/run 显式选择模型 A
- **AND** active profile 的 `base_model` 为模型 B
- **THEN** 该次运行 MUST 使用模型 A

#### Scenario: Profile 模型不可用

- **WHEN** active profile 的 `base_model` 不在当前可用模型集合中
- **THEN** 系统 MUST 回落全局 fallback
- **AND** UI MUST 标记 profile 模型选择已失效
- **AND** 文件中的 `base_model` MUST 保留，不被静默删除

### Requirement: 普通模型选择必须写入当前 profile

GUI 普通模型选择 SHALL 更新当前 active profile 的 `base_model`。`base_llm_for_terminal_view` MUST 只用于显式 child/run override，MUST NOT 承接普通终端模型选择。

#### Scenario: 终端选择模型

- **WHEN** 用户在终端模型选择器中选择模型 A
- **THEN** 当前 active profile 的 `base_model` MUST 持久化为模型 A
- **AND** MUST NOT 额外创建普通 terminal override

### Requirement: Set as default 必须持久化到 default profile

`Set as default model` MUST 写入 `default` profile 的 `base_model`，MUST NOT 只显示成功 toast 而不持久化。

#### Scenario: 设置默认模型

- **WHEN** 用户从 Settings 为 default profile 选择模型 A
- **THEN** `agents.execution_profiles.default.base_model` MUST 写入模型 A
- **AND** 后续使用 `default` 的会话 MUST 解析到模型 A