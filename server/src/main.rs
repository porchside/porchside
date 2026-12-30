use porchside::{App, config::Config, router};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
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
    axum::serve(listener, router(app))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}
