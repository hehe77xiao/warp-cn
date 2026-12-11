# 云平台设置页字符串（环境、Oz Cloud API 密钥）。
# Keys MUST start with `settings-platform-`.



# 环境表单
settings-environments-form-setup-help = 设置命令会独立运行。每条命令都在工作区根目录（/workspace）下执行。若命令之间存在依赖，请用 && 连接。
settings-environments-form-description-label = 描述
settings-environments-form-repos-label = 仓库
settings-environments-form-loading = 加载中...
settings-environments-form-auth-with-github = 使用 GitHub 授权
settings-environments-form-retry = 重试
settings-environments-form-repo-input-help = 输入 owner/repo 并按回车添加，或从下拉框选择。
settings-environments-form-missing-repo = 缺少仓库？
settings-environments-form-configure-on-github = 在 GitHub 上配置访问权限
settings-environments-form-no-repos-found = 未找到仓库

# 环境页（列表 / 空状态 / 卡片）

# update_environment_form.rs
settings-environments-update-form-name-placeholder = 环境名称
settings-environments-update-form-docker-image-placeholder = 例如 python:3.11, node:20-alpine
settings-environments-update-form-repos-placeholder-authed = 输入仓库（格式：owner/repo）
settings-environments-update-form-repos-placeholder-unauthed = 粘贴仓库 URL
settings-environments-update-form-button-create = 创建
settings-environments-update-form-button-save = 保存
settings-environments-update-form-button-create-environment = 创建环境
settings-environments-update-form-button-save-environment = 保存环境
settings-environments-update-form-button-edit-environment = 编辑环境
settings-environments-update-form-button-delete-environment = 删除环境
settings-environments-update-form-error-load-github-repos = 无法加载 GitHub 仓库。你可以粘贴仓库 URL，或重试。
settings-environments-update-form-error-load-github-repositories = 加载 GitHub 仓库失败
settings-environments-update-form-error-suggest-docker-image = 推荐 Docker 镜像失败
settings-environments-update-form-error-suggest-docker-image-with-error = 推荐 Docker 镜像失败：{$error}
settings-environments-update-form-error-suggest-unknown-response = suggestCloudEnvironmentImage 返回了未知响应
settings-environments-update-form-label-name = 名称
settings-environments-update-form-label-setup-commands = 安装命令
settings-environments-update-form-label-docker-image-reference = Docker 镜像引用
settings-environments-update-form-suggest-image-generating = 生成中…
settings-environments-update-form-suggest-image-button = 推荐镜像
settings-environments-update-form-suggest-image-tooltip = Warp 将根据所选仓库推荐 Docker 镜像。
settings-environments-update-form-button-authenticate = 授权
settings-environments-update-form-grant-github-access = 你需要授权访问 GitHub 仓库才能让 Warp 推荐 Docker 镜像
settings-environments-update-form-button-launch-agent = 启动 Agent
settings-environments-update-form-no-good-match = 未找到合适的匹配。建议为这些仓库使用自定义 Docker 镜像。

# delete_environment_confirmation_dialog.rs

# transfer_ownership_confirmation_modal.rs

# agent_assisted_environment_modal.rs
settings-platform-custom-endpoint-description = 在下方填写端点信息。你可以从该端点添加任意数量的模型，也可以为模型选择器中的输入设置别名。
