//! Movie and show libraries: folders on any device, shown as one collection.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::Arc,
};

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use rusqlite::{OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;

use crate::{
    App,
    auth::User,
    devices::{self, Files},
    error::{ApiError, ApiResult},
    files::{self, Place, join, name_of},
    names,
    ssh::{MAX_ITEMS, Session, SshError},
    subtitles,
};

const MAX_DEPTH: usize = 8;
const MAX_SUBTITLE: u64 = 10 * 1024 * 1024;
const MAX_SUBTITLES: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct Library {
    id: i64,
    device_id: i64,
    device: String,
    path: String,
    name: String,
    kind: String,
    everyone: bool,
    scanned_at: Option<i64>,
    items: i64,
}

const LIBRARY: &str = "SELECT libraries.id, device_id, devices.name, path, libraries.name, kind,
    everyone, scanned_at, (SELECT count(*) FROM media WHERE library_id = libraries.id)
    FROM libraries JOIN devices ON devices.id = device_id";

/// Libraries a person can watch: their own, those for everyone, and those
/// shared with them. ?1 is always the person.
const CAN_WATCH: &str = "(libraries.created_by = ?1 OR libraries.everyone OR EXISTS (
    SELECT 1 FROM library_access WHERE library_id = libraries.id AND user_id = ?1))";

impl Library {
    fn from_row(row: &Row) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            device_id: row.get(1)?,
            device: row.get(2)?,
            path: row.get(3)?,
            name: row.get(4)?,
            kind: row.get(5)?,
            everyone: row.get(6)?,
            scanned_at: row.get(7)?,
            items: row.get(8)?,
        })
    }
}

pub async fn list(State(app): State<App>, user: User) -> ApiResult<Json<Vec<Library>>> {
    let libraries = app.db.with(|db| {
        db.prepare(&format!(
            "{LIBRARY} WHERE ?2 OR {CAN_WATCH} ORDER BY libraries.name"
        ))?
        .query_map((user.id, user.is_admin), Library::from_row)?
        .collect()
    })?;
    Ok(Json(libraries))
}

#[derive(Deserialize)]
pub struct NewLibrary {
    device_id: i64,
    path: String,
    name: String,
    /// "movies" or "shows".
    kind: String,
}

pub async fn add(
    State(app): State<App>,
    user: User,
    Json(form): Json<NewLibrary>,
) -> ApiResult<Json<Library>> {
    user.require_admin()?;
    if !matches!(form.kind.as_str(), "movies" | "shows") {
        return Err(ApiError::bad("Choose movies or shows."));
    }
    let place = Place::open(&app, &user, form.device_id, Files::Read).await?;
    let path = place.existing(&form.path).await?;
    let name = match form.name.trim() {
        "" => name_of(&path),
        name => name,
    };
    let id = app.db.with(|db| {
        db.query_row(
            "INSERT INTO libraries (device_id, path, name, kind, created_by)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (device_id, path) DO UPDATE SET name = excluded.name, kind = excluded.kind
             RETURNING id",
            (form.device_id, &path, name, &form.kind, user.id),
            |row| row.get::<_, i64>(0),
        )
    })?;
    app.db.log(
        user.id,
        "add library",
        &format!("{}: {path}", place.device.name),
    )?;
    scan(&app, id, &place, &path).await?;
    Ok(Json(app.db.with(|db| {
        db.query_row(
            &format!("{LIBRARY} WHERE libraries.id = ?1"),
            [id],
            Library::from_row,
        )
    })?))
}

fn device_and_path(app: &App, id: i64) -> ApiResult<(i64, String)> {
    Ok(app.db.with(|db| {
        db.query_row(
            "SELECT device_id, path FROM libraries WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    })?)
}

pub async fn rescan(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    user.require_admin()?;
    let (device, path) = device_and_path(&app, id)?;
    let place = Place::open(&app, &user, device, Files::Read).await?;
    let found = scan(&app, id, &place, &path).await?;
    Ok(Json(json!({ "items": found })))
}

pub async fn remove(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    user.require_admin()?;
    app.db
        .with(|db| db.execute("DELETE FROM libraries WHERE id = ?1", [id]))?;
    app.db.log(user.id, "remove library", &id.to_string())?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, Deserialize)]
pub struct Sharing {
    everyone: bool,
    #[serde(default)]
    people: Vec<i64>,
}

pub async fn sharing(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<Json<Sharing>> {
    user.require_admin()?;
    Ok(Json(app.db.with(|db| {
        Ok(Sharing {
            everyone: db.query_row(
                "SELECT everyone FROM libraries WHERE id = ?1",
                [id],
                |row| row.get(0),
            )?,
            people: db
                .prepare("SELECT user_id FROM library_access WHERE library_id = ?1")?
                .query_map([id], |row| row.get(0))?
                .collect::<Result<_, _>>()?,
        })
    })?))
}

pub async fn share(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Json(form): Json<Sharing>,
) -> ApiResult<StatusCode> {
    user.require_admin()?;
    app.db.with(|db| {
        let step = db.transaction()?;
        step.execute(
            "UPDATE libraries SET everyone = ?2 WHERE id = ?1",
            (id, form.everyone),
        )?;
        step.execute("DELETE FROM library_access WHERE library_id = ?1", [id])?;
        for person in &form.people {
            step.execute(
                "INSERT OR IGNORE INTO library_access (library_id, user_id)
                 SELECT ?1, id FROM users WHERE id = ?2",
                [id, *person],
            )?;
        }
        step.commit()
    })?;
    app.db.log(user.id, "share library", &id.to_string())?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Default)]
struct Folder {
    videos: Vec<(String, u64)>,
    subtitles: Vec<String>,
    pictures: Vec<String>,
}

/// The subtitle files that may belong to the videos in one folder.
#[derive(Default)]
struct Texts<'a> {
    /// Name and path, sorted by name.
    all: Vec<(&'a str, String)>,
    /// Those in "Subs/<video name>".
    by_video: HashMap<&'a str, Vec<String>>,
}

impl<'a> Texts<'a> {
    /// Finds them for every folder. Releases often keep subtitles in "Subs", or
    /// in "Subs/<video name>".
    fn collect(folders: &'a HashMap<String, Folder>) -> HashMap<&'a str, Self> {
        let mut found: HashMap<&str, Self> = HashMap::new();
        for (path, folder) in folders
            .iter()
            .filter(|(_, folder)| !folder.subtitles.is_empty())
        {
            let named = || {
                folder
                    .subtitles
                    .iter()
                    .map(move |name| (name.as_str(), join(path, name)))
            };
            found.entry(path).or_default().all.extend(named());
            for (at, _) in path.match_indices('/') {
                let mut below = path[at + 1..].split('/');
                let first = below.next().unwrap_or("").to_lowercase();
                if !matches!(first.as_str(), "subs" | "sub" | "subtitles") {
                    continue;
                }
                let texts = found.entry(&path[..at]).or_default();
                texts.all.extend(named());
                if let Some(video) = below.next() {
                    let own = texts.by_video.entry(video).or_default();
                    own.extend(named().map(|(_, path)| path));
                }
            }
        }
        for texts in found.values_mut() {
            texts.all.sort();
        }
        found
    }

    /// Label and path of those that belong to a video.
    fn of(&self, stem: &str, alone: bool) -> Vec<(String, String)> {
        let first = if alone {
            0
        } else {
            self.all.partition_point(|(name, _)| *name < stem)
        };
        let own = self.by_video.get(stem).into_iter().flatten();
        let found: BTreeSet<_> = self.all[first..]
            .iter()
            .take_while(|(name, _)| alone || name.starts_with(stem))
            .map(|(_, path)| path)
            .chain(own)
            .take(MAX_SUBTITLES)
            .map(|path| (names::subtitle_label(name_of(path), stem), path.clone()))
            .collect();
        found.into_iter().collect()
    }
}

/// Finds every video under a folder and remembers it. Watching progress is
/// kept for files that are still there.
async fn scan(app: &App, id: i64, place: &Place, root: &str) -> ApiResult<usize> {
    let folders = walk(place.session(), root).await?;
    let nearby = Texts::collect(&folders);
    let mut found = Vec::new();
    for (path, folder) in &folders {
        let alone = folder.videos.len() == 1;
        for (name, size) in &folder.videos {
            let stem = names::split_extension(name).0;
            let texts = nearby
                .get(path.trim_end_matches('/'))
                .map(|texts| texts.of(stem, alone))
                .unwrap_or_default();

            let poster = folder.pictures.iter().find(|picture| {
                let picture = names::split_extension(picture).0;
                picture == stem
                    || picture == format!("{stem}-poster")
                    || matches!(
                        picture.to_lowercase().as_str(),
                        "poster" | "folder" | "cover"
                    )
            });
            found.push((
                join(path, name),
                names::parse(name),
                *size,
                poster.map(|picture| join(path, picture)),
                texts,
            ));
        }
    }

    app.db.with(|db| {
        let step = db.transaction()?;
        let mut keep = HashSet::new();
        for (path, title, size, poster, texts) in &found {
            let media: i64 = step.query_row(
                "INSERT INTO media (library_id, path, title, year, season, episode, size, poster)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (library_id, path) DO UPDATE SET
                    title = excluded.title, year = excluded.year, season = excluded.season,
                    episode = excluded.episode, poster = excluded.poster,
                    info = CASE WHEN size = excluded.size THEN info END, size = excluded.size
                 RETURNING id",
                (
                    id,
                    path,
                    &title.title,
                    title.year,
                    title.season,
                    title.episode,
                    *size as i64,
                    poster,
                ),
                |row| row.get(0),
            )?;
            keep.insert(media);
            step.execute("DELETE FROM subtitles WHERE media_id = ?1", [media])?;
            for (label, path) in texts {
                step.execute(
                    "INSERT INTO subtitles (media_id, label, path) VALUES (?1, ?2, ?3)",
                    (media, label, path),
                )?;
            }
        }
        let known: Vec<i64> = step
            .prepare("SELECT id FROM media WHERE library_id = ?1")?
            .query_map([id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        for media in known.iter().filter(|media| !keep.contains(*media)) {
            step.execute("DELETE FROM media WHERE id = ?1", [media])?;
        }
        step.execute(
            "UPDATE libraries SET scanned_at = unixepoch() WHERE id = ?1",
            [id],
        )?;
        step.commit()
    })?;
    Ok(found.len())
}

async fn walk(session: &Session, root: &str) -> Result<HashMap<String, Folder>, SshError> {
    let mut folders = HashMap::new();
    let mut kept = 0;
    let mut waiting = vec![(root.trim_end_matches('/').to_owned(), 0)];
    while let Some((path, depth)) = waiting.pop() {
        let folder = if depth == 0 { root } else { &path };
        let items = match session.read_folder(folder).await {
            Ok(items) => items,
            // One locked folder shouldn't stop the rest from being found.
            Err(error) if depth > 0 && error.status().is_some() => {
                tracing::warn!(path, %error, "skipped a folder while scanning");
                continue;
            }
            Err(error) => return Err(error),
        };
        let mut folder = Folder::default();
        for item in items {
            let (name, details) = (item.name, item.details);
            if name.starts_with('.') || details.is_symlink() {
                continue;
            }
            if details.is_dir() {
                let inside = join(&path, &name);
                if depth < MAX_DEPTH && !session.is_hidden_link(&inside).await? {
                    waiting.push((inside, depth + 1));
                }
            } else if names::is_video(&name) {
                folder.videos.push((name, details.size.unwrap_or(0)));
            } else if names::is_subtitle(&name) {
                folder.subtitles.push(name);
            } else if matches!(
                names::split_extension(&name).1.as_str(),
                "jpg" | "jpeg" | "png" | "webp"
            ) {
                folder.pictures.push(name);
            }
        }
        kept += folder.videos.len() + folder.subtitles.len() + folder.pictures.len();
        folders.insert(path, folder);
        if kept > MAX_ITEMS || folders.len() + waiting.len() > MAX_ITEMS {
            return Err(SshError::TooMany);
        }
    }
    Ok(folders)
}

pub async fn media(State(app): State<App>, user: User) -> ApiResult<Json<Vec<Value>>> {
    Ok(Json(items(&app, &user).await?))
}

/// Everything a person can watch, with how far they are.
pub async fn items(app: &App, user: &User) -> ApiResult<Vec<Value>> {
    let mut items: Vec<Value> = app.db.with(|db| {
        db.prepare(&format!(
            "SELECT media.id, title, year, season, episode, media.size, poster IS NOT NULL,
                    libraries.kind, devices.id, devices.name, position, duration, updated_at
             FROM media
             JOIN libraries ON libraries.id = library_id
             JOIN devices ON devices.id = device_id
             LEFT JOIN progress ON media_id = media.id AND user_id = ?1
             WHERE {CAN_WATCH}
             ORDER BY title COLLATE NOCASE, year, season, episode"
        ))?
        .query_map([user.id], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "title": row.get::<_, String>(1)?,
                "year": row.get::<_, Option<i64>>(2)?,
                "season": row.get::<_, Option<i64>>(3)?,
                "episode": row.get::<_, Option<i64>>(4)?,
                "size": row.get::<_, i64>(5)?,
                "poster": row.get::<_, bool>(6)?,
                "kind": row.get::<_, String>(7)?,
                "device_id": row.get::<_, i64>(8)?,
                "device": row.get::<_, String>(9)?,
                "position": row.get::<_, Option<f64>>(10)?,
                "duration": row.get::<_, Option<f64>>(11)?,
                "watched_at": row.get::<_, Option<i64>>(12)?,
            }))
        })?
        .collect()
    })?;
    let ids: HashSet<i64> = items
        .iter()
        .filter_map(|item| item["device_id"].as_i64())
        .collect();
    let devices = ids
        .into_iter()
        .map(|id| devices::find_any(app, id))
        .collect::<ApiResult<Vec<_>>>()?;
    let online = app.pool.check_online(devices.iter()).await;
    for item in &mut items {
        let id = item["device_id"].as_i64().unwrap_or(0);
        item["online"] = online.get(&id).copied().unwrap_or(false).into();
    }
    Ok(items)
}

/// One film or episode, once we know this person may watch it.
pub struct Media {
    pub id: i64,
    device: i64,
    /// The folder of its library.
    root: String,
    path: String,
    poster: Option<String>,
}

impl Media {
    /// Being allowed to watch something doesn't give access to the device's
    /// files, so this connects without checking file permissions.
    async fn session(&self, app: &App) -> ApiResult<Arc<Session>> {
        let device = devices::find_any(app, self.device)?;
        Ok(app.pool.ready(app, &device).await?.0)
    }

    /// Someone who can change files there could have replaced one with a link
    /// since the last scan, so it has to be inside the library still.
    async fn send(&self, app: &App, path: &str, headers: &HeaderMap) -> ApiResult<Response> {
        let session = self.session(app).await?;
        let path = files::real_path_inside(&session, &self.root, path).await?;
        files::send(&session, &path, headers, true).await
    }

    pub async fn send_video(&self, app: &App, headers: &HeaderMap) -> ApiResult<Response> {
        self.send(app, &self.path, headers).await
    }
}

pub fn find(app: &App, user: &User, id: i64) -> ApiResult<Media> {
    Ok(app.db.with(|db| {
        db.query_row(
            &format!(
                "SELECT media.id, device_id, libraries.path, media.path, poster FROM media
                 JOIN libraries ON libraries.id = library_id
                 WHERE media.id = ?2 AND {CAN_WATCH}"
            ),
            [user.id, id],
            |row| {
                Ok(Media {
                    id: row.get(0)?,
                    device: row.get(1)?,
                    root: row.get(2)?,
                    path: row.get(3)?,
                    poster: row.get(4)?,
                })
            },
        )
    })?)
}

pub async fn stream(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    find(&app, &user, id)?.send_video(&app, &headers).await
}

pub async fn poster(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let media = find(&app, &user, id)?;
    let Some(poster) = &media.poster else {
        return Err(ApiError::not_found());
    };
    media.send(&app, poster, &headers).await
}

pub async fn list_subtitles(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<Json<Vec<Value>>> {
    let media = find(&app, &user, id)?;
    let texts = app.db.with(|db| {
        db.prepare("SELECT id, label FROM subtitles WHERE media_id = ?1 ORDER BY label, id")?
            .query_map([media.id], |row| {
                Ok(json!({ "id": row.get::<_, i64>(0)?, "label": row.get::<_, String>(1)? }))
            })?
            .collect()
    })?;
    Ok(Json(texts))
}

#[derive(Deserialize)]
pub struct Shift {
    /// Moves the subtitles, in milliseconds. Negative is earlier.
    #[serde(default)]
    shift: i64,
}

pub async fn subtitle(
    State(app): State<App>,
    user: User,
    Path((id, text)): Path<(i64, i64)>,
    Query(query): Query<Shift>,
) -> ApiResult<Response> {
    let media = find(&app, &user, id)?;
    let path: Option<String> = app.db.with(|db| {
        db.query_row(
            "SELECT path FROM subtitles WHERE id = ?1 AND media_id = ?2",
            [text, media.id],
            |row| row.get(0),
        )
        .optional()
    })?;
    let path = path.ok_or_else(ApiError::not_found)?;
    let session = media.session(&app).await?;
    let path = files::real_path_inside(&session, &media.root, &path).await?;
    let file = crate::ssh::open_at(session.files().await?, &path, 0).await?;
    let mut bytes = Vec::new();
    file.take(MAX_SUBTITLE)
        .read_to_end(&mut bytes)
        .await
        .map_err(SshError::from)?;
    Ok((
        [(header::CONTENT_TYPE, "text/vtt; charset=utf-8")],
        subtitles::to_vtt(&subtitles::decode(&bytes), query.shift),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct Progress {
    position: f64,
    duration: f64,
}

pub async fn save_progress(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Json(form): Json<Progress>,
) -> ApiResult<StatusCode> {
    let media = find(&app, &user, id)?;
    app.db.with(|db| {
        db.execute(
            "INSERT INTO progress (user_id, media_id, position, duration)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (user_id, media_id) DO UPDATE SET
                position = excluded.position, duration = excluded.duration,
                updated_at = unixepoch()",
            (
                user.id,
                media.id,
                form.position.max(0.0),
                form.duration.max(0.0),
            ),
        )
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_subtitles_of_each_video() {
        let folder = |videos: &[&str], subtitles: &[&str]| Folder {
            videos: videos.iter().map(|name| (name.to_string(), 1)).collect(),
            subtitles: subtitles.iter().map(|name| name.to_string()).collect(),
            pictures: Vec::new(),
        };
        let folders = HashMap::from([
            (
                "/films".into(),
                folder(&["One.mkv", "Two.mkv"], &["One.srt", "One.fr.srt"]),
            ),
            ("/films/Subs/Two".into(), folder(&[], &["2_English.srt"])),
            ("/films/Three".into(), folder(&["Three.mkv"], &[])),
            ("/films/Three/subs".into(), folder(&[], &["any.srt"])),
        ]);
        let nearby = Texts::collect(&folders);
        let paths = |folder: &str, stem, alone| -> Vec<String> {
            let texts = nearby[folder].of(stem, alone).into_iter();
            texts.map(|(_, path)| path).collect()
        };
        let mut one = paths("/films", "One", false);
        one.sort();
        assert_eq!(one, ["/films/One.fr.srt", "/films/One.srt"]);
        let two = paths("/films", "Two", false);
        assert_eq!(two, ["/films/Subs/Two/2_English.srt"]);
        let three = paths("/films/Three", "Three", true);
        assert_eq!(three, ["/films/Three/subs/any.srt"]);
        assert_eq!(paths("/films", "Three", false), [""; 0]);
    }
}
