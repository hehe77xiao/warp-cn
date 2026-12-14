use tracing::subscriber;

/// Installs a global tracing subscriber that discards all spans and events.
///
/// The cloud-agent OTLP export this once fed has been removed, so no consumer
/// exists for tracing output; `NoSubscriber` also keeps the `tracing` crate
/// from writing log lines for spans and trace events.
pub fn init() -> anyhow::Result<()> {
    Ok(subscriber::set_global_default(
        subscriber::NoSubscriber::new(),
    )?)
}
