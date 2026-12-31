pub mod archive;
pub mod auth;
pub mod config;
pub mod copies;
pub mod db;
pub mod devices;
pub mod error;
pub mod files;
pub mod key;
pub mod library;
pub mod mcp;
pub mod names;
pub mod network;
pub mod pairing;
pub mod pieces;
pub mod play;
pub mod sandbox;
pub mod screen;
pub mod serve;
pub mod sockets;
pub mod ssh;
pub mod subtitles;
pub mod terminal;
pub mod tokens;
pub mod web;

use std::sync::Arc;

use axum::{
    Router,
    middleware::from_fn,
    routing::{delete, get, patch, post, put},
};

use crate::{
    auth::LoginGuard, config::Config, copies::Copies, db::Db, devices::Pool, key::Key,
    pairing::Pairing, pieces::Showings, play::Player, screen::Screens,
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
    pub key: Arc<Key>,
    pub pairing: Arc<Pairing>,
    pub showings: Arc<Showings>,
    pub screens: Arc<Screens>,
}

impl App {
    pub fn new(config: Config) -> anyhow::Result<Self> {
        std::fs::create_dir_all(&config.data_dir)?;
        let path = config.data_dir.join("porchside.db");
        let db = Db::open(&path)?;
        // They have the key to every device in them. New ones already are private.
        #[cfg(unix)]
        for path in ["porchside.db", "porchside.db-wal"].map(|name| config.data_dir.join(name)) {
            let private = std::os::unix::fs::PermissionsExt::from_mode(0o600);
            if path.exists() {
                std::fs::set_permissions(path, private)?;
            }
        }
        Self::with_db(config, db)
    }

    pub fn with_db(config: Config, db: Db) -> anyhow::Result<Self> {
        Ok(Self {
            key: Arc::new(Key::load(&db)?),
            db,
            player: Arc::new(Player::new(config.conversions)),
            config: Arc::new(config),
            logins: Arc::default(),
            pool: Arc::default(),
            copies: Arc::default(),
            pairing: Arc::default(),
            showings: Arc::default(),
            screens: Arc::default(),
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
        .route("/api/sessions", get(auth::list_sessions))
        .route("/api/sessions/{id}", delete(auth::end_session))
        .route("/api/pair", post(pairing::ask))
        .route("/api/pair/finish", post(pairing::finish))
        .route("/api/pair/offer", post(pairing::offer))
        .route("/api/pair/accept", post(pairing::accept))
        .route(
            "/api/pair/code/{code}",
            get(pairing::look).post(pairing::answer),
        )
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
        .route("/api/devices/{id}/archive", get(archive::download))
        .route("/api/devices/{id}/folder", post(files::new_folder))
        .route("/api/devices/{id}/rename", post(files::rename))
        .route("/api/devices/{id}/screen", get(screen::ways))
        .route("/api/devices/{id}/screen/open", get(screen::open))
        .route("/api/devices/{id}/terminal", get(terminal::open))
        .route("/api/key", post(key::replace))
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
        .route("/api/media/{id}/pieces", post(pieces::begin))
        .route("/api/pieces/{key}", delete(pieces::end))
        .route("/api/pieces/{key}/{name}", get(pieces::send))
        .route("/api/media/{id}/inside/{index}", get(play::texts))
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
        .layer(from_fn(serve::read_json))
        // After that, because a file that is sent can be JSON too.
        .route("/api/devices/{id}/upload", put(files::upload))
        .fallback(web::serve)
        .with_state(app)
}
