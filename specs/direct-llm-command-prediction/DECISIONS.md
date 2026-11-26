# Decisions — direct-llm-command-prediction

Settled during requirements discussion. Do not re-litigate these without a user request; each entry records the rejected alternatives and why.

## 1. 触发语义：一次性触发

按一次快捷键 = 一次模型请求，之后回到本地模式。

- 拒绝"粘性 AI 模式"：每个 keystroke 打一次远端模型，延迟与 API 费用不可控。
- 拒绝"两者都要"：一期不做粘性开关。

## 2. 覆盖场景：零状态 + 带前缀

需要启用 `partial_next_command_suggestions`（`app/Cargo.toml:909`）。

- 已知代价：启用后边打字的本地建议算法从"最近一条前缀匹配"变为"富历史投票"，是全局行为变化，不只影响快捷键用户。用户明确接受。
- 拒绝"只做零状态"：用户要求带前缀能力。

## 3. 键位：`ctrl-shift-space`，与现有绑定谓词共存

演进过程（重要，避免后续会话重新提出被否决的键）：

- `ctrl+cmd+space` 被否决：macOS 系统级 Character Palette，且 Warp 已注册为不可覆盖的 `FixedBinding`（`app/src/editor/view/mod.rs:468`、`app/src/notebooks/editor/view.rs:581`）。
- `ctrl+option+space` 被否决：Apple 文档写明它是"Select next source in Input menu"系统默认键，即输入法切换，对中文用户是高频键且被系统拦截。
- `shift+space` 被否决：Warp 全仓从不绑定裸 space（纯文本输入键不进 keymap）；`shift+space` 会吞掉空格，且"打完大写没松 Shift 就按空格"是终端高频误触路径。
- 最终 `ctrl-shift-space`：macOS 无系统默认；应用内被 `terminal:ask_ai_assistant` / `AttachSelectionAsAgentModeContext` 占用，但两者谓词都要求有选区，与新绑定的"无选区"谓词互斥。用户选择共存方案，拒绝"抢占并给 Attach 改键"。

## 4. 展示：复用 ghost text + 现有接受键

- 拒绝"候选列表菜单"：需要新 UI 组件。
- 拒绝"直接写入输入框"：缺少预览确认环节。

## 5. 加载态：灰色占位提示

- 拒绝"无加载态静默等待"：LLM 秒级延迟，用户会重复按键。
- 代价：现有 ghost text 无 pending 状态，需新增渲染（`app/src/editor/view/element.rs:1440-1474`）。

## 6. 输出：单条命令

- 拒绝"多条 + 循环切换"：`CycleNextCommandSuggestion` 不在 default，且 `next_command_model.rs:279-281` 是空实现。列入 follow-up。

## 7. 模型：复用 `DirectBackendConfig` 的 active provider

- 拒绝"预测专用模型配置"：一期不加设置项。列入 follow-up。
- 拒绝"环境变量指定"：env 路径（`direct_backend/mod.rs:102-128`）只用于开发验证，不作为产品形态。

## 8. 能力落点：`LlmBackend` 新增 `predict_next_command`

- 拒绝"复用 `generate_commands_from_natural_language`"：最快出效果但语义歪，用户选择正式形态。
- 拒绝"先做 spike"：用户选择直接写 spec 后实现。

## 9. 隐私：过滤敏感历史条目 + 开关文案披露

- 拒绝"一期不过滤"与"只发命令不发输出"：用户选择过滤 password/token/secret/key 类条目，同时保留 block 输出摘要作为上下文。

## 10. 失败：15 秒超时静默回落本地

- 拒绝"失败显式提示"：降级结果与未开启 AI 时一致，无需打扰用户。
- 拒绝"不设超时"。
- 2026-11-26 修订：原为 3 秒。实测自托管推理网关（LM Studio 类）连一次小请求都要 3 秒以上，预测请求的 prompt 更大，3 秒等于必然全部超时回落、功能不可用。改为 15 秒。
- 同期修订：`max_tokens` 由 128 提到 512。推理模型把预算花在隐藏思考上，128 时 HTTP 200 但 `content` 为空，被当成失败。

## 11. 开关：Settings → AI 页，默认关闭

- 拒绝"放 Direct Backend 配置页"与"两处入口"。
- 按 `AGENTS.md` 要求必须同步 Command Palette enable/disable 条目与 context flag。

## 12. 无历史时：允许，用会话输出做上下文

- 拒绝"提示无上下文"：新会话也应可用。

## 13. 默认行为：取消自动兜底调用 LLM

上游在本地历史没命中时会自动调模型（`next_command_model.rs:501-513`、`:584-596`）。本产品移除这两处，使默认路径零网络请求。这是与上游的关键分叉。
