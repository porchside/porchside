//! Downloads folders as one ZIP file, made while it is being sent.

use std::io;

use axum::{
    body::{Body, Bytes},
    extract::{Path, Query, State},
    http::header,
    response::{IntoResponse, Response},
};
use russh_sftp::protocol::FileAttributes;
use serde::Deserialize;
use tokio::{
    io::{AsyncRead, AsyncReadExt},
    sync::mpsc,
};
use tokio_stream::wrappers::ReceiverStream;

use crate::{
    App,
    auth::User,
    devices::Files,
    error::{ApiError, ApiResult},
    files::{Place, check_name, join, name_of, percent_encode},
    ssh::{MAX_ITEMS, SshError, is_special, open_at},
};

const LEFT_OUT: &str = "Not in this download.txt";
const MAX_LEFT_OUT: usize = 1000;
/// How much is read of a file that says it is empty, which some system files do.
const UNKNOWN_SIZE: u64 = 1024 * 1024;

#[derive(Deserialize)]
pub struct Wanted {
    folder: String,
    /// What to take from the folder, with a / between the names.
    names: String,
}

struct Item {
    path: String,
    /// Its place in the ZIP file.
    name: String,
    details: FileAttributes,
}

pub async fn download(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Query(wanted): Query<Wanted>,
) -> ApiResult<Response> {
    let place = Place::open(&app, &user, id, Files::Read).await?;
    let folder = place.existing(&wanted.folder).await?;
    let mut chosen = Vec::new();
    for name in wanted.names.split('/').filter(|name| !name.is_empty()) {
        check_name(name)?;
        // Someone who chooses a link wants what it points to.
        let path = place.existing(&join(&folder, name)).await?;
        let details = place.sftp().await?.metadata(path.as_str()).await;
        chosen.push(Item {
            path,
            name: name.replace('\\', "_"),
            details: details.map_err(SshError::from)?,
        });
    }
    let title = match chosen.as_slice() {
        [] => return Err(ApiError::bad("Choose what to download.")),
        [only] => only.name.as_str(),
        _ if name_of(&folder).is_empty() => "Files",
        _ => name_of(&folder),
    };
    let disposition = format!(
        "attachment; filename*=UTF-8''{}",
        percent_encode(&format!("{title}.zip"))
    );
    app.db.log(
        user.id,
        "download",
        &format!("{}: {folder}", place.device.name),
    )?;

    let (sender, receiver) = mpsc::channel(4);
    tokio::spawn(async move {
        let mut zip = Zip::new(sender.clone());
        if let Err(error) = write(&app, &place, chosen, &mut zip).await {
            tracing::info!(error = error.message, "a download ended early");
            // Breaks the download off, so that nobody keeps half of it.
            let _ = sender.send(Err(io::Error::other(error.message))).await;
        }
    });
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip"),
            (header::CONTENT_DISPOSITION, &disposition),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        Body::from_stream(ReceiverStream::new(receiver)),
    )
        .into_response())
}

async fn write(app: &App, place: &Place, chosen: Vec<Item>, zip: &mut Zip) -> ApiResult<()> {
    let mut left_out = Vec::new();
    let mut waiting = chosen;
    waiting.reverse();
    while let Some(item) = waiting.pop() {
        // This can take hours, and what this person may do can change.
        place.check(app)?;
        if place.is_limited() && place.existing(&item.path).await? != item.path {
            return Err(ApiError::forbidden());
        }
        let refused = if item.details.is_dir() {
            zip.folder(&item.name, &item.details).await?;
            look_inside(place, &item, &mut waiting, &mut left_out).await
        } else if is_special(&item.details) {
            left_out.push(format!("{}: not an ordinary file", item.name));
            Ok(())
        } else {
            match open_at(place.sftp().await?, &item.path, 0).await {
                Ok(file) => {
                    zip.file(&item.name, &item.details, file).await?;
                    Ok(())
                }
                Err(error) => Err(error),
            }
        };
        if let Err(error) = refused {
            // One locked file shouldn't stop all the others, but a lost
            // connection should.
            if error.status().is_none() {
                return Err(error.into());
            }
            left_out.push(format!("{}: {error}", item.name));
        }
        if waiting.len() + zip.count > MAX_ITEMS {
            return Err(SshError::TooMany.into());
        }
    }
    if !left_out.is_empty() {
        let more = left_out.len().saturating_sub(MAX_LEFT_OUT);
        left_out.truncate(MAX_LEFT_OUT);
        if more > 0 {
            left_out.push(format!("and {more} more"));
        }
        let text = left_out.join("\r\n") + "\r\n";
        zip.file(LEFT_OUT, &FileAttributes::empty(), text.as_bytes())
            .await?;
    }
    Ok(zip.finish().await?)
}

async fn look_inside(
    place: &Place,
    folder: &Item,
    waiting: &mut Vec<Item>,
    left_out: &mut Vec<String>,
) -> Result<(), SshError> {
    let mut items = place.session().read_folder(&folder.path).await?;
    // The last one is taken first.
    items.sort_by(|a, b| b.name.cmp(&a.name));
    for item in items {
        let path = join(&folder.path, &item.name);
        let name = join(&folder.name, &item.name.replace('\\', "_"));
        let is_link = item.details.is_symlink()
            || item.details.is_dir() && place.session().is_hidden_link(&path).await?;
        if is_link {
            left_out.push(format!("{name}: a link to something else"));
        } else {
            waiting.push(Item {
                path,
                name,
                details: item.details,
            });
        }
    }
    Ok(())
}

/// Sizes and places from here on need the larger fields of newer ZIP files.
const LARGE: u64 = u32::MAX as u64;
/// The most that fits in one piece of a file.
const PIECE: usize = u16::MAX as usize;
/// How many pieces are sent at once.
const PIECES: usize = 4;

/// Writes a ZIP file without making anything smaller, because most large files
/// already are, and so that it keeps up with any network.
///
/// The contents still have the form of compressed data. That says where it
/// ends, which programs need that unpack a file while it arrives.
struct Zip {
    sender: mpsc::Sender<io::Result<Bytes>>,
    position: u64,
    count: usize,
    /// The list of everything, which goes at the end.
    list: Fields,
}

/// What the ZIP file says about something in it, in both of its places.
struct Entry {
    name: String,
    folder: bool,
    modified: u32,
    executable: u32,
    /// Where it starts.
    position: u64,
    /// Whether it may be too large for the usual fields.
    large: bool,
}

/// Bytes with numbers in them.
#[derive(Default)]
struct Fields(Vec<u8>);

impl Fields {
    fn u16(mut self, value: u16) -> Self {
        self.0.extend(value.to_le_bytes());
        self
    }

    fn u32(mut self, value: u32) -> Self {
        self.0.extend(value.to_le_bytes());
        self
    }

    fn u64(mut self, value: u64) -> Self {
        self.0.extend(value.to_le_bytes());
        self
    }

    fn bytes(mut self, value: &[u8]) -> Self {
        self.0.extend(value);
        self
    }

    /// A piece of a file, as compressed data that isn't any smaller.
    fn piece(self, last: bool, data: &[u8]) -> Self {
        let length = data.len() as u16;
        self.bytes(&[u8::from(last)])
            .u16(length)
            .u16(!length)
            .bytes(data)
    }

    /// A number that says to look in the larger fields if it doesn't fit.
    fn short(self, value: u64) -> Self {
        self.u32(u32::try_from(value).unwrap_or(u32::MAX))
    }

    /// The part that is the same in both places.
    fn about(self, entry: &Entry) -> Self {
        let (day, time) = day_and_time(entry.modified);
        // The name is UTF-8, and a file's size comes after its content.
        let flags = if entry.folder {
            1 << 11
        } else {
            1 << 11 | 1 << 3
        };
        let method = if entry.folder { 0 } else { 8 };
        self.u16(45).u16(flags).u16(method).u16(time).u16(day)
    }

    /// The exact time, because the usual fields have no time zone.
    fn exact_time(self, entry: &Entry) -> Self {
        self.u16(0x5455).u16(5).bytes(&[1]).u32(entry.modified)
    }
}

impl Zip {
    fn new(sender: mpsc::Sender<io::Result<Bytes>>) -> Self {
        Self {
            sender,
            position: 0,
            count: 0,
            list: Fields::default(),
        }
    }

    async fn send(&mut self, bytes: Vec<u8>) -> Result<(), SshError> {
        self.position += bytes.len() as u64;
        let gone = |_| io::Error::other("the browser stopped it");
        Ok(self.sender.send(Ok(bytes.into())).await.map_err(gone)?)
    }

    async fn folder(&mut self, name: &str, details: &FileAttributes) -> Result<(), SshError> {
        let entry = self.start(format!("{name}/"), details, 0).await?;
        self.note(&entry, 0, 0, 0);
        Ok(())
    }

    async fn file(
        &mut self,
        name: &str,
        details: &FileAttributes,
        content: impl AsyncRead + Unpin,
    ) -> Result<(), SshError> {
        let limit = match details.size {
            None | Some(0) => UNKNOWN_SIZE,
            Some(size) => size,
        };
        let entry = self.start(name.to_owned(), details, limit).await?;
        let start = self.position;
        let mut content = content.take(limit);
        let (mut size, mut check) = (0, crc32fast::Hasher::new());
        loop {
            let mut data = vec![0; PIECE * PIECES];
            let mut count = 0;
            while count < data.len() {
                match content.read(&mut data[count..]).await? {
                    0 => break,
                    more => count += more,
                }
            }
            if count == 0 {
                break;
            }
            data.truncate(count);
            size += count as u64;
            check.update(&data);
            let mut pieces = Fields(Vec::with_capacity(count + 5 * PIECES));
            for piece in data.chunks(PIECE) {
                pieces = pieces.piece(false, piece);
            }
            self.send(pieces.0).await?;
        }
        self.send(Fields::default().piece(true, &[]).0).await?;
        let (check, length) = (check.finalize(), self.position - start);
        let after = Fields::default().u32(0x0807_4b50).u32(check);
        let after = if entry.large {
            after.u64(length).u64(size)
        } else {
            after.short(length).short(size)
        };
        self.send(after.0).await?;
        self.note(&entry, check, length, size);
        Ok(())
    }

    /// Writes what comes before the content.
    async fn start(
        &mut self,
        name: String,
        details: &FileAttributes,
        limit: u64,
    ) -> Result<Entry, SshError> {
        let entry = Entry {
            folder: name.ends_with('/'),
            name,
            modified: details.mtime.unwrap_or(0),
            executable: details.permissions.unwrap_or(0) & 0o111,
            position: self.position,
            // With room for what is added to every piece.
            large: limit > LARGE - LARGE / 1000,
        };
        let length = u16::try_from(entry.name.len())
            .map_err(|_| io::Error::other("a file is inside too many folders"))?;
        let mut extra = Fields::default().exact_time(&entry);
        let mut unknown = 0;
        if entry.large {
            extra = extra.u16(1).u16(16).u64(0).u64(0);
            unknown = u32::MAX;
        }
        let header = Fields::default()
            .u32(0x0403_4b50)
            .about(&entry)
            .u32(0)
            .u32(unknown)
            .u32(unknown)
            .u16(length)
            .u16(extra.0.len() as u16)
            .bytes(entry.name.as_bytes())
            .bytes(&extra.0);
        self.send(header.0).await?;
        Ok(entry)
    }

    /// Adds something to the list at the end.
    fn note(&mut self, entry: &Entry, check: u32, length: u64, size: u64) {
        let numbers = [size, length, entry.position];
        let large = numbers.into_iter().filter(|number| *number >= LARGE);
        let large = large.fold(Fields::default(), Fields::u64);
        let mut extra = Fields::default().exact_time(entry);
        if !large.0.is_empty() {
            extra = extra.u16(1).u16(large.0.len() as u16).bytes(&large.0);
        }
        // The rights that Unix systems give it, and how Windows marks a folder.
        let rights = if entry.folder {
            0o040_755 << 16 | 0x10
        } else {
            (0o100_644 | entry.executable) << 16
        };
        self.list = std::mem::take(&mut self.list)
            .u32(0x0201_4b50)
            .u16(3 << 8 | 45)
            .about(entry)
            .u32(check)
            .short(length)
            .short(size)
            .u16(entry.name.len() as u16)
            .u16(extra.0.len() as u16)
            .bytes(&[0; 6])
            .u32(rights)
            .short(entry.position)
            .bytes(entry.name.as_bytes())
            .bytes(&extra.0);
        self.count += 1;
    }

    async fn finish(&mut self) -> Result<(), SshError> {
        let start = self.position;
        let list = std::mem::take(&mut self.list);
        self.send(list.0).await?;
        let end = self.position;
        let (size, count) = (end - start, self.count as u64);
        let mut last = Fields::default();
        if end >= LARGE || count >= u64::from(u16::MAX) {
            last = last
                .u32(0x0606_4b50)
                .u64(44)
                .u16(3 << 8 | 45)
                .u16(45)
                .u64(0)
                .u64(count)
                .u64(count)
                .u64(size)
                .u64(start)
                .u32(0x0706_4b50)
                .u32(0)
                .u64(end)
                .u32(1);
        }
        let short_count = u16::try_from(count).unwrap_or(u16::MAX);
        let last = last
            .u32(0x0605_4b50)
            .u32(0)
            .u16(short_count)
            .u16(short_count)
            .short(size)
            .short(start)
            .u16(0);
        self.send(last.0).await
    }
}

/// The day and the time in the form that ZIP files have used since 1989.
fn day_and_time(seconds: u32) -> (u16, u16) {
    // Counts in years that begin in March, so that leap days come last.
    let days = seconds / 86_400 + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let years = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * years + years / 4 - years / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    let year = era * 400 + years + u32::from(month <= 2);
    if year < 1980 {
        return (1 << 5 | 1, 0);
    }
    let (hour, minute, second) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let date = (year - 1980) << 9 | month << 5 | day;
    let time = hour << 11 | minute << 5 | (second / 2);
    (date as u16, time as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_days() {
        let read = |seconds| {
            let (day, time) = day_and_time(seconds);
            let date = (1980 + (day >> 9), day >> 5 & 15, day & 31);
            (date, (time >> 11, time >> 5 & 63, (time & 31) * 2))
        };
        assert_eq!(read(0), ((1980, 1, 1), (0, 0, 0)));
        assert_eq!(read(951_782_400), ((2000, 2, 29), (0, 0, 0)));
        assert_eq!(read(1_798_761_599), ((2026, 12, 31), (23, 59, 58)));
    }
}
