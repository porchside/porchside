use anyhow::Context;
use porchside::{App, auth, config::Config, db::Db, sandbox, serve::serve};
use tracing_subscriber::EnvFilter;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|command| command == "sandbox") {
        return sandbox::run(args);
    }
    // What Porchside saves is only for the account it runs as.
    #[cfg(unix)]
    nix::sys::stat::umask(nix::sys::stat::Mode::from_bits_truncate(0o077));
    start()
}

#[tokio::main]
async fn start() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("health") => return check_health().await,
        Some("reset-password") => return reset_password(&args.next().unwrap_or_default()).await,
        Some(other) => anyhow::bail!("There is no command called {other}."),
        None => {}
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
    tokio::spawn(sandbox::check(app.clone()));
    tokio::select! {
        () = serve(listener, app) => {}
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

/// For someone who can't sign in any more, with "porchside reset-password <name>".
async fn reset_password(name: &str) -> anyhow::Result<()> {
    let path = Config::from_env()?.data_dir.join("porchside.db");
    // Opening would otherwise create an empty one in the wrong place.
    path.metadata()
        .with_context(|| format!("looking for {}", path.display()))?;
    let password = auth::reset_password(&Db::open(&path)?, name).await?;
    println!("The new password is {password}");
    println!("Sign in with it, then choose your own in Settings.");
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
