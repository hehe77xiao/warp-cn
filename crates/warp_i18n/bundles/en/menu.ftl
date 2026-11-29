# Top-level menu bar entries: app/file/edit/view/tab/blocks/ai/drive/window/help.
# Keys MUST start with `menu-` (spec: client-string-localization, Bundle namespace).

# Top-level menu titles.
menu-app-warp = Warp
menu-app-file = File
menu-app-edit = Edit
menu-app-view = View
menu-app-tab = Tab
menu-app-blocks = Blocks
menu-app-ai = AI
menu-app-drive = Drive
menu-app-window = Window
menu-app-help = Help

# App (Warp) menu.
menu-app-preferences = Preferences
menu-app-privacy-policy = Privacy Policy...
menu-app-debug-submenu = Debug
menu-app-set-as-default-terminal = Set Warp as Default Terminal
menu-app-log-out = Log out

# File menu.
menu-file-new-window = New Window
menu-file-new-terminal-tab = New Terminal Tab
menu-file-new-agent-tab = New Agent Tab
menu-file-reopen-closed-session = Reopen closed session
menu-file-launch-configurations = Launch Configurations
menu-file-launch-config-save-new = Save New...
menu-file-open-recent = Open Recent

# Edit menu.
menu-edit-use-warps-prompt = Use Warp's Prompt
menu-edit-copy-on-select = Copy on Select within the Terminal
menu-edit-synchronize-inputs = Synchronize Inputs

# View menu.
menu-view-toggle-mouse-reporting = Toggle Mouse Reporting
menu-view-toggle-scroll-reporting = Toggle Scroll Reporting
menu-view-toggle-focus-reporting = Toggle Focus Reporting
menu-view-compact-mode = Compact Mode

# Blocks menu — debug toggles whose label flips with state.
menu-blocks-debug-show-bootstrap = Show Initialization Block
menu-blocks-debug-hide-bootstrap = Hide Initialization Block
menu-blocks-debug-show-in-band = Show In-band Command Blocks
menu-blocks-debug-hide-in-band = Hide In-band Command Blocks
menu-blocks-debug-show-ssh = Show Warpified SSH Blocks
menu-blocks-debug-hide-ssh = Hide Warpified SSH Blocks

# Debug submenu.
menu-debug-shell-enable = Enable Shell Debug Mode (-x) for New Sessions
menu-debug-shell-disable = Disable Shell Debug Mode (-x) for New Sessions
menu-debug-in-band-enable = Enable In-band Generators for New Sessions
menu-debug-in-band-disable = Disable in-band generators for new sessions
menu-debug-pty-enable = Enable PTY Recording Mode (warp.pty.recording)
menu-debug-pty-disable = Disable PTY Recording Mode (warp.pty.recording)
menu-debug-toggle-network-status = Manually Toggle Network Status
menu-debug-export-settings-csv = Export Default Settings as CSV to home dir
menu-debug-create-anonymous-user = Create anonymous user

# Help menu.
menu-help-feedback = Send Feedback...
menu-help-documentation = Warp Documentation...
menu-help-github-issues = GitHub Issues...
menu-help-slack-community = Warp Slack Community...

# Context menu / pane actions.
menu-context-cut = Cut
menu-context-copy = Copy
menu-context-paste = Paste
menu-context-split-pane-right = Split pane right
menu-context-split-pane-left = Split pane left
menu-context-split-pane-down = Split pane down
menu-context-split-pane-up = Split pane up
menu-context-minimize-pane = Minimize pane
menu-context-maximize-pane = Maximize pane
menu-context-close-pane = Close pane

# Accessibility labels and instructions.
menu-a11y-selected = { $item } Selected
menu-a11y-expanded = { $item } Expanded
menu-a11y-submenu-expanded = Submenu Expanded
menu-a11y-submenu-closed = Submenu Closed
menu-a11y-menu-closed = Menu Closed
menu-a11y-action-selected = Action Selected
menu-a11y-instructions-submenu-open = Press the up key or the down key to select a menu item. Press the right key to open the submenu
menu-a11y-instructions-submenu = Press the up key or the down key to select a menu item
menu-a11y-instructions-open = Press the right key to open the selected submenu
menu-a11y-instructions-close-submenu = Removing focus from a submenu will close the submenu
menu-a11y-instructions-close-menu = Press the escape key to close the menu
menu-a11y-instructions-enter = Press the enter key to execute the selected menu item action

# Right-corner user menu
menu-user-whats-new = What's new
menu-user-settings = Settings
menu-user-keyboard-shortcuts = Keyboard shortcuts
menu-user-documentation = Documentation
menu-user-feedback = Feedback
menu-user-view-warp-logs = View Warp logs
menu-user-slack = Slack
menu-user-sign-up = Sign up
menu-user-upgrade = Upgrade
menu-user-invite-a-friend = Invite a friend
menu-user-log-out = Log out

# Workspace menus and tab context menus.
menu-workspace-search-repos = Search repos
menu-workspace-search-tabs = Search tabs...
menu-workspace-rearrange-toolbar-items = Re-arrange toolbar items
menu-workspace-agent = Agent
menu-workspace-terminal = Terminal
menu-workspace-cloud-oz = Cloud Oz
menu-workspace-local-docker-sandbox = Local Docker Sandbox
menu-workspace-new-worktree-config = New worktree config
menu-workspace-new-tab-config = New tab config
menu-workspace-current-version = Current version is {$version}
menu-workspace-install-update = Install update ({$version})
menu-workspace-updating-to = Updating to ({$version})
menu-workspace-update-manually = Update Warp manually
menu-workspace-update-and-relaunch = Update and relaunch Warp
menu-workspace-add-new-repo = + Add new repo
menu-workspace-reauth-heading = Your login has expired.
menu-workspace-reauth-desc = Please sign in again to restore access to cloud-based features.
menu-workspace-version-deprecation-desc = Your app is out of date and some features may not work as expected. Please update immediately.
menu-workspace-version-deprecation-without-permissions = Some Warp features may not work as expected without updating immediately, but Warp is unable to perform the update.
menu-workspace-unable-update-desc = A new version is available but Warp is unable to perform the update.
menu-workspace-unable-launch-update-desc = Warp was unable to launch the new installed version.
menu-workspace-update-now = Update now
menu-workspace-app-outdated-desc = Your app is out of date and needs to update.
menu-workspace-restart-update-now = Restart app and update now
menu-workspace-more-info = More info
menu-tab-stop-sharing = Stop sharing
menu-tab-share-session = Share session
menu-tab-stop-sharing-all = Stop sharing all
menu-tab-copy-link = Copy link
menu-tab-rename-tab = Rename tab
menu-tab-reset-tab-name = Reset tab name
menu-tab-rename-pane = Rename pane
menu-tab-reset-pane-name = Reset pane name
menu-tab-rename-active-pane = Rename active pane
menu-tab-reset-active-pane-name = Reset active pane name
menu-tab-move-down = Move Tab Down
menu-tab-move-right = Move Tab Right
menu-tab-move-up = Move Tab Up
menu-tab-move-left = Move Tab Left
menu-tab-close-tab = Close tab
menu-tab-close-other-tabs = Close other tabs
menu-tab-close-tabs-below = Close Tabs Below
menu-tab-close-tabs-to-right = Close Tabs to the Right
menu-tab-save-as-new-config = Save as new config
