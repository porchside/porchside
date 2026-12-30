pub mod auth;
pub mod config;
pub mod db;
pub mod error;
pub mod ssh;

use std::sync::Arc;

use axum::{
    Router,
    routing::{get, post},
};

use crate::{auth::LoginGuard, config::Config, db::Db};

/// Everything a request handler can reach. Cloning is cheap.
#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub config: Arc<Config>,
    pub logins: Arc<LoginGuard>,
}

impl App {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&config.data_dir)?;
        Ok(Self {
            db: Db::open(&config.data_dir.join("porchside.db"))?,
            config: Arc::new(config),
            logins: Arc::default(),
        })
    }
}

pub fn router(app: App) -> Router {
    Router::new()
        .route("/api/status", get(auth::status))
        .route("/api/setup", post(auth::setup))
        .route("/api/login", post(auth::login))
        .route("/api/logout", post(auth::logout))
        .route("/api/users", get(auth::list_users).post(auth::add_user))
        .route("/api/users/{id}", axum::routing::delete(auth::remove_user))
        .with_state(app)
}
