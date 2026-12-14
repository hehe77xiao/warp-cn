// warp-cn: user profiles were Drive cloud-object data (adjacent-user lookup for
// cloud objects); removed with the cloud feature. The `user_profiles` module is
// kept so `workspaces::user_profiles` paths elsewhere resolve; out-of-tree
// callers (ai/blocklist, agent_conversations_model, conversation_details_panel,
// various *_tests) need follow-up pruning.
