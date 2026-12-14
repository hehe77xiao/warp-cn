# 云端功能与封锁机制

本文档盘点当前源码中**仍存在的云端相关功能**：哪些已彻底移除、哪些代码保留但被通道层黑洞化而不可用、哪些被 direct 模式 stub、哪些是纯本地实现。

**一句话总结**：所有 Warp 官方云端功能（账号、Drive、云 Agent、会话分享、语音转写、遥测、远程服务器）的实现代码均完整保留，但 OSS 通道在启动时把所有云端端点统一黑洞化指向 `127.0.0.1:9`，运行时不可达且无用户开关。实际可用的外部网络只有三类：用户自备的 LLM API、GitHub（更新 / code review）、第三方 MCP OAuth。

## 封锁机制（总闸）

| 环节 | 位置 | 说明 |
|------|------|------|
| 黑洞配置 | `crates/warp_core/src/channel/config.rs:71` `WarpServerConfig::blackhole()` | `server_root_url = https://127.0.0.1:9`（常量 `BLACKHOLE_ROOT_URL`，:84）、`rtc = ws://127.0.0.1:9/graphql/v2`、`session_sharing = None`、`firebase_auth_api_key = ""` |
| Oz 黑洞 | `config.rs:106` `OzConfig::blackhole()` | ambient agent / cloud environment 的 Oz 端点同样黑洞化 |
| 封锁开关 | `crates/warp_core/src/channel/state.rs:143` `set_cloud_services_blocked()` | 唯一调用点 `app/src/settings/privacy.rs:257`，硬编码 `true`，**无 UI 开关** |
| OSS 二进制 | `app/src/bin/oss.rs:22-27`、`crates/warp_tui/src/bin/oss.rs` | 启动即注入 blackhole 配置；`telemetry_config` / `crash_reporting_config` / `autoupdate_config` / `mcp_static_config` 全部 `None` |
| 禁止覆盖 | `crates/warp_core/src/channel/mod.rs:43` `allows_server_url_overrides()` | Stable / Preview / Oss 返回 false，无法用 `--server-root-url` / 环境变量改回 |

生产端点仅以常量形式存在于源码：`config.rs:57` `production()`（`app.warp.dev` / `rtc.app.warp.dev` / `sessions.app.warp.dev` / Firebase key）、`config.rs:100`（`oz.warp.dev`）。

## 一、已彻底移除的云端路径

| 功能 | 状态 | 证据 |
|------|------|------|
| Warp 云端 Agent 后端 | 无条件改走 Direct LLM，无云端 fallback | `app/src/ai/agent/api/impl.rs:145`（注释「the Warp cloud Agent Mode backend is removed」）；`warp_multi_agent_client` crate 已删除（commit `07ffae277`） |
| 登录 UI | 整删（约 -7935 行）：login slide、auth view、token 粘贴 modal、web handoff 等 | commit `21aa55422`；`app/src/auth/` 仅剩 `auth_manager.rs` / `mod.rs` / `user_properties.rs` |
| 鉴权请求 | `skip_login`（由 `direct_llm_backend` feature 引入）下所有需 token 的请求硬失败 | `crates/warp_server_client/src/auth/session.rs:242-243` 直接 `bail!` |
| 官方自动更新 | `Channel::Oss` 直接 return，由 GitHub Releases 更新接管 | `app/src/autoupdate/mod.rs:144` |

Direct 模式的启用链：`app/Cargo.toml:832` `direct_llm_backend = ["skip_login", "local_computer_use", "agent_mode_computer_use", "ai/direct_llm_backend"]`，**在 default features 内**（`app/Cargo.toml:503` 起）；运行时 flag `DirectLlmBackend`（`crates/warp_features/src/lib.rs:830`）在 `RELEASE_FLAGS`，`app/src/features.rs:22-28` 对 `Channel::Oss` 强制加载。

## 二、代码保留、但被黑洞阻断（实际不可用）

| 功能 | 入口 / 证据 | 说明 |
|------|-------------|------|
| Warp Drive 云对象同步 | `app/src/cloud_object_models/mod.rs:12-26`（workflow、notebook、folder、mcp、env_vars、ai_execution_profile、ai_fact、cloud_agent_config、cloud_environment、scheduled_ambient_agent、preference、user_profile、workflow_enum 共 13 类）；网络出口 `app/src/server/server_api.rs:555-676` | 全部走 `ChannelState::server_root_url()` → 黑洞；同步 / 刷新实际失败，仅本地 SQLite 缓存（`app/src/cloud_object_persistence/objects.rs`）可用；Drive 链接 UI 仍生成（`cloud_object/mod.rs:646`） |
| 会话分享 | `config.rs:75` `session_sharing = None`；`creating_shared_sessions` 不在 default features（仅 `viewing_shared_sessions`） | 创建分享禁用；`session-sharing-protocol` 类型仍被 `ai/ambient_agents/task.rs` 等引用 |
| 语音转写 | `app/src/server/voice_transcriber.rs:29`（Provider::Wispr）→ `server_api.rs:1073` POST `{server_root_url}/ai/transcribe` | `crates/voice_input/` 仅本地麦克风采集（cpal），无本地转写引擎 |
| SSH 远程服务器 | feature `SshRemoteServer` 开启；`crates/remote_server/src/setup.rs:602` `download_url() = {server_root_url}/download/cli` | 黑洞下无法安装远端 daemon；`setup.rs:617` OSS 回退 `"dev"` 并留 TODO |
| 遥测 / 崩溃上报 | Rudder 链完整存在（`app/src/server/telemetry/mod.rs`、`telemetry_ext.rs`）；Sentry 同理 | OSS 下 config 为 `None` → 目的地为空（`state.rs:356-379`）、`is_telemetry_available() == false` 隐藏 UI（`state.rs:248`）；`script/macos/bundle` 对 OSS 去掉 `cocoa_sentry` |
| 云端实验 | `app/src/server/experiments/model.rs` `ServerExperiments` | 仅由登录响应（`GetUser`）填充，无登录即无数据；本地静态实验层仍在（`app/src/experiments/`） |
| Computer Use（云 agent）/ Workflow agent / Factory MCP | flag `AgentModeComputerUse` 等默认开（`crates/warp_features/src/lib.rs:342`） | 依赖 Oz 云（黑洞）→ 不可用；direct 模式仅本地 computer use（见下） |

## 三、Direct 模式下的显式 stub（空响应）

`app/src/server/server_api.rs` 中 4 处 `#[cfg(feature = "direct_llm_backend")]` early-return：

| 行号 | 方法 | 返回 |
|------|------|------|
| :936-938 | `generate_ai_input_suggestions` | `Ok(Default::default())` |
| :966-968 | `get_relevant_files` | `Ok(Default::default())` |
| :997-999 | `generate_am_query_suggestions` | `Ok(Default::default())` |
| :1037 | `predict_am_queries` | 空 suggestion |

Direct 模式仅实现 11 个工具（`app/src/server/direct_backend/multi_agent/tool_schema.rs:236`）：read_files、run_shell_command、grep、file_glob、apply_file_diffs、ask_user_question、write_to_long_running + read_output、transfer_control、read_mcp_resource、call_mcp_tool。

另有未接线的预留：`app/src/server/direct_backend/computer_use_adapter.rs` 自述「dead code on purpose … wired by M4.2+」。

## 四、纯本地 / 非 Warp 云的外联

| 功能 | 说明 |
|------|------|
| MCP（客户端执行） | 本地子进程起 server（`crates/mcp/src/runtime.rs:188`）；文件型 MCP `app/src/ai/mcp/file_based_manager.rs`；OAuth 目标是第三方（github.com 等，`crates/mcp/src/oauth.rs:23`），凭据本地加密存储（macOS AES-256-GCM `crates/warpui_extras/src/secure_storage/mac.rs`、Windows DPAPI `windows.rs`） |
| Computer Use（本地录制） | `crates/computer_use/` 纯本地屏幕录制 / overlay，无网络 |
| Code review | 本地 git + GitHub API（github.com，非 Warp 云）+ AI 走用户自备 provider |
| 自动更新 | GitHub Releases + minisign（`app/src/github_update/mod.rs:60`，`api.github.com/repos/Heartcoolman/warp-cn/releases/latest`，`WARP_UPDATE_REPO` 可覆盖） |
| 其余 warp.dev 引用 | 均为浏览器文档链接（docs.warp.dev、oz.warp.dev 说明页，如 `terminal/view.rs`、`ai/conversation_details_panel.rs`）或本地用途（secure_storage 用 releases.warp.dev 字符串作加密 key 材料，不发请求） |

## 五、残留问题（待处理）

1. **本地 CLI 子 harness 仍调云端**：`app/src/pane_group/pane/local_harness_launch.rs:252` 调 `create_agent_task`（云面），无 direct 短路 → 黑洞下会失败。疑似缺陷。
2. **`auth_manager.rs:78` `refresh_user()`** 仍连官方服务器（`auth_client.fetch_user()`），由 CLI `RefreshUser` / `ApiKey` 触发（`app/src/lib.rs:1391`）→ 必然失败。
3. **RTC/SSE 疑似死链**：`server_api.rs:557-648` `stream_agent_events*` 未找到 app 侧调用点。
4. **Drive 链接 UI 残留**：云对象仍生成 `{channel}/drive/...` 链接（`cloud_object/mod.rs:646`），点击后无法打开。

## 核实说明

- 结论基于源码静态分析与 `git log`（`d3e6f72a9` 封锁硬编码、`07ffae277` Agent 直连无条件化、`21aa55422` 删登录 UI），未做编译 / 运行时验证。
- `server_api/ai.rs`（2173 行云面）是否全部死链未逐一验证，仅确认上述 4 处有 early-return。
- `remote_code_review`、`factory_mcp` 等 flag 默认开但依赖 Oz，对应 UI 是否被 fork 额外隐藏未逐条确认。
- `voice_input` / `gui` feature 是否在默认 OSS 构建中编译未确认（不影响结论：转写端点已黑洞）。