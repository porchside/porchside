//! Accounts, sign-in and sessions.

use std::{
    collections::HashMap,
    convert::Infallible,
    hash::Hash,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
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
use tokio::{sync::Semaphore, time::timeout};

use crate::{
    App,
    db::Db,
    error::{ApiError, ApiResult},
    serve::Peer,
};

const COOKIE: &str = "porchside_session";
/// In seconds: how long a sign-in lasts, and how often that begins again.
const SESSION: i64 = 60 * 24 * 60 * 60;
const EXTEND_AFTER: i64 = 24 * 60 * 60;
const MIN_PASSWORD: usize = 10;
const MAX_PASSWORD_BYTES: usize = 1000;
const MAX_NAME: usize = 40;
const FREE_ATTEMPTS: u32 = 5;
const PER_ADDRESS: u32 = 30;
const ADDRESS_PERIOD: Duration = Duration::from_secs(60);
const MAX_REMEMBERED: usize = 4000;
const TURN_TIMEOUT: Duration = Duration::from_secs(10);
/// Counted apart from signing in. Names don't begin with a space.
const SETUP: &str = " setup";

/// Checking a password uses a lot of memory on purpose, so that guessing is
/// slow. Without a limit, many sign-ins at once could use up all of it.
static CHECKS: Semaphore = Semaphore::const_new(4);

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

async fn take_turn<T: Send + 'static>(
    work: impl FnOnce() -> ApiResult<T> + Send + 'static,
) -> ApiResult<T> {
    let turn = timeout(TURN_TIMEOUT, CHECKS.acquire())
        .await
        .map_err(|_| {
            ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "Too many people are signing in right now. Try again soon.",
            )
        })?
        .map_err(ApiError::internal)?;
    tokio::task::spawn_blocking(move || {
        // Held in here, because the work goes on even if the browser leaves.
        let _turn = turn;
        work()
    })
    .await
    .map_err(ApiError::internal)?
}

async fn hash_password(password: String) -> ApiResult<String> {
    take_turn(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|hash| hash.to_string())
            .map_err(ApiError::internal)
    })
    .await
}

async fn password_matches(password: String, hash: String) -> ApiResult<bool> {
    take_turn(move || {
        let parsed = PasswordHash::new(&hash).map_err(ApiError::internal)?;
        Ok(Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok())
    })
    .await
}

/// Where a request comes from. Someone with IPv6 has a whole range of
/// addresses, so those count as one.
#[derive(Clone, Copy)]
pub struct Client(pub IpAddr);

impl FromRequestParts<App> for Client {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Infallible> {
        let peer = parts.extensions.get::<Peer>().map(|peer| peer.0.ip());
        let mut address = peer
            .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
            .to_canonical();
        if let Some(proxy) = &app.config.proxy
            && let Some(seen) = forwarded_for(&parts.headers)
            && is_proxy(proxy, address).await
        {
            address = seen;
        }
        if let IpAddr::V6(long) = address {
            address = Ipv6Addr::from_bits(long.to_bits() >> 64 << 64).into();
        }
        Ok(Self(address))
    }
}

async fn is_proxy(proxy: &str, address: IpAddr) -> bool {
    if proxy == "any" {
        return true;
    }
    // Every time, because the address behind a name can change.
    match tokio::net::lookup_host((proxy, 0)).await {
        Ok(mut found) => found.any(|found| found.ip().to_canonical() == address),
        Err(_) => false,
    }
}

/// The last address is the one that the proxy itself saw. Anyone can send the
/// ones before it.
fn forwarded_for(headers: &HeaderMap) -> Option<IpAddr> {
    let last = headers.get_all("x-forwarded-for").iter().next_back()?;
    let address = last.to_str().ok()?.rsplit(',').next()?.trim();
    Some(address.parse::<IpAddr>().ok()?.to_canonical())
}

type Attempts<K> = HashMap<K, (u32, Instant)>;

/// Slows down password guessing, separately for each name and for where it
/// comes from, so that nobody can lock others out.
#[derive(Default)]
pub struct LoginGuard {
    names: Mutex<Attempts<(IpAddr, String)>>,
    addresses: Mutex<Attempts<IpAddr>>,
}

/// Forgets what is old, and the oldest if there is still too much.
fn tidy<K: Clone + Eq + Hash>(attempts: &mut Attempts<K>, keep: Duration) {
    let now = Instant::now();
    attempts.retain(|_, (_, last)| now.duration_since(*last) < keep);
    if attempts.len() >= MAX_REMEMBERED {
        let oldest = attempts.iter().min_by_key(|(_, (_, last))| *last);
        if let Some(oldest) = oldest.map(|(key, _)| key.clone()) {
            attempts.remove(&oldest);
        }
    }
}

impl LoginGuard {
    /// Counts an attempt before it is checked, so that sending many at once
    /// doesn't help. The error says how long to wait after too many.
    pub fn attempt(&self, client: Client, name: &str) -> ApiResult<()> {
        let too_many = |wait: Duration| {
            ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                format!(
                    "Too many attempts. Try again in {} seconds.",
                    wait.as_secs() + 1
                ),
            )
        };
        let mut names = self.names.lock().expect("login guard");
        tidy(&mut names, Duration::from_secs(3600));
        let (count, last) = names
            .entry((client.0, name.to_owned()))
            .or_insert((0, Instant::now()));
        if let Some(extra) = count.checked_sub(FREE_ATTEMPTS) {
            let pause = Duration::from_secs(2u64.pow(extra.min(8)));
            if let Some(left) = pause.checked_sub(last.elapsed()) {
                return Err(too_many(left));
            }
        }

        // Trying many names from one place is slowed down as well.
        let mut addresses = self.addresses.lock().expect("login guard");
        tidy(&mut addresses, ADDRESS_PERIOD);
        let (sent, since) = addresses.entry(client.0).or_insert((0, Instant::now()));
        if *sent >= PER_ADDRESS {
            return Err(too_many(ADDRESS_PERIOD.saturating_sub(since.elapsed())));
        }
        *sent += 1;
        *count += 1;
        *last = Instant::now();
        Ok(())
    }

    /// The pause begins when the answer is known, not when it was asked.
    pub fn failed(&self, client: Client, name: &str) {
        let mut names = self.names.lock().expect("login guard");
        if let Some((_, last)) = names.get_mut(&(client.0, name.to_owned())) {
            *last = Instant::now();
        }
        tracing::warn!(address = %client.0, "someone sent a wrong password");
    }

    pub fn succeeded(&self, client: Client, name: &str) {
        let mut names = self.names.lock().expect("login guard");
        names.remove(&(client.0, name.to_owned()));
        let mut addresses = self.addresses.lock().expect("login guard");
        if let Some((sent, _)) = addresses.get_mut(&client.0) {
            *sent = sent.saturating_sub(1);
        }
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

/// Which session these headers belong to, in the way that it is saved. There may
/// be none like it.
pub fn session_of(headers: &HeaderMap) -> String {
    hash_token(session_token(headers).unwrap_or(""))
}

/// Who is signed in with the cookie in these headers.
pub fn find_user(app: &App, headers: &HeaderMap) -> ApiResult<Option<User>> {
    if session_token(headers).is_none() {
        return Ok(None);
    }
    user_of(app, &session_of(headers))
}

/// Who a session belongs to, if it didn't end.
pub fn user_of(app: &App, session: &str) -> ApiResult<Option<User>> {
    Ok(app.db.with(|db| {
        db.query_row(
            "SELECT users.id, users.name, users.is_admin FROM sessions
             JOIN users ON users.id = sessions.user_id
             WHERE token_hash = ?1 AND expires_at > unixepoch()",
            [session],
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

/// How someone finds the right one in a list. Whatever signs in chooses it.
pub fn name_of_device(name: &str) -> String {
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    if name.chars().all(char::is_whitespace) {
        "Something without a name".to_owned()
    } else {
        name.replace(char::is_control, " ")
    }
}

pub fn start_session(app: &App, user: User, name: &str) -> ApiResult<Response> {
    let token = new_token();
    app.db.with(|db| {
        db.execute("DELETE FROM sessions WHERE expires_at <= unixepoch()", [])?;
        db.execute(
            "INSERT INTO sessions (token_hash, user_id, expires_at, name, created_at, used_at)
             VALUES (?1, ?2, unixepoch() + ?3, ?4, unixepoch(), unixepoch())",
            (hash_token(&token), user.id, SESSION, name),
        )
    })?;
    Ok((
        [(header::SET_COOKIE, cookie(app, &token, SESSION))],
        Json(user),
    )
        .into_response())
}

/// Whoever keeps using something stays signed in there.
fn extend_session(app: &App, token: &str) -> ApiResult<bool> {
    let extended = app.db.with(|db| {
        db.execute(
            "UPDATE sessions SET expires_at = unixepoch() + ?2, used_at = unixepoch()
             WHERE token_hash = ?1 AND used_at < unixepoch() - ?3",
            (hash_token(token), SESSION, EXTEND_AFTER),
        )
    })?;
    Ok(extended > 0)
}

/// Where someone is signed in.
pub async fn list_sessions(
    State(app): State<App>,
    user: User,
    headers: HeaderMap,
) -> ApiResult<Json<Vec<Value>>> {
    let this = session_of(&headers);
    let sessions = app.db.with(|db| {
        db.prepare(
            "SELECT rowid, name, created_at, used_at, token_hash = ?2 FROM sessions
             WHERE user_id = ?1 AND expires_at > unixepoch()
             ORDER BY token_hash = ?2 DESC, used_at DESC",
        )?
        .query_map((user.id, this), |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "created_at": row.get::<_, i64>(2)?,
                "used_at": row.get::<_, i64>(3)?,
                "this": row.get::<_, bool>(4)?,
            }))
        })?
        .collect()
    })?;
    Ok(Json(sessions))
}

pub async fn end_session(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let ended = app.db.with(|db| {
        db.execute(
            "DELETE FROM sessions WHERE rowid = ?1 AND user_id = ?2",
            (id, user.id),
        )
    })?;
    if ended == 0 {
        return Err(ApiError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

fn check_new_account(name: &str, password: &str) -> ApiResult<()> {
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(ApiError::bad(format!(
            "Choose a name of up to {MAX_NAME} characters."
        )));
    }
    if password.chars().count() < MIN_PASSWORD {
        return Err(ApiError::bad(format!(
            "Choose a password with at least {MIN_PASSWORD} characters."
        )));
    }
    if password.len() > MAX_PASSWORD_BYTES {
        return Err(ApiError::bad("Choose a shorter password."));
    }
    Ok(())
}

pub async fn status(State(app): State<App>, headers: HeaderMap) -> ApiResult<Response> {
    let has_users: bool = app
        .db
        .with(|db| db.query_row("SELECT EXISTS (SELECT 1 FROM users)", [], |row| row.get(0)))?;
    let user = find_user(&app, &headers)?;
    let mut response = Json(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "setup_needed": !has_users,
        "user": user,
    }))
    .into_response();
    if user.is_some()
        && let Some(token) = session_token(&headers)
        && extend_session(&app, token)?
    {
        let cookie = cookie(&app, token, SESSION).parse();
        let cookie = cookie.map_err(ApiError::internal)?;
        response.headers_mut().insert(header::SET_COOKIE, cookie);
    }
    Ok(response)
}

#[derive(Deserialize)]
pub struct Setup {
    code: String,
    name: String,
    password: String,
    #[serde(default)]
    device: String,
}

pub async fn setup(
    State(app): State<App>,
    client: Client,
    Json(form): Json<Setup>,
) -> ApiResult<Response> {
    app.logins.attempt(client, SETUP)?;
    if hash_token(form.code.trim()) != hash_token(&app.config.setup_code) {
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "That setup code isn't right. Copy it from the server log.",
        ));
    }
    app.logins.succeeded(client, SETUP);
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
        &name_of_device(&form.device),
    )
}

#[derive(Deserialize)]
pub struct Login {
    name: String,
    password: String,
    /// What to call this sign-in in the list of them.
    #[serde(default)]
    device: String,
}

pub async fn login(
    State(app): State<App>,
    client: Client,
    Json(form): Json<Login>,
) -> ApiResult<Response> {
    let wrong = || {
        ApiError::new(
            StatusCode::UNAUTHORIZED,
            "That name or password isn't right.",
        )
    };
    let key = form.name.trim().to_lowercase();
    if key.chars().count() > 2 * MAX_NAME || form.password.len() > MAX_PASSWORD_BYTES {
        return Err(wrong());
    }
    app.logins.attempt(client, &key)?;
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
        app.logins.failed(client, &key);
        return Err(wrong());
    };
    app.logins.succeeded(client, &key);
    start_session(&app, user, &name_of_device(&form.device))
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
    client: Client,
    headers: HeaderMap,
    Json(form): Json<NewPassword>,
) -> ApiResult<StatusCode> {
    check_new_account(&user.name, &form.next)?;
    // Counted apart from signing in, so that neither can block the other.
    let key = format!(" change {}", user.id);
    app.logins.attempt(client, &key)?;
    let hash = app.db.with(|db| {
        db.query_row(
            "SELECT password_hash FROM users WHERE id = ?1",
            [user.id],
            |row| row.get::<_, String>(0),
        )
    })?;
    if !password_matches(form.current, hash).await? {
        app.logins.failed(client, &key);
        return Err(ApiError::bad("Your current password isn't right."));
    }
    app.logins.succeeded(client, &key);
    let hash = hash_password(form.next).await?;
    let this = session_of(&headers);
    app.db.with(|db| {
        let step = db.transaction()?;
        step.execute(
            "UPDATE users SET password_hash = ?2 WHERE id = ?1",
            (user.id, &hash),
        )?;
        step.execute(
            "DELETE FROM sessions WHERE user_id = ?1 AND token_hash <> ?2",
            (user.id, &this),
        )?;
        // Someone who had the old password could have made one of these.
        step.execute("DELETE FROM tokens WHERE user_id = ?1", [user.id])?;
        step.commit()
    })?;
    app.db.log(user.id, "change password", "")?;
    Ok(StatusCode::NO_CONTENT)
}

/// Gives someone who forgot their password a new one, and signs them out
/// everywhere, assistants too. Only for the person who runs the server: "porchside
/// reset-password <name>".
pub async fn reset_password(db: &Db, name: &str) -> anyhow::Result<String> {
    let password = new_token()[..20].to_owned();
    let hash = hash_password(password.clone())
        .await
        .map_err(|error| anyhow::anyhow!(error.message))?;
    let changed = db.with(|db| {
        let step = db.transaction()?;
        for table in ["sessions", "tokens"] {
            let person = "(SELECT id FROM users WHERE name = ?1)";
            step.execute(
                &format!("DELETE FROM {table} WHERE user_id = {person}"),
                [name],
            )?;
        }
        let changed = step.execute(
            "UPDATE users SET password_hash = ?2 WHERE name = ?1",
            (name, &hash),
        )?;
        step.commit()?;
        Ok(changed)
    })?;
    if changed == 0 {
        let names: Vec<String> = db.with(|db| {
            db.prepare("SELECT name FROM users ORDER BY name")?
                .query_map([], |row| row.get(0))?
                .collect()
        })?;
        anyhow::bail!("Choose one of these names: {}", names.join(", "));
    }
    Ok(password)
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
    app.copies.forget(id);
    app.db.log(user.id, "remove user", &id.to_string())?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attempts_count_before_they_are_checked() {
        let guard = LoginGuard::default();
        let [here, elsewhere] = ["10.0.0.1", "10.0.0.2"].map(|text| Client(text.parse().unwrap()));
        for _ in 0..FREE_ATTEMPTS {
            assert!(guard.attempt(here, "owner").is_ok());
        }
        assert!(guard.attempt(here, "owner").is_err());
        assert!(guard.attempt(here, "mum").is_ok(), "others can sign in");
        assert!(
            guard.attempt(elsewhere, "owner").is_ok(),
            "nobody is locked out"
        );
        guard.succeeded(here, "owner");
        assert!(guard.attempt(here, "owner").is_ok());
    }

    #[test]
    fn trying_many_names_gets_slower() {
        let guard = LoginGuard::default();
        let client = Client("10.0.0.1".parse().unwrap());
        let tries = (0..1000).map(|number| guard.attempt(client, &number.to_string()));
        let checked = tries.filter(|result| result.is_ok()).count();
        assert_eq!(checked, PER_ADDRESS as usize);
        for number in 0..=MAX_REMEMBERED as u32 {
            let client = Client(Ipv4Addr::from_bits(number).into());
            assert!(guard.attempt(client, "owner").is_ok());
        }
        assert!(guard.names.lock().unwrap().len() <= MAX_REMEMBERED);
    }

    #[test]
    fn only_believes_the_last_address() {
        let mut headers = HeaderMap::new();
        assert_eq!(forwarded_for(&headers), None);
        headers.append("x-forwarded-for", "1.1.1.1".parse().unwrap());
        headers.append("x-forwarded-for", "2.2.2.2, 3.3.3.3".parse().unwrap());
        assert_eq!(forwarded_for(&headers), Some([3, 3, 3, 3].into()));
    }
}
