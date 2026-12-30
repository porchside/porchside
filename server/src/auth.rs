//! Accounts, sign-in and sessions.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    Json,
    extract::{FromRequestParts, Path, State},
    http::{HeaderMap, StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::{
    App,
    error::{ApiError, ApiResult},
};

const COOKIE: &str = "porchside_session";
const SESSION_DAYS: i64 = 30;
const MIN_PASSWORD: usize = 10;
const FREE_ATTEMPTS: u32 = 5;

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn new_token() -> String {
    hex(&rand::random::<[u8; 32]>())
}

/// Tokens are random, so a plain hash is enough to keep a stolen database from
/// being usable to sign in.
pub fn hash_token(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

async fn hash_password(password: String) -> ApiResult<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
            .map_err(ApiError::internal)
    })
    .await
    .map_err(ApiError::internal)?
}

async fn password_matches(password: String, hash: String) -> ApiResult<bool> {
    tokio::task::spawn_blocking(move || {
        let parsed = PasswordHash::new(&hash).map_err(ApiError::internal)?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
    .map_err(ApiError::internal)?
}

/// Slows down password guessing, separately for each account name.
#[derive(Default)]
pub struct LoginGuard(Mutex<HashMap<String, (u32, Instant)>>);

impl LoginGuard {
    fn wait(&self, name: &str) -> Option<Duration> {
        let failures = self.0.lock().expect("login guard");
        let (count, last) = failures.get(name)?;
        let extra = count.checked_sub(FREE_ATTEMPTS)?;
        let pause = Duration::from_secs(2u64.pow(extra.min(8)));
        pause.checked_sub(last.elapsed())
    }

    fn failed(&self, name: &str) {
        let mut failures = self.0.lock().expect("login guard");
        failures.retain(|_, (_, last)| last.elapsed() < Duration::from_secs(3600));
        let entry = failures
            .entry(name.to_owned())
            .or_insert((0, Instant::now()));
        *entry = (entry.0 + 1, Instant::now());
    }

    fn succeeded(&self, name: &str) {
        self.0.lock().expect("login guard").remove(name);
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub is_admin: bool,
}

impl User {
    pub fn load(app: &App, id: i64) -> ApiResult<Option<Self>> {
        Ok(app.db.with(|db| {
            db.query_row(
                "SELECT id, name, is_admin FROM users WHERE id = ?1",
                [id],
                |row| {
                    Ok(Self {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        is_admin: row.get(2)?,
                    })
                },
            )
            .optional()
        })?)
    }

    pub fn require_admin(&self) -> ApiResult<()> {
        if self.is_admin {
            Ok(())
        } else {
            Err(ApiError::forbidden())
        }
    }
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}

fn find_user(app: &App, headers: &HeaderMap) -> ApiResult<Option<User>> {
    let Some(token) = session_token(headers) else {
        return Ok(None);
    };
    Ok(app.db.with(|db| {
        db.query_row(
            "SELECT users.id, users.name, users.is_admin FROM sessions
             JOIN users ON users.id = sessions.user_id
             WHERE token_hash = ?1 AND expires_at > unixepoch()",
            [hash_token(token)],
            |row| {
                Ok(User {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    is_admin: row.get(2)?,
                })
            },
        )
        .optional()
    })?)
}

impl FromRequestParts<App> for User {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> ApiResult<Self> {
        find_user(app, &parts.headers)?.ok_or_else(ApiError::sign_in)
    }
}

fn cookie(app: &App, token: &str, max_age: i64) -> String {
    let secure = if app.config.is_https() {
        "; Secure"
    } else {
        ""
    };
    format!("{COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age}{secure}")
}

fn start_session(app: &App, user: User) -> ApiResult<Response> {
    let token = new_token();
    let seconds = SESSION_DAYS * 24 * 60 * 60;
    app.db.with(|db| {
        db.execute("DELETE FROM sessions WHERE expires_at <= unixepoch()", [])?;
        db.execute(
            "INSERT INTO sessions (token_hash, user_id, expires_at)
             VALUES (?1, ?2, unixepoch() + ?3)",
            (hash_token(&token), user.id, seconds),
        )
    })?;
    Ok((
        [(header::SET_COOKIE, cookie(app, &token, seconds))],
        Json(user),
    )
        .into_response())
}

fn check_new_account(name: &str, password: &str) -> ApiResult<()> {
    if name.is_empty() || name.chars().count() > 40 {
        return Err(ApiError::bad("Choose a name of up to 40 characters."));
    }
    if password.chars().count() < MIN_PASSWORD {
        return Err(ApiError::bad(format!(
            "Choose a password with at least {MIN_PASSWORD} characters."
        )));
    }
    Ok(())
}

pub async fn status(State(app): State<App>, headers: HeaderMap) -> ApiResult<Json<Value>> {
    let has_users: bool = app
        .db
        .with(|db| db.query_row("SELECT EXISTS (SELECT 1 FROM users)", [], |row| row.get(0)))?;
    Ok(Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "setup_needed": !has_users,
        "user": find_user(&app, &headers)?,
    })))
}

#[derive(Deserialize)]
pub struct Setup {
    code: String,
    name: String,
    password: String,
}

pub async fn setup(State(app): State<App>, Json(form): Json<Setup>) -> ApiResult<Response> {
    if hash_token(form.code.trim()) != hash_token(&app.config.setup_code) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "That setup code isn't right. Copy it from the server log.",
        ));
    }
    let name = form.name.trim().to_owned();
    check_new_account(&name, &form.password)?;
    let hash = hash_password(form.password).await?;
    let id = app.db.with(|db| {
        let added = db.execute(
            "INSERT INTO users (name, password_hash, is_admin)
             SELECT ?1, ?2, 1 WHERE NOT EXISTS (SELECT 1 FROM users)",
            (&name, &hash),
        )?;
        Ok((added == 1).then(|| db.last_insert_rowid()))
    })?;
    let Some(id) = id else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "This server is already set up. Please sign in.",
        ));
    };
    app.db.log(id, "setup", "")?;
    start_session(
        &app,
        User {
            id,
            name,
            is_admin: true,
        },
    )
}

#[derive(Deserialize)]
pub struct Login {
    name: String,
    password: String,
}

pub async fn login(State(app): State<App>, Json(form): Json<Login>) -> ApiResult<Response> {
    let key = form.name.trim().to_lowercase();
    if let Some(wait) = app.logins.wait(&key) {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            format!(
                "Too many attempts. Try again in {} seconds.",
                wait.as_secs() + 1
            ),
        ));
    }
    let found = app.db.with(|db| {
        db.query_row(
            "SELECT id, name, is_admin, password_hash FROM users WHERE name = ?1",
            [form.name.trim()],
            |row| {
                let user = User {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    is_admin: row.get(2)?,
                };
                Ok((user, row.get::<_, String>(3)?))
            },
        )
        .optional()
    })?;
    let user = match found {
        Some((user, hash)) => password_matches(form.password, hash).await?.then_some(user),
        None => {
            // Take as long as a real check, so names can't be discovered.
            hash_password(form.password).await?;
            None
        }
    };
    let Some(user) = user else {
        app.logins.failed(&key);
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "That name or password isn't right.",
        ));
    };
    app.logins.succeeded(&key);
    start_session(&app, user)
}

pub async fn logout(State(app): State<App>, headers: HeaderMap) -> ApiResult<Response> {
    if let Some(token) = session_token(&headers) {
        app.db.with(|db| {
            db.execute(
                "DELETE FROM sessions WHERE token_hash = ?1",
                [hash_token(token)],
            )
        })?;
    }
    Ok((
        [(header::SET_COOKIE, cookie(&app, "", 0))],
        StatusCode::NO_CONTENT,
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct NewPassword {
    current: String,
    next: String,
}

pub async fn change_password(
    State(app): State<App>,
    user: User,
    headers: HeaderMap,
    Json(form): Json<NewPassword>,
) -> ApiResult<StatusCode> {
    check_new_account(&user.name, &form.next)?;
    let key = user.name.to_lowercase();
    if app.logins.wait(&key).is_some() {
        return Err(ApiError::new(
            StatusCode::TOO_MANY_REQUESTS,
            "Too many attempts. Try again in a few minutes.",
        ));
    }
    let hash = app.db.with(|db| {
        db.query_row(
            "SELECT password_hash FROM users WHERE id = ?1",
            [user.id],
            |row| row.get::<_, String>(0),
        )
    })?;
    if !password_matches(form.current, hash).await? {
        app.logins.failed(&key);
        return Err(ApiError::bad("Your current password isn't right."));
    }
    let hash = hash_password(form.next).await?;
    let this = hash_token(session_token(&headers).unwrap_or(""));
    app.db.with(|db| {
        db.execute(
            "UPDATE users SET password_hash = ?2 WHERE id = ?1",
            (user.id, &hash),
        )?;
        db.execute(
            "DELETE FROM sessions WHERE user_id = ?1 AND token_hash <> ?2",
            (user.id, &this),
        )
    })?;
    app.db.log(user.id, "change password", "")?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn list_users(State(app): State<App>, user: User) -> ApiResult<Json<Vec<User>>> {
    user.require_admin()?;
    let users = app.db.with(|db| {
        db.prepare("SELECT id, name, is_admin FROM users ORDER BY name")?
            .query_map([], |row| {
                Ok(User {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    is_admin: row.get(2)?,
                })
            })?
            .collect()
    })?;
    Ok(Json(users))
}

#[derive(Deserialize)]
pub struct NewUser {
    name: String,
    password: String,
    #[serde(default)]
    is_admin: bool,
}

pub async fn add_user(
    State(app): State<App>,
    user: User,
    Json(form): Json<NewUser>,
) -> ApiResult<Json<User>> {
    user.require_admin()?;
    let name = form.name.trim().to_owned();
    check_new_account(&name, &form.password)?;
    let hash = hash_password(form.password).await?;
    let id = app.db.with(|db| {
        let added = db.execute(
            "INSERT INTO users (name, password_hash, is_admin) VALUES (?1, ?2, ?3)
             ON CONFLICT (name) DO NOTHING",
            (&name, &hash, form.is_admin),
        )?;
        Ok((added == 1).then(|| db.last_insert_rowid()))
    })?;
    let Some(id) = id else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "Someone already has that name.",
        ));
    };
    app.db.log(user.id, "add user", &name)?;
    Ok(Json(User {
        id,
        name,
        is_admin: form.is_admin,
    }))
}

pub async fn remove_user(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    user.require_admin()?;
    if id == user.id {
        return Err(ApiError::bad("You can't remove your own account."));
    }
    let removed = app
        .db
        .with(|db| db.execute("DELETE FROM users WHERE id = ?1", [id]))?;
    if removed == 0 {
        return Err(ApiError::not_found());
    }
    app.db.log(user.id, "remove user", &id.to_string())?;
    Ok(StatusCode::NO_CONTENT)
}
