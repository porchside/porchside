//! The key Porchside signs in to devices with.

use std::{
    collections::HashSet,
    sync::{Arc, RwLock},
};

use axum::{Json, extract::State, http::StatusCode};
use futures_util::future::join_all;
use rusqlite::OptionalExtension;
use russh::keys::{Algorithm, PrivateKey, ssh_key::LineEnding};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use crate::{
    App,
    auth::User,
    db::Db,
    devices::{self, Device},
    error::{ApiError, ApiResult},
    ssh::{Credential, Session},
};

pub struct Key {
    current: RwLock<Arc<PrivateKey>>,
    replacing: Mutex<()>,
}

fn new_key() -> anyhow::Result<(PrivateKey, String)> {
    let mut key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519)?;
    key.set_comment("porchside");
    let text = key.to_openssh(LineEnding::LF)?.to_string();
    Ok((key, text))
}

fn public(key: &PrivateKey) -> ApiResult<String> {
    key.public_key().to_openssh().map_err(ApiError::internal)
}

impl Key {
    /// Loads the key, or makes it the first time.
    pub fn load(db: &Db) -> anyhow::Result<Self> {
        let saved: Option<String> = db.with(|db| {
            db.query_row(
                "SELECT value FROM settings WHERE key = 'ssh_key'",
                [],
                |row| row.get(0),
            )
            .optional()
        })?;
        let key = match saved {
            Some(saved) => PrivateKey::from_openssh(&saved)?,
            None => {
                let (key, text) = new_key()?;
                db.with(|db| {
                    db.execute(
                        "INSERT INTO settings (key, value) VALUES ('ssh_key', ?1)",
                        [&text],
                    )
                })?;
                key
            }
        };
        Ok(Self {
            current: RwLock::new(Arc::new(key)),
            replacing: Mutex::default(),
        })
    }

    pub fn credential(&self) -> Credential {
        Credential::Key(self.current.read().expect("key").clone())
    }

    pub fn public(&self) -> ApiResult<String> {
        public(&self.current.read().expect("key"))
    }
}

/// Replaces the key on every device, for when someone else may have seen it,
/// such as in a lost backup.
pub async fn replace(State(app): State<App>, user: User) -> ApiResult<Json<Value>> {
    user.require_admin()?;
    // Goes on if the browser leaves, because stopping halfway would leave the
    // devices with different keys.
    tokio::spawn(async move { replace_everywhere(&app, &user).await })
        .await
        .map_err(ApiError::internal)?
}

async fn replace_everywhere(app: &App, user: &User) -> ApiResult<Json<Value>> {
    let conflict = |message: String| ApiError::new(StatusCode::CONFLICT, message);
    let _only = app
        .key
        .replacing
        .try_lock()
        .map_err(|_| conflict("The key is being replaced already.".into()))?;
    // The same account may have been added twice, but has one list of keys.
    let mut devices = devices::all(app)?;
    let mut accounts = HashSet::new();
    devices.retain(|device| accounts.insert(device.account()));

    let reached = join_all(devices.iter().map(|device| app.pool.ready(app, device))).await;
    let mut sessions = Vec::new();
    let mut missing = Vec::new();
    for (device, reached) in devices.iter().zip(reached) {
        match reached {
            Ok((session, _)) => sessions.push(session),
            Err(_) => missing.push(device.name.as_str()),
        }
    }
    if !missing.is_empty() {
        return Err(conflict(format!(
            "Nothing was changed, because these can't be reached: {}. Turn them on, or \
             remove them from Porchside first.",
            missing.join(", ")
        )));
    }

    let old = app.key.public()?;
    let (key, text) = new_key().map_err(ApiError::internal)?;
    let new = public(&key)?;
    let key = Arc::new(key);
    let install = devices.iter().zip(&sessions).map(|(device, session)| {
        let (new, credential) = (&new, Credential::Key(key.clone()));
        async move {
            session.install_key(&device.os, new).await?;
            // Only counts once the device really accepts it.
            device.connect(&credential).await
        }
    });
    let added = join_all(install).await;
    let failed: Vec<&str> = devices
        .iter()
        .zip(&added)
        .filter(|(_, result)| result.is_err())
        .map(|(device, _)| device.name.as_str())
        .collect();
    if !failed.is_empty() {
        let sessions = sessions.iter().map(|session| &**session);
        remove(devices.iter().zip(sessions), &new).await;
        return Err(conflict(format!(
            "Nothing was changed, because these didn't accept a new key: {}.",
            failed.join(", ")
        )));
    }

    app.db.with(|db| {
        db.execute(
            "UPDATE settings SET value = ?1 WHERE key = 'ssh_key'",
            [&text],
        )
    })?;
    *app.key.current.write().expect("key") = key;
    app.pool.clear();
    let sessions: Vec<Session> = added.into_iter().flatten().collect();
    let left = remove(devices.iter().zip(&sessions), &old).await;
    app.db.log(user.id, "replace key", "")?;
    Ok(Json(
        json!({ "devices": devices.len(), "old_key_left_on": left }),
    ))
}

/// Removes a key from devices, and returns those where that didn't work.
async fn remove<'a>(
    devices: impl Iterator<Item = (&'a Device, &'a Session)>,
    public_key: &str,
) -> Vec<&'a str> {
    let work = devices.map(|(device, session)| async move {
        let result = session.remove_key(&device.os, public_key).await;
        if let Err(error) = &result {
            tracing::warn!(device = device.name, %error, "couldn't remove a key");
        }
        result.is_err().then_some(device.name.as_str())
    });
    join_all(work).await.into_iter().flatten().collect()
}
