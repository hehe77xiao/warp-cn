//! Agent CLI commands that required the Warp cloud API.

/// List all available agent skills.
pub fn list_skills() -> anyhow::Result<()> {
    Err(anyhow::anyhow!(
        "Agent skills listing is unavailable in this build"
    ))
}
