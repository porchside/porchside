use porchside::{App, config::Config, router};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("health") {
        return check_health().await;
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Config::from_env()?;
    let listen = config.listen;
    let app = App::new(config)?;

    let new_server = app.db.with(|db| {
        db.query_row("SELECT NOT EXISTS (SELECT 1 FROM users)", [], |row| {
            row.get::<_, bool>(0)
        })
    })?;
    if new_server {
        let address = app
            .config
            .public_url
            .clone()
            .unwrap_or_else(|| format!("http://localhost:{}", listen.port()));
        // After the # so that the code never reaches a proxy's log.
        tracing::info!(
            "Finish setting up Porchside at {address}/#setup={}",
            app.config.setup_code
        );
    }

    let listener = tokio::net::TcpListener::bind(listen).await?;
    tracing::info!("Listening on {listen}");
    tokio::select! {
        result = async { axum::serve(listener, router(app)).await } => result?,
        () = asked_to_stop() => {}
    }
    Ok(())
}

/// Lets Docker ask if the server is working, with "porchside health".
async fn check_health() -> anyhow::Result<()> {
    let port = Config::from_env()?.listen.port();
    reqwest::get(format!("http://127.0.0.1:{port}/api/status"))
        .await?
        .error_for_status()?;
    Ok(())
}

/// Stops at once instead of waiting, because terminals and movies can stay
/// open for hours. The database is safe to stop at any moment.
async fn asked_to_stop() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = tokio::signal::ctrl_c() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}
