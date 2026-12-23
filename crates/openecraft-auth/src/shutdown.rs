//! The signals that stop a server.

/// Waits until the server is asked to stop: Ctrl+C (SIGINT) or, on Unix, SIGTERM, which
/// `docker stop`, `podman stop` and systemd send. Process 1 of a container ignores
/// SIGTERM without a handler, so that a stop there waited 10 s and then killed it.
pub async fn stop_requested() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = terminate.recv() => {}
                }
                return;
            }
            Err(e) => log::warn!("SIGTERM does not stop the server cleanly: {e}"),
        }
    }
    tokio::signal::ctrl_c().await.ok();
}

#[cfg(unix)]
#[cfg(test)]
mod tests;
