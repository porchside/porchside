use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use rusqlite::Connection;

/// Each entry runs once, in order. Never edit one that has been released.
const MIGRATIONS: &[&str] = &[
    "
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

    CREATE TABLE libraries (
        id INTEGER PRIMARY KEY,
        device_id INTEGER NOT NULL REFERENCES devices(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        name TEXT NOT NULL,
        kind TEXT NOT NULL,
        everyone INTEGER NOT NULL DEFAULT 0,
        created_by INTEGER REFERENCES users(id) ON DELETE SET NULL,
        scanned_at INTEGER,
        UNIQUE (device_id, path)
    ) STRICT;

    CREATE TABLE library_access (
        library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        PRIMARY KEY (library_id, user_id)
    ) STRICT;

    CREATE TABLE media (
        id INTEGER PRIMARY KEY,
        library_id INTEGER NOT NULL REFERENCES libraries(id) ON DELETE CASCADE,
        path TEXT NOT NULL,
        title TEXT NOT NULL,
        year INTEGER,
        season INTEGER,
        episode INTEGER,
        size INTEGER NOT NULL,
        poster TEXT,
        info TEXT,
        UNIQUE (library_id, path)
    ) STRICT;

    CREATE TABLE subtitles (
        id INTEGER PRIMARY KEY,
        media_id INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
        label TEXT NOT NULL,
        path TEXT NOT NULL
    ) STRICT;
    CREATE INDEX subtitles_by_media ON subtitles (media_id);

    CREATE TABLE progress (
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        media_id INTEGER NOT NULL REFERENCES media(id) ON DELETE CASCADE,
        position REAL NOT NULL,
        duration REAL NOT NULL,
        updated_at INTEGER NOT NULL DEFAULT (unixepoch()),
        PRIMARY KEY (user_id, media_id)
    ) STRICT;

    CREATE TABLE tokens (
        id INTEGER PRIMARY KEY,
        user_id INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        token_hash TEXT NOT NULL UNIQUE,
        created_at INTEGER NOT NULL DEFAULT (unixepoch()),
        used_at INTEGER
    ) STRICT;

    CREATE TABLE activity (
        id INTEGER PRIMARY KEY,
        at INTEGER NOT NULL DEFAULT (unixepoch()),
        user_id INTEGER REFERENCES users(id) ON DELETE SET NULL,
        action TEXT NOT NULL,
        detail TEXT NOT NULL DEFAULT ''
    ) STRICT;
    ",
    // What is inside each video is read again, now with its subtitles.
    "UPDATE media SET info = NULL;",
    "ALTER TABLE device_access ADD COLUMN screen INTEGER NOT NULL DEFAULT 0;",
    // What is signed in, so that someone can sign out a TV they gave away.
    "
    ALTER TABLE sessions ADD COLUMN name TEXT NOT NULL DEFAULT '';
    ALTER TABLE sessions ADD COLUMN created_at INTEGER NOT NULL DEFAULT 0;
    ALTER TABLE sessions ADD COLUMN used_at INTEGER NOT NULL DEFAULT 0;
    ",
];

#[derive(Clone)]
pub struct Db(Arc<Mutex<Connection>>);

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    pub fn in_memory() -> anyhow::Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut connection: Connection) -> anyhow::Result<Self> {
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        let done: usize = connection.query_row("PRAGMA user_version", [], |row| {
            row.get::<_, i64>(0).map(|version| version as usize)
        })?;
        anyhow::ensure!(
            done <= MIGRATIONS.len(),
            "This data was last used by a newer Porchside, and an older one could damage it. \
             Use the newer one, or put back a backup from before you updated."
        );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updates_old_data_and_refuses_newer_data() {
        let old = Connection::open_in_memory().unwrap();
        old.execute_batch(MIGRATIONS[0]).unwrap();
        old.execute_batch(
            "INSERT INTO settings VALUES ('kept', 'yes');
             PRAGMA user_version = 1;",
        )
        .unwrap();
        let db = Db::prepare(old).unwrap();
        let (kept, version): (String, usize) = db
            .with(|db| {
                Ok((
                    db.query_row("SELECT value FROM settings", [], |row| row.get(0))?,
                    db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? as usize,
                ))
            })
            .unwrap();
        assert_eq!((kept.as_str(), version), ("yes", MIGRATIONS.len()));

        let newer = Connection::open_in_memory().unwrap();
        let version = MIGRATIONS.len() + 1;
        newer
            .execute_batch(&format!("PRAGMA user_version = {version}"))
            .unwrap();
        assert!(Db::prepare(newer).is_err());
    }
}
