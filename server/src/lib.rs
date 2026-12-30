pub mod auth;
pub mod config;
pub mod copies;
pub mod db;
pub mod devices;
pub mod error;
pub mod files;
pub mod library;
pub mod mcp;
pub mod names;
pub mod network;
pub mod play;
pub mod ssh;
pub mod subtitles;
pub mod terminal;
pub mod tokens;
pub mod web;

use std::sync::Arc;

use axum::{
    Router,
    routing::{delete, get, patch, post, put},
};
use russh::keys::PrivateKey;

use crate::{
    auth::LoginGuard, config::Config, copies::Copies, db::Db, devices::Pool, play::Player,
};

/// Everything a request handler can reach. Cloning is cheap.
#[derive(Clone)]
pub struct App {
    pub db: Db,
    pub config: Arc<Config>,
    pub logins: Arc<LoginGuard>,
    pub pool: Arc<Pool>,
    pub copies: Arc<Copies>,
    pub player: Arc<Player>,
    /// The key Porchside signs in to devices with.
    pub key: Arc<PrivateKey>,
}

impl App {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&config.data_dir)?;
        let db = Db::open(&config.data_dir.join("porchside.db"))?;
        Self::with_db(config, db)
    }

    pub fn with_db(config: Config, db: Db) -> anyhow::Result<Self> {
        Ok(Self {
            key: Arc::new(devices::load_key(&db)?),
            db,
            player: Arc::new(Player::new(config.conversions)),
            config: Arc::new(config),
            logins: Arc::default(),
            pool: Arc::default(),
            copies: Arc::default(),
        })
    }
}

pub fn router(app: App) -> Router {
    Router::new()
        .route("/api/status", get(auth::status))
        .route("/api/setup", post(auth::setup))
        .route("/api/login", post(auth::login))
        .route("/api/logout", post(auth::logout))
        .route("/api/password", put(auth::change_password))
        .route("/api/users", get(auth::list_users).post(auth::add_user))
        .route("/api/users/{id}", delete(auth::remove_user))
        .route("/api/devices", get(devices::list).post(devices::add))
        .route("/api/devices/probe", post(devices::probe))
        .route(
            "/api/devices/{id}",
            patch(devices::edit).delete(devices::remove),
        )
        .route("/api/devices/{id}/access", get(devices::list_access))
        .route(
            "/api/devices/{id}/access/{person}",
            put(devices::set_access),
        )
        .route(
            "/api/devices/{id}/files",
            get(files::list).delete(files::delete),
        )
        .route("/api/devices/{id}/download", get(files::download))
        .route("/api/devices/{id}/upload", put(files::upload))
        .route("/api/devices/{id}/folder", post(files::new_folder))
        .route("/api/devices/{id}/rename", post(files::rename))
        .route("/api/devices/{id}/terminal", get(terminal::open))
        .route("/api/copies", get(copies::list).post(copies::start))
        .route("/api/copies/{id}", delete(copies::cancel))
        .route("/api/libraries", get(library::list).post(library::add))
        .route("/api/libraries/{id}", delete(library::remove))
        .route("/api/libraries/{id}/scan", post(library::rescan))
        .route(
            "/api/libraries/{id}/sharing",
            get(library::sharing).put(library::share),
        )
        .route("/api/media", get(library::media))
        .route("/api/media/{id}/stream", get(library::stream))
        .route("/api/media/{id}/info", get(play::info))
        .route("/api/media/{id}/start", get(play::start_point))
        .route("/api/media/{id}/convert", get(play::convert))
        .route("/api/play/{ticket}", get(play::source))
        .route("/api/media/{id}/poster", get(library::poster))
        .route("/api/media/{id}/progress", put(library::save_progress))
        .route("/api/media/{id}/subtitles", get(library::list_subtitles))
        .route("/api/media/{id}/subtitles/{text}", get(library::subtitle))
        .route("/api/network", get(network::show))
        .route("/api/network/keys", post(network::add_key))
        .route("/api/tokens", get(tokens::list).post(tokens::add))
        .route("/api/tokens/{id}", delete(tokens::remove))
        .merge(mcp::routes(&app))
        .fallback(web::serve)
        .with_state(app)
}
