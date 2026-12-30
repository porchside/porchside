use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use rusqlite::Connection;

/// Each entry runs once, in order. Never edit one that has been released.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    ) STRICT;

    CREATE TABLE users (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE COLLATE NOCASE,
        password_hash TEXT NOT NULL,
        is_admin INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL DEFAULT (unixepoch())
    ) STRICT;

    CREATE TABLE sessions (
        token_hash TEXT PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        expires_at INTEGER NOT NULL
    ) STRICT;

    CREATE TABLE devices (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL,
        host TEXT NOT NULL,
        port INTEGER NOT NULL,
        username TEXT NOT NULL,
        os TEXT NOT NULL,
        icon TEXT NOT NULL DEFAULT '',
        grp TEXT NOT NULL DEFAULT '',
        host_key TEXT NOT NULL
    ) STRICT;

    CREATE TABLE device_access (
        device_id INTEGER NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        files INTEGER NOT NULL,
        terminal INTEGER NOT NULL,
        folder TEXT NOT NULL DEFAULT '',
        PRIMARY KEY (device_id, user_id)
    ) STRICT;

    CREATE TABLE activity (
        id INTEGER PRIMARY KEY,
        at INTEGER NOT NULL DEFAULT (unixepoch()),
        user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
        action TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT ''
    ) STRICT;
"];

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> rusqlite::Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut connection: Connection) -> rusqlite::Result<Self> {
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        let done: usize = connection.query_row("PRAGMA user_version", [], |row| {
            row.get::<_, i64>(0).map(|version| version as usize)
        })?;
        for (index, migration) in MIGRATIONS.iter().enumerate().skip(done) {
            let step = connection.transaction()?;
            step.execute_batch(migration)?;
            step.execute_batch(&format!("PRAGMA user_version = {}", index + 1))?;
            step.commit()?;
        }
        Ok(Self(Arc::new(Mutex::new(connection))))
    }

    /// Runs a short piece of database work. Never hold this across an await.
    pub fn with<T>(
        &self,
        work: impl FnOnce(&mut Connection) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        work(
            &mut self
                .0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }

    pub fn log(&self, user_id: i64, action: &str, detail: &str) -> rusqlite::Result<()> {
        self.with(|db| {
            db.execute(
                "INSERT INTO activity (user_id, action, detail) VALUES (?1, ?2, ?3)",
                (user_id, action, detail),
            )
        })?;
        Ok(())
    }
}
