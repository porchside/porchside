//! Browsing, sending and changing files on a device.

use std::sync::Arc;

use axum::{
    Json,
    body::Body,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::TryStreamExt;
use russh_sftp::{client::SftpSession, protocol::OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::io::{ReaderStream, StreamReader};

use crate::{
    App,
    auth::User,
    devices::{self, Access, Device, Files},
    error::{ApiError, ApiResult},
    ssh::{Session, SshError, open_at},
};

const CHUNK: usize = 256 * 1024;
const MAX_FOLDERS: usize = 200_000;

/// A device opened for one person, which keeps them inside what they may use.
pub struct Place {
    pub device: Device,
    access: Access,
    session: Arc<Session>,
    home: String,
    user: i64,
    need: Files,
}

impl Place {
    pub async fn open(app: &App, user: &User, id: i64, need: Files) -> ApiResult<Self> {
        let (device, access) = devices::find(app, user, id)?;
        if access.files < need {
            return Err(ApiError::forbidden());
        }
        let (session, home) = app.pool.ready(app, &device).await?;
        Ok(Self {
            device,
            access,
            session,
            home,
            user: user.id,
            need,
        })
    }

    /// Whether this person may still do this, for work that takes a while.
    pub fn check(&self, app: &App) -> ApiResult<()> {
        let user = User::load(app, self.user)?.ok_or_else(ApiError::forbidden)?;
        let (_, access) = devices::find(app, &user, self.device.id)?;
        if access.files < self.need || access.folder != self.access.folder {
            return Err(ApiError::forbidden());
        }
        Ok(())
    }

    /// Whether this person is kept inside one folder.
    pub fn is_limited(&self) -> bool {
        !self.access.folder.is_empty()
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn session_handle(&self) -> Arc<Session> {
        self.session.clone()
    }

    pub async fn sftp(&self) -> Result<&SftpSession, SshError> {
        self.session.files().await
    }

    fn start(&self) -> &str {
        if self.access.folder.is_empty() {
            &self.home
        } else {
            &self.access.folder
        }
    }

    /// The real location of something that exists, with links followed, or an
    /// error if that is outside the folder this person may use.
    pub async fn existing(&self, path: &str) -> ApiResult<String> {
        if self.is_limited() {
            real_path_inside(&self.session, &self.access.folder, path).await
        } else {
            Ok(real_path(self.sftp().await?, path).await?)
        }
    }

    /// The location of an item inside a checked folder. A link is not followed,
    /// so deleting or renaming one never touches what it points to.
    pub async fn item(&self, path: &str) -> ApiResult<String> {
        let (parent, name) = path
            .trim_end_matches('/')
            .rsplit_once('/')
            .ok_or_else(|| ApiError::bad("Choose a full path, starting with /."))?;
        check_name(name)?;
        let parent = if parent.is_empty() { "/" } else { parent };
        Ok(join(&self.existing(parent).await?, name))
    }
}

async fn real_path(sftp: &SftpSession, path: &str) -> Result<String, SshError> {
    Ok(sftp.canonicalize(path).await?)
}

/// The real location of something, or an error if that isn't inside a folder.
pub async fn real_path_inside(session: &Session, folder: &str, path: &str) -> ApiResult<String> {
    let sftp = session.files().await?;
    let (folder, real) = (real_path(sftp, folder).await?, real_path(sftp, path).await?);
    if !is_inside(&folder, &real) {
        return Err(ApiError::forbidden());
    }
    if session.windows {
        // Windows doesn't follow links when it is asked for the real location,
        // so nothing on the way there may be one.
        let mut at = folder.trim_end_matches('/').to_owned();
        for name in real[at.len()..].split('/').filter(|name| !name.is_empty()) {
            at = join(&at, name);
            if session.is_hidden_link(&at).await? {
                return Err(ApiError::forbidden());
            }
        }
    }
    Ok(real)
}

pub fn join(folder: &str, name: &str) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

pub fn name_of(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(path)
}

fn is_inside(folder: &str, path: &str) -> bool {
    let folder = folder.trim_end_matches('/');
    path.strip_prefix(folder)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

pub fn check_name(name: &str) -> ApiResult<()> {
    if matches!(name, "" | "." | "..") || name.contains(['/', '\\', '\0']) {
        return Err(ApiError::bad("That name can't be used."));
    }
    Ok(())
}

/// Checks a name that comes from one device and will be used on another.
pub fn check_copied_name(name: &str, target: &Session) -> ApiResult<()> {
    if check_name(name).is_err() || (target.windows && name.contains(':')) {
        return Err(ApiError::bad(format!(
            "“{name}” can't be copied, because of its name. Rename it first."
        )));
    }
    Ok(())
}

#[derive(Serialize)]
struct Entry {
    name: String,
    folder: bool,
    link: bool,
    size: u64,
    modified: u32,
}

#[derive(Deserialize)]
pub struct At {
    #[serde(default)]
    path: String,
}

pub async fn list(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Query(at): Query<At>,
) -> ApiResult<Json<Value>> {
    let place = Place::open(&app, &user, id, Files::Read).await?;
    Ok(Json(listing(&place, &at.path).await?))
}

pub async fn listing(place: &Place, path: &str) -> ApiResult<Value> {
    let wanted = if path.is_empty() { place.start() } else { path };
    let path = place.existing(wanted).await?;
    let sftp = place.sftp().await?;

    let mut entries = Vec::new();
    for item in place.session.read_folder(&path).await? {
        let (name, mut details) = (item.name, item.details);
        let link = details.is_symlink();
        if link && let Ok(target) = sftp.metadata(join(&path, &name)).await {
            details = target;
        }
        entries.push(Entry {
            folder: details.is_dir(),
            size: details.size.unwrap_or(0),
            modified: details.mtime.unwrap_or(0),
            link,
            name,
        });
    }
    // Hidden ones come last, or a home folder would begin with a screen full of them.
    entries.sort_by_cached_key(|entry| {
        let hidden = entry.name.starts_with('.');
        (hidden, !entry.folder, entry.name.to_lowercase())
    });

    let parent = path
        .trim_end_matches('/')
        .rsplit_once('/')
        .map(|(parent, _)| if parent.is_empty() { "/" } else { parent });
    let parent = match parent {
        Some(parent) => place.existing(parent).await.ok(),
        None => None,
    };
    Ok(json!({
        "path": path,
        "parent": parent,
        "writable": place.access.files == Files::Write,
        "entries": entries,
    }))
}

/// The first and last byte asked for, or None for the whole file.
fn parse_range(value: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(range) = value.strip_prefix("bytes=") else {
        return Ok(None);
    };
    if range.contains(',') {
        return Ok(None);
    }
    let (first, last) = range.split_once('-').ok_or(())?;
    let (first, last) = match (first.trim(), last.trim()) {
        ("", suffix) => {
            let count: u64 = suffix.parse().map_err(|_| ())?;
            (size.saturating_sub(count), size.wrapping_sub(1))
        }
        (first, "") => (first.parse().map_err(|_| ())?, size.wrapping_sub(1)),
        (first, last) => (
            first.parse().map_err(|_| ())?,
            last.parse::<u64>()
                .map_err(|_| ())?
                .min(size.wrapping_sub(1)),
        ),
    };
    if size == 0 || first >= size || first > last {
        return Err(());
    }
    Ok(Some((first, last)))
}

pub fn percent_encode(name: &str) -> String {
    name.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'-' | b'_' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// Only types that can't run scripts may open inside Porchside's own address.
fn safe_to_show(mime: &str) -> bool {
    (mime.starts_with("image/") && mime != "image/svg+xml")
        || mime.starts_with("video/")
        || mime.starts_with("audio/")
}

/// Sends a file, or the part a player asked for.
pub async fn send(
    session: &Session,
    path: &str,
    headers: &HeaderMap,
    show: bool,
) -> ApiResult<Response> {
    let sftp = session.files().await?;
    let details = sftp.metadata(path).await.map_err(SshError::from)?;
    if details.is_dir() {
        return Err(ApiError::bad("That's a folder, not a file."));
    }
    let size = details.size.unwrap_or(0);
    let tag = format!("\"{size:x}-{:x}\"", details.mtime.unwrap_or(0));

    let same_file = headers
        .get(header::IF_RANGE)
        .is_none_or(|value| value.as_bytes() == tag.as_bytes());
    let range = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok())
        .filter(|_| same_file)
        .map_or(Ok(None), |value| parse_range(value, size));
    let Ok(range) = range else {
        return Ok((
            StatusCode::RANGE_NOT_SATISFIABLE,
            [(header::CONTENT_RANGE, format!("bytes */{size}"))],
        )
            .into_response());
    };

    let (first, length) = match range {
        Some((first, last)) => (first, last - first + 1),
        None => (0, size),
    };
    let mime = mime_guess::from_path(name_of(path)).first_or_octet_stream();
    let show = show && safe_to_show(mime.essence_str());
    let mime = if show {
        mime.essence_str()
    } else {
        // So that nothing saved on a device can act as a part of Porchside.
        "application/octet-stream"
    };
    let disposition = format!(
        "{}; filename*=UTF-8''{}",
        if show { "inline" } else { "attachment" },
        percent_encode(name_of(path))
    );

    let file = open_at(sftp, path, first).await?;
    let body = Body::from_stream(ReaderStream::with_capacity(file.take(length), CHUNK));
    let mut response = Response::new(body);
    if let Some((first, last)) = range {
        *response.status_mut() = StatusCode::PARTIAL_CONTENT;
        set(
            &mut response,
            header::CONTENT_RANGE,
            &format!("bytes {first}-{last}/{size}"),
        )?;
    }
    set(&mut response, header::CONTENT_LENGTH, &length.to_string())?;
    set(&mut response, header::CONTENT_TYPE, mime)?;
    set(&mut response, header::CONTENT_DISPOSITION, &disposition)?;
    set(&mut response, header::ETAG, &tag)?;
    set(&mut response, header::ACCEPT_RANGES, "bytes")?;
    set(&mut response, header::CACHE_CONTROL, "private, no-cache")?;
    set(&mut response, header::X_CONTENT_TYPE_OPTIONS, "nosniff")?;
    Ok(response)
}

fn set(response: &mut Response, name: header::HeaderName, value: &str) -> ApiResult<()> {
    let value = HeaderValue::from_str(value).map_err(ApiError::internal)?;
    response.headers_mut().insert(name, value);
    Ok(())
}

#[derive(Deserialize)]
pub struct Download {
    path: String,
    #[serde(default)]
    show: bool,
}

pub async fn download(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Query(query): Query<Download>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let place = Place::open(&app, &user, id, Files::Read).await?;
    let path = place.existing(&query.path).await?;
    send(place.session(), &path, &headers, query.show).await
}

#[derive(Deserialize)]
pub struct Upload {
    path: String,
    #[serde(default)]
    replace: bool,
}

async fn exists(sftp: &SftpSession, path: &str) -> Result<bool, SshError> {
    // Unlike try_exists, this also notices a link that points nowhere.
    match sftp.symlink_metadata(path).await {
        Ok(_) => Ok(true),
        Err(error) => match SshError::from(error) {
            error if error.is_missing() => Ok(false),
            error => Err(error),
        },
    }
}

/// Writes under a temporary name first, so a broken upload never leaves a
/// half-written file behind or damages the one it was replacing.
pub async fn upload(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Query(query): Query<Upload>,
    body: Body,
) -> ApiResult<StatusCode> {
    let place = Place::open(&app, &user, id, Files::Write).await?;
    let path = place.item(&query.path).await?;
    let sftp = place.sftp().await?;
    if !query.replace && exists(sftp, &path).await? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "Something with that name is already there.",
        ));
    }
    let part = format!("{path}.{}.part", &crate::auth::new_token()[..8]);
    let written: Result<(), SshError> = async {
        let mut file = sftp
            .open_with_flags(
                part.as_str(),
                OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
            )
            .await?;
        let mut data = StreamReader::new(body.into_data_stream().map_err(std::io::Error::other));
        tokio::io::copy_buf(&mut data, &mut file).await?;
        file.shutdown().await?;
        put_in_place(sftp, &part, &path).await
    }
    .await;
    if let Err(error) = written {
        let _ = sftp.remove_file(part.as_str()).await;
        return Err(error.into());
    }
    app.db
        .log(user.id, "upload", &format!("{}: {path}", place.device.name))?;
    Ok(StatusCode::CREATED)
}

pub async fn put_in_place(sftp: &SftpSession, part: &str, path: &str) -> Result<(), SshError> {
    if sftp.posix_rename(part, path).await? {
        return Ok(());
    }
    // Servers without that extension can't replace a file in one step.
    if exists(sftp, path).await? {
        sftp.remove_file(path).await?;
    }
    Ok(sftp.rename(part, path).await?)
}

pub async fn new_folder(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Json(at): Json<At>,
) -> ApiResult<StatusCode> {
    let place = Place::open(&app, &user, id, Files::Write).await?;
    let path = place.item(&at.path).await?;
    let sftp = place.sftp().await?;
    if exists(sftp, &path).await? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "Something with that name is already there.",
        ));
    }
    sftp.create_dir(path.as_str())
        .await
        .map_err(SshError::from)?;
    Ok(StatusCode::CREATED)
}

#[derive(Deserialize)]
pub struct Move {
    from: String,
    to: String,
}

pub async fn rename(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Json(form): Json<Move>,
) -> ApiResult<StatusCode> {
    let place = Place::open(&app, &user, id, Files::Write).await?;
    let from = place.item(&form.from).await?;
    let to = place.item(&form.to).await?;
    let sftp = place.sftp().await?;
    if exists(sftp, &to).await? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "Something with that name is already there.",
        ));
    }
    sftp.rename(from.as_str(), to.as_str())
        .await
        .map_err(SshError::from)?;
    app.db.log(
        user.id,
        "rename",
        &format!("{}: {from} to {to}", place.device.name),
    )?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Query(at): Query<At>,
) -> ApiResult<StatusCode> {
    let place = Place::open(&app, &user, id, Files::Write).await?;
    let path = place.item(&at.path).await?;
    remove_tree(&place.session, &path).await?;
    app.db
        .log(user.id, "delete", &format!("{}: {path}", place.device.name))?;
    Ok(StatusCode::NO_CONTENT)
}

/// Removes a file, a link, or a folder with everything in it. Links inside are
/// removed, not followed.
async fn remove_tree(session: &Session, path: &str) -> Result<(), SshError> {
    let sftp = session.files().await?;
    let details = sftp.symlink_metadata(path).await?;
    if !details.is_dir() || session.is_hidden_link(path).await? {
        return remove_one(session, path).await;
    }
    let mut folders = vec![path.to_owned()];
    let mut next = 0;
    while next < folders.len() {
        let folder = folders[next].clone();
        next += 1;
        for item in session.read_folder(&folder).await? {
            let path = join(&folder, &item.name);
            if item.details.is_dir() && !session.is_hidden_link(&path).await? {
                folders.push(path);
            } else {
                remove_one(session, &path).await?;
            }
        }
        if folders.len() > MAX_FOLDERS {
            return Err(SshError::TooMany);
        }
    }
    for folder in folders.iter().rev() {
        sftp.remove_dir(folder.as_str()).await?;
    }
    Ok(())
}

/// Removes a file or a link, but never what a link points to.
async fn remove_one(session: &Session, path: &str) -> Result<(), SshError> {
    let sftp = session.files().await?;
    match sftp.remove_file(path).await {
        // Windows treats a link to a folder as a folder. This only works for an
        // empty one, so it can't remove anything else.
        Err(_) if session.windows => Ok(sftp.remove_dir(path).await?),
        result => Ok(result?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-99", 1000), Ok(Some((0, 99))));
        assert_eq!(parse_range("bytes=900-", 1000), Ok(Some((900, 999))));
        assert_eq!(parse_range("bytes=-100", 1000), Ok(Some((900, 999))));
        assert_eq!(parse_range("bytes=-5000", 1000), Ok(Some((0, 999))));
        assert_eq!(parse_range("bytes=990-5000", 1000), Ok(Some((990, 999))));
        assert_eq!(parse_range("bytes=0-1,5-6", 1000), Ok(None));
        assert_eq!(parse_range("bytes=1000-", 1000), Err(()));
        assert_eq!(parse_range("bytes=5-2", 1000), Err(()));
        assert_eq!(parse_range("bytes=0-", 0), Err(()));
    }

    #[test]
    fn staying_inside_a_folder() {
        assert!(is_inside("/home/mum", "/home/mum"));
        assert!(is_inside("/home/mum", "/home/mum/Movies"));
        assert!(!is_inside("/home/mum", "/home/mummy"));
        assert!(!is_inside("/home/mum", "/home"));
        assert!(is_inside("/", "/etc"));
    }

    #[test]
    fn names() {
        for bad in ["", ".", "..", "a/b", "a\\b", "a\0b"] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
        assert!(check_name("Holiday 2026 (1).jpg").is_ok());
        assert_eq!(name_of("/C:/Users/me/film.mkv"), "film.mkv");
        assert_eq!(join("/", "etc"), "/etc");
    }
}
