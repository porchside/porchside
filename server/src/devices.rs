//! The devices people have added, who may use them, and open connections.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use rusqlite::Row;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{net::TcpStream, task::JoinSet, time::timeout};

use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult},
    ssh::{Credential, Session, SshError, Target, probe_host_key},
};

const ONLINE_CHECK: Duration = Duration::from_secs(2);
const ONLINE_FRESH: Duration = Duration::from_secs(10);
const REMOVE_KEY_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Serialize)]
pub struct Device {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub os: String,
    pub icon: String,
    pub group: String,
    #[serde(skip)]
    pub host_key: String,
}

const COLUMNS: &str = "devices.id, devices.name, host, port, username, os, icon, grp, host_key";

impl Device {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            name: row.get(1)?,
            host: row.get(2)?,
            port: row.get(3)?,
            username: row.get(4)?,
            os: row.get(5)?,
            icon: row.get(6)?,
            group: row.get(7)?,
            host_key: row.get(8)?,
        })
    }

    fn target(&self) -> Target {
        Target {
            host: self.host.clone(),
            port: self.port,
            user: self.username.clone(),
        }
    }

    pub async fn connect(&self, credential: &Credential) -> Result<Session, SshError> {
        let mut session = Session::connect(&self.target(), credential, &self.host_key).await?;
        session.windows = self.os == "windows";
        Ok(session)
    }

    /// The account on the device, which can be reached at several addresses.
    pub fn account(&self) -> (String, String) {
        (self.host_key.clone(), self.username.clone())
    }

    /// What a connection belongs to. A number alone isn't enough, because a new
    /// device can get the number of a removed one.
    fn identity(&self) -> String {
        format!(
            "{} {}@{}:{} {}",
            self.id, self.username, self.host, self.port, self.host_key
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Files {
    None,
    Read,
    Write,
}

/// What one person may do on one device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Access {
    pub files: Files,
    pub terminal: bool,
    #[serde(default)]
    pub screen: bool,
    /// Limits files to one folder. Empty means every folder.
    #[serde(default)]
    pub folder: String,
}

impl Access {
    fn everything() -> Self {
        Self {
            files: Files::Write,
            terminal: true,
            screen: true,
            folder: String::new(),
        }
    }

    fn from_row(row: &Row, first: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            files: match row.get::<_, i64>(first)? {
                2 => Files::Write,
                1 => Files::Read,
                _ => Files::None,
            },
            terminal: row.get(first + 1)?,
            screen: row.get(first + 2)?,
            folder: row.get(first + 3)?,
        })
    }
}

/// Finds a device this person may use. A device they can't use looks the same
/// as one that doesn't exist.
pub fn find(app: &App, user: &User, id: i64) -> ApiResult<(Device, Access)> {
    app.db
        .with(|db| {
            if user.is_admin {
                return db.query_row(
                    &format!("SELECT {COLUMNS} FROM devices WHERE id = ?1"),
                    [id],
                    |row| Ok((Device::from_row(row)?, Access::everything())),
                );
            }
            db.query_row(
                &format!(
                    "SELECT {COLUMNS}, files, terminal, screen, folder FROM devices
                     JOIN device_access ON device_id = devices.id AND user_id = ?2
                     WHERE devices.id = ?1"
                ),
                [id, user.id],
                |row| Ok((Device::from_row(row)?, Access::from_row(row, 9)?)),
            )
        })
        .map_err(ApiError::from)
}

/// Finds a device without checking who is asking. Only for actions that have
/// their own permission check, such as watching a shared movie.
pub fn find_any(app: &App, id: i64) -> ApiResult<Device> {
    Ok(app.db.with(|db| {
        db.query_row(
            &format!("SELECT {COLUMNS} FROM devices WHERE id = ?1"),
            [id],
            Device::from_row,
        )
    })?)
}

/// Every device, without checking who is asking.
pub fn all(app: &App) -> ApiResult<Vec<Device>> {
    Ok(app.db.with(|db| {
        db.prepare(&format!(
            "SELECT {COLUMNS} FROM devices ORDER BY devices.name"
        ))?
        .query_map([], Device::from_row)?
        .collect()
    })?)
}

fn visible(app: &App, user: &User) -> ApiResult<Vec<(Device, Access)>> {
    Ok(app.db.with(|db| {
        if user.is_admin {
            return db
                .prepare(&format!(
                    "SELECT {COLUMNS} FROM devices ORDER BY grp, devices.name"
                ))?
                .query_map([], |row| Ok((Device::from_row(row)?, Access::everything())))?
                .collect();
        }
        db.prepare(&format!(
            "SELECT {COLUMNS}, files, terminal, screen, folder FROM devices
             JOIN device_access ON device_id = devices.id AND user_id = ?1
             ORDER BY grp, devices.name"
        ))?
        .query_map([user.id], |row| {
            Ok((Device::from_row(row)?, Access::from_row(row, 9)?))
        })?
        .collect()
    })?)
}

type Slot = Arc<tokio::sync::Mutex<Option<Arc<Session>>>>;

/// Keeps one connection open per device, shared by everything that needs it.
#[derive(Default)]
pub struct Pool {
    sessions: Mutex<HashMap<String, Slot>>,
    online: Mutex<HashMap<i64, (bool, Instant)>>,
}

impl Pool {
    pub async fn session(&self, app: &App, device: &Device) -> ApiResult<Arc<Session>> {
        let slot = self
            .sessions
            .lock()
            .expect("device pool")
            .entry(device.identity())
            .or_default()
            .clone();
        let mut slot = slot.lock().await;
        if let Some(session) = slot.as_ref().filter(|session| !session.is_closed()) {
            return Ok(session.clone());
        }
        let session = device.connect(&app.key.credential()).await;
        self.remember(device.id, session.is_ok());
        let session = Arc::new(session?);
        *slot = Some(session.clone());
        Ok(session)
    }

    /// A connection that was just used, and the home folder on the device. One
    /// that died while nobody was using it is replaced.
    pub async fn ready(&self, app: &App, device: &Device) -> ApiResult<(Arc<Session>, String)> {
        let session = self.session(app, device).await?;
        if let Ok(home) = session.home().await {
            return Ok((session, home));
        }
        self.forget(device);
        let session = self.session(app, device).await?;
        let home = session.home().await?;
        Ok((session, home))
    }

    fn remember(&self, id: i64, online: bool) {
        self.online
            .lock()
            .expect("device pool")
            .insert(id, (online, Instant::now()));
    }

    pub fn forget(&self, device: &Device) {
        let mut sessions = self.sessions.lock().expect("device pool");
        sessions.remove(&device.identity());
        self.online.lock().expect("device pool").remove(&device.id);
    }

    /// Makes everything connect again. What is in use goes on.
    pub fn clear(&self) {
        self.sessions.lock().expect("device pool").clear();
    }

    pub async fn check_online(&self, devices: impl Iterator<Item = &Device>) -> HashMap<i64, bool> {
        let mut result = HashMap::new();
        let mut checks = JoinSet::new();
        for device in devices {
            let known = self
                .online
                .lock()
                .expect("device pool")
                .get(&device.id)
                .copied();
            match known {
                Some((online, at)) if at.elapsed() < ONLINE_FRESH => {
                    result.insert(device.id, online);
                }
                _ => {
                    let (id, host, port) = (device.id, device.host.clone(), device.port);
                    checks.spawn(async move {
                        let connected = timeout(ONLINE_CHECK, TcpStream::connect((host, port)));
                        (id, matches!(connected.await, Ok(Ok(_))))
                    });
                }
            }
        }
        while let Some(Ok((id, online))) = checks.join_next().await {
            self.remember(id, online);
            result.insert(id, online);
        }
        result
    }
}

pub async fn list(State(app): State<App>, user: User) -> ApiResult<Json<Vec<Value>>> {
    Ok(Json(cards(&app, &user).await?))
}

/// The devices a person can use, with whether each is online.
pub async fn cards(app: &App, user: &User) -> ApiResult<Vec<Value>> {
    let devices = visible(app, user)?;
    let online = app
        .pool
        .check_online(devices.iter().map(|(device, _)| device))
        .await;
    Ok(devices
        .into_iter()
        .map(|(device, access)| {
            let online = online.get(&device.id).copied().unwrap_or(false);
            let mut card = json!(device);
            card["online"] = online.into();
            card["access"] = json!(access);
            card
        })
        .collect())
}

#[derive(Deserialize)]
pub struct Probe {
    host: String,
    port: u16,
}

/// First step of adding a device: shows its identity so it can be approved.
pub async fn probe(
    State(app): State<App>,
    user: User,
    Json(form): Json<Probe>,
) -> ApiResult<Json<Value>> {
    user.require_admin()?;
    let target = Target {
        host: form.host.trim().to_owned(),
        port: form.port,
        user: String::new(),
    };
    let fingerprint = probe_host_key(&target).await?;
    Ok(Json(json!({
        "fingerprint": fingerprint,
        "public_key": app.key.public()?,
    })))
}

#[derive(Deserialize)]
pub struct NewDevice {
    name: String,
    host: String,
    port: u16,
    username: String,
    /// The identity the person approved in the first step.
    fingerprint: String,
    /// Used once, to install Porchside's key. It is never saved.
    #[serde(default)]
    password: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    group: String,
}

pub async fn add(
    State(app): State<App>,
    user: User,
    Json(form): Json<NewDevice>,
) -> ApiResult<Json<Device>> {
    user.require_admin()?;
    let name = form.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad("Give the device a name."));
    }
    let target = Target {
        host: form.host.trim().to_owned(),
        port: form.port,
        user: form.username.trim().to_owned(),
    };

    if !form.password.is_empty() {
        let password = Credential::Password(form.password);
        let session = Session::connect(&target, &password, &form.fingerprint)
            .await
            .map_err(|error| match error {
                SshError::AuthRejected => {
                    ApiError::bad("The device didn't accept that username and password.")
                }
                error => error.into(),
            })?;
        let os = session.detect_os().await?;
        session.install_key(&os, &app.key.public()?).await?;
    }

    let session = Session::connect(&target, &app.key.credential(), &form.fingerprint)
        .await
        .map_err(|error| match error {
            SshError::AuthRejected => ApiError::bad(
                "The device doesn't accept Porchside's key yet. Enter the password once, \
                 or add the key to the device yourself.",
            ),
            error => error.into(),
        })?;
    let os = session.detect_os().await?;

    let device = app.db.with(|db| {
        db.query_row(
            &format!(
                "INSERT INTO devices (name, host, port, username, os, icon, grp, host_key)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) RETURNING {COLUMNS}"
            ),
            (
                name,
                &target.host,
                target.port,
                &target.user,
                &os,
                form.icon.trim(),
                form.group.trim(),
                &form.fingerprint,
            ),
            Device::from_row,
        )
    })?;
    app.db.log(user.id, "add device", &device.name)?;
    Ok(Json(device))
}

#[derive(Deserialize)]
pub struct EditDevice {
    name: String,
    icon: String,
    group: String,
}

pub async fn edit(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Json(form): Json<EditDevice>,
) -> ApiResult<Json<Device>> {
    user.require_admin()?;
    if form.name.trim().is_empty() {
        return Err(ApiError::bad("Give the device a name."));
    }
    let device = app.db.with(|db| {
        db.query_row(
            &format!(
                "UPDATE devices SET name = ?2, icon = ?3, grp = ?4 WHERE id = ?1
                 RETURNING {COLUMNS}"
            ),
            (id, form.name.trim(), form.icon.trim(), form.group.trim()),
            Device::from_row,
        )
    })?;
    Ok(Json(device))
}

pub async fn remove(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    user.require_admin()?;
    let (device, _) = find(&app, &user, id)?;
    // Goes on if the browser leaves, so that the two always happen together.
    let work = async move {
        let key_removed = take_back_key(&app, &device).await;
        app.db
            .with(|db| db.execute("DELETE FROM devices WHERE id = ?1", [id]))?;
        app.pool.forget(&device);
        app.db.log(user.id, "remove device", &device.name)?;
        Ok(Json(json!({ "key_removed": key_removed })))
    };
    tokio::spawn(work).await.map_err(ApiError::internal)?
}

/// Removes Porchside's key from a device, so that it can't sign in any more.
/// The same account may have been added twice, and then keeps it.
async fn take_back_key(app: &App, device: &Device) -> bool {
    let same = |other: &Device| other.id != device.id && other.account() == device.account();
    if all(app).is_ok_and(|devices| devices.iter().any(same)) {
        return true;
    }
    let work = async {
        let session = app.pool.session(app, device).await?;
        let removed = session.remove_key(&device.os, &app.key.public()?).await;
        Ok::<_, ApiError>(removed?)
    };
    matches!(timeout(REMOVE_KEY_TIMEOUT, work).await, Ok(Ok(())))
}

pub async fn list_access(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<Value>>> {
    user.require_admin()?;
    let people = app.db.with(|db| {
        db.prepare(
            "SELECT user_id, files, terminal, screen, folder FROM device_access WHERE device_id = ?1",
        )?
        .query_map([id], |row| {
            Ok(json!({ "user_id": row.get::<_, i64>(0)?, "access": Access::from_row(row, 1)? }))
        })?
        .collect()
    })?;
    Ok(Json(people))
}

pub async fn set_access(
    State(app): State<App>,
    user: User,
    Path((id, person)): Path<(i64, i64)>,
    Json(access): Json<Access>,
) -> ApiResult<StatusCode> {
    user.require_admin()?;
    let (device, _) = find(&app, &user, id)?;
    let folder = access.folder.trim();
    if !folder.is_empty() && !folder.starts_with('/') {
        return Err(ApiError::bad("Choose a full folder path, starting with /."));
    }
    app.db.with(|db| {
        if access.files == Files::None && !access.terminal && !access.screen {
            return db.execute(
                "DELETE FROM device_access WHERE device_id = ?1 AND user_id = ?2",
                [id, person],
            );
        }
        db.execute(
            "INSERT INTO device_access (device_id, user_id, files, terminal, screen, folder)
             SELECT ?1, id, ?3, ?4, ?5, ?6 FROM users WHERE id = ?2
             ON CONFLICT (device_id, user_id) DO UPDATE
             SET files = excluded.files, terminal = excluded.terminal,
                 screen = excluded.screen, folder = excluded.folder",
            (
                id,
                person,
                access.files as i64,
                access.terminal,
                access.screen,
                folder,
            ),
        )
    })?;
    app.db.log(user.id, "change access", &device.name)?;
    Ok(StatusCode::NO_CONTENT)
}
