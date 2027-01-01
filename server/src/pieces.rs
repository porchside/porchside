//! Films for Apple's players, which want a list of short pieces instead of one
//! long stream. This is known as HLS.
//!
//! ffmpeg makes the same stream as for browsers. It is cut up here, and only a
//! little of it is kept in memory, so nothing has to be written to a disk.

use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use axum::{
    Json,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};
use tokio::{io::AsyncReadExt, sync::Notify, time::timeout};

use crate::{
    App,
    auth::{User, find_user, new_token},
    error::{ApiError, ApiResult},
    library,
    play::{self, Convert, Making},
};

/// The longest piece, in seconds. Players must know that before they start.
const LONGEST: u32 = 7;
/// Pieces are put together until they would get longer than this.
const LONG_ENOUGH: f64 = 6.5;
/// How much is there before a player gets the first list, so that it doesn't
/// run out before it asks for the next one.
const FIRST: f64 = 11.0;
const FIRST_TIMEOUT: Duration = Duration::from_secs(40);
const PIECE_TIMEOUT: Duration = Duration::from_secs(20);
/// What is made before someone watches it, and what is kept after that.
const AHEAD_SECONDS: f64 = 90.0;
const AHEAD_BYTES: usize = 64 * 1024 * 1024;
const BEHIND_BYTES: usize = 32 * 1024 * 1024;
/// The largest part of a film that can be right. Six seconds of the best
/// pictures there are need less.
const MAX_BOX: usize = 256 * 1024 * 1024;
/// How long a player may ask for nothing, such as while it is paused.
const IDLE: Duration = Duration::from_secs(180);
/// How many one person can watch at once. All of them take memory, also when
/// nothing is made any more.
const MOST_PER_PERSON: usize = 3;

/// Everything that is being watched in pieces, by a key that only its player
/// knows. That is enough to get the pieces, because a TV that someone sends the
/// film to asks for them itself, and isn't signed in.
#[derive(Default)]
pub struct Showings(Mutex<HashMap<String, Arc<Showing>>>);

struct Showing {
    user: i64,
    media: i64,
    /// To see if this person still may watch it.
    headers: HeaderMap,
    state: Mutex<Pieces>,
    changed: Notify,
    /// Seconds since `began` at which something was asked for.
    asked: AtomicU64,
    began: Instant,
}

#[derive(Default)]
struct Pieces {
    start: Bytes,
    /// Those that are kept. The first one has the number `first`.
    kept: VecDeque<Piece>,
    first: usize,
    /// How long each one is, from the beginning on.
    lengths: Vec<f64>,
    /// The one that was asked for last.
    wanted: usize,
    end: Option<End>,
}

struct Piece {
    bytes: Bytes,
    seconds: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum End {
    Complete,
    Failed,
}

impl Showings {
    /// Ends the oldest one of someone who watches too many.
    fn add(&self, key: String, showing: Arc<Showing>) {
        let mut all = self.0.lock().expect("showings");
        let own = all.iter().filter(|(_, one)| one.user == showing.user);
        if own.clone().count() >= MOST_PER_PERSON {
            let oldest = own.min_by_key(|(_, one)| one.began);
            if let Some(key) = oldest.map(|(key, _)| key.clone()) {
                all.remove(&key).inspect(|showing| showing.end());
            }
        }
        all.insert(key, showing);
    }
}

impl Pieces {
    /// Whether there is enough for now.
    fn is_enough(&self) -> bool {
        let ahead = self.wanted.saturating_sub(self.first);
        let ahead = || self.kept.iter().skip(ahead);
        ahead().map(|piece| piece.seconds).sum::<f64>() > AHEAD_SECONDS
            || ahead().map(|piece| piece.bytes.len()).sum::<usize>() > AHEAD_BYTES
    }

    fn add(&mut self, piece: Piece) {
        self.lengths.push(piece.seconds);
        self.kept.push_back(piece);
        self.forget();
    }

    /// Forgets what was watched long ago.
    fn forget(&mut self) {
        let behind = self.wanted.saturating_sub(self.first);
        let mut size: usize = self
            .kept
            .iter()
            .take(behind)
            .map(|piece| piece.bytes.len())
            .sum();
        while size > BEHIND_BYTES
            && let Some(piece) = self.kept.pop_front()
        {
            size -= piece.bytes.len();
            self.first += 1;
        }
    }

    fn list(&self) -> String {
        let mut list = format!(
            "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:{LONGEST}\n\
             #EXT-X-PLAYLIST-TYPE:EVENT\n#EXT-X-START:TIME-OFFSET=0,PRECISE=YES\n\
             #EXT-X-MAP:URI=\"start.mp4\"\n"
        );
        for (number, seconds) in self.lengths.iter().enumerate() {
            list += &format!("#EXTINF:{seconds:.3},\n{number}.m4s\n");
        }
        if self.end == Some(End::Complete) {
            list += "#EXT-X-ENDLIST\n";
        }
        list
    }
}

/// Counts down when nobody watches any more.
struct Listed {
    app: App,
    key: String,
}

impl Drop for Listed {
    fn drop(&mut self) {
        let mut all = self.app.showings.0.lock().expect("showings");
        all.remove(&self.key);
    }
}

/// Starts to make a film from some moment on, and returns where its list is.
pub async fn begin(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    headers: HeaderMap,
    Json(form): Json<Convert>,
) -> ApiResult<Json<Value>> {
    let media = library::find(&app, &user, id)?;
    let making = play::make(&app, media, &form).await?;
    let showing = Arc::new(Showing {
        user: user.id,
        media: id,
        headers,
        state: Mutex::default(),
        changed: Notify::new(),
        asked: AtomicU64::new(0),
        began: Instant::now(),
    });
    let key = new_token();
    app.showings.add(key.clone(), showing.clone());
    let listed = Listed {
        app: app.clone(),
        key: key.clone(),
    };
    tokio::spawn(async move {
        let complete = tokio::select! {
            complete = cut(making, &showing) => complete,
            () = showing.until_idle() => return,
        };
        showing.state.lock().expect("pieces").end = Some(match complete {
            Ok(()) => End::Complete,
            Err(error) => {
                tracing::warn!(%error, "a film couldn't be made to the end");
                End::Failed
            }
        });
        showing.changed.notify_waiters();
        // Until someone has watched the rest.
        showing.until_idle().await;
        drop(listed);
    });
    Ok(Json(
        json!({ "key": key, "list": format!("/api/pieces/{key}/list.m3u8") }),
    ))
}

/// Players say when they are done, so that the next film can begin at once.
pub async fn end(State(app): State<App>, Path(key): Path<String>) -> StatusCode {
    let found = app.showings.0.lock().expect("showings").remove(&key);
    if let Some(showing) = found {
        showing.end();
    }
    StatusCode::NO_CONTENT
}

pub async fn send(
    State(app): State<App>,
    Path((key, name)): Path<(String, String)>,
) -> ApiResult<Response> {
    let found = app.showings.0.lock().expect("showings").get(&key).cloned();
    let showing = found.ok_or_else(ApiError::not_found)?;
    // Losing access also ends what someone is watching.
    let user = find_user(&app, &showing.headers)?.ok_or_else(ApiError::sign_in)?;
    library::find(&app, &user, showing.media)?;
    showing.is_wanted();
    if name == "list.m3u8" {
        return showing.send_list().await;
    }
    if name == "start.mp4" {
        let start = showing.state.lock().expect("pieces").start.clone();
        return Ok(answer("video/mp4", start));
    }
    let number = name.strip_suffix(".m4s").and_then(|name| name.parse().ok());
    let piece = showing
        .piece(number.ok_or_else(ApiError::not_found)?)
        .await?;
    Ok(answer("video/iso.segment", piece))
}

fn answer(kind: &'static str, body: Bytes) -> Response {
    let headers = [
        (header::CONTENT_TYPE, kind),
        (header::CACHE_CONTROL, "no-store"),
    ];
    (headers, body).into_response()
}

impl Showing {
    fn end(&self) {
        self.asked.store(u64::MAX, Ordering::Relaxed);
        // Nobody has to wait for the rest any more.
        let mut state = self.state.lock().expect("pieces");
        state.end.get_or_insert(End::Failed);
        drop(state);
        self.changed.notify_waiters();
    }

    fn is_wanted(&self) {
        let now = self.began.elapsed().as_secs();
        self.asked.fetch_max(now, Ordering::Relaxed);
    }

    async fn until_idle(&self) {
        loop {
            let changed = self.changed.notified();
            let asked = self.asked.load(Ordering::Relaxed);
            if asked == u64::MAX || self.began.elapsed().as_secs() > asked + IDLE.as_secs() {
                return;
            }
            let _ = timeout(Duration::from_secs(5), changed).await;
        }
    }

    /// Waits for something to be true, and returns it.
    async fn wait<T>(
        &self,
        time: Duration,
        mut look: impl FnMut(&mut Pieces) -> Option<T>,
    ) -> Option<T> {
        timeout(time, async {
            loop {
                // Before looking, so that nothing that happens in between is missed.
                let mut changed = std::pin::pin!(self.changed.notified());
                changed.as_mut().enable();
                if let Some(found) = look(&mut self.state.lock().expect("pieces")) {
                    return found;
                }
                changed.await;
            }
        })
        .await
        .ok()
    }

    async fn send_list(&self) -> ApiResult<Response> {
        let list = self.wait(FIRST_TIMEOUT, |pieces| {
            let ready = pieces.lengths.iter().sum::<f64>() >= FIRST || pieces.end.is_some();
            ready.then(|| (!pieces.lengths.is_empty()).then(|| pieces.list()))
        });
        let list = list.await.flatten().ok_or_else(|| {
            ApiError::new(StatusCode::BAD_GATEWAY, "This video can't be converted.")
        })?;
        Ok(answer("application/vnd.apple.mpegurl", list.into()))
    }

    async fn piece(&self, number: usize) -> ApiResult<Bytes> {
        let piece = self.wait(PIECE_TIMEOUT, |pieces| {
            pieces.wanted = pieces.wanted.max(number.min(pieces.lengths.len()));
            let Some(place) = number.checked_sub(pieces.first) else {
                return Some(None);
            };
            let piece = pieces.kept.get(place).map(|piece| piece.bytes.clone());
            (piece.is_some() || pieces.end.is_some()).then_some(piece)
        });
        let piece = piece.await.flatten().ok_or_else(ApiError::not_found)?;
        // There may be room for more now.
        self.changed.notify_waiters();
        Ok(piece)
    }
}

/// Reads what ffmpeg makes and cuts it into pieces, but never far ahead.
async fn cut(mut making: Making, showing: &Showing) -> anyhow::Result<()> {
    let output = &mut making.output;
    let mut film = Film::default();
    let mut start = Vec::new();
    let mut piece = Vec::new();
    let mut seconds = 0.0;
    let finish = |bytes: Vec<u8>, seconds: f64| {
        let bytes = bytes.into();
        let mut state = showing.state.lock().expect("pieces");
        state.add(Piece { bytes, seconds });
        drop(state);
        showing.changed.notify_waiters();
    };
    while let Some((kind, bytes)) = next_box(output).await? {
        let size = start.len() + piece.len() + bytes.len();
        anyhow::ensure!(size <= MAX_BOX, "a piece doesn't end");
        match &kind {
            b"ftyp" => start.extend(bytes),
            b"moov" => {
                film = Film::read(&bytes)?;
                start.extend(bytes);
                showing.state.lock().expect("pieces").start = std::mem::take(&mut start).into();
            }
            b"moof" => {
                let length = film.length(&bytes)?;
                if !piece.is_empty() && seconds + length > LONG_ENOUGH {
                    finish(std::mem::take(&mut piece), seconds);
                    seconds = 0.0;
                    while showing.state.lock().expect("pieces").is_enough() {
                        let changed = showing.changed.notified();
                        let _ = timeout(Duration::from_secs(1), changed).await;
                    }
                }
                seconds += length;
                piece.extend(bytes);
            }
            b"mdat" => piece.extend(bytes),
            // Such as a list of everything at the end.
            _ => {}
        }
    }
    if !piece.is_empty() {
        finish(piece, seconds);
    }
    let status = making.child.wait().await?;
    anyhow::ensure!(status.success(), "ffmpeg stopped with {status}");
    drop(making.held);
    Ok(())
}

/// The next part of an MP4 file, with its header.
async fn next_box(
    from: &mut (impl AsyncReadExt + Unpin),
) -> anyhow::Result<Option<([u8; 4], Vec<u8>)>> {
    let mut head = [0; 8];
    if from.read(&mut head[..1]).await? == 0 {
        return Ok(None);
    }
    from.read_exact(&mut head[1..]).await?;
    let [size, kind] =
        [&head[..4], &head[4..]].map(|part| <[u8; 4]>::try_from(part).expect("four"));
    let mut bytes = head.to_vec();
    let mut size = u64::from(u32::from_be_bytes(size));
    if size == 1 {
        size = from.read_u64().await?;
        bytes.extend(size.to_be_bytes());
    }
    let rest = usize::try_from(size)?.checked_sub(bytes.len());
    let rest = rest.filter(|rest| *rest <= MAX_BOX);
    let rest = rest.ok_or_else(|| anyhow::anyhow!("a part has an impossible size"))?;
    let before = bytes.len();
    bytes.resize(before + rest, 0);
    from.read_exact(&mut bytes[before..]).await?;
    Ok(Some((kind, bytes)))
}

/// What has to be known about the picture to tell how long a part of it is.
#[derive(Debug, Default, PartialEq)]
struct Film {
    track: u32,
    /// How many steps a second has.
    steps: u32,
    /// How long a picture is shown, if nothing else is said.
    usual: u32,
}

/// The parts inside of a part.
fn inside(bytes: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        let size = number(rest, 0)? as usize;
        let kind = rest.get(4..8)?;
        let content = rest.get(8..size)?;
        rest = &rest[size..];
        Some((kind, content))
    })
}

fn find<'a>(bytes: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(bytes, |bytes, wanted| {
        let mut parts = inside(bytes);
        parts
            .find(|(kind, _)| kind == wanted)
            .map(|(_, content)| content)
    })
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let four = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(four.try_into().ok()?))
}

impl Film {
    fn read(moov: &[u8]) -> anyhow::Result<Self> {
        let read = || {
            let content = moov.get(8..)?;
            let (_, picture) = inside(content).find(|(kind, content)| {
                let handler = find(content, &[b"mdia", b"hdlr"]);
                kind == b"trak" && handler.and_then(|handler| handler.get(8..12)) == Some(b"vide")
            })?;
            // Newer versions have longer times before what is needed here.
            let head = find(picture, &[b"tkhd"])?;
            let track = number(head, if *head.first()? == 1 { 20 } else { 12 })?;
            let head = find(picture, &[b"mdia", b"mdhd"])?;
            let steps = number(head, if *head.first()? == 1 { 20 } else { 12 })?;
            let usual = inside(find(content, &[b"mvex"])?)
                .filter(|(kind, _)| kind == b"trex")
                .find(|(_, content)| number(content, 4) == Some(track))
                .and_then(|(_, content)| number(content, 12))?;
            Some(Self {
                track,
                steps,
                usual,
            })
        };
        read()
            .filter(|film| film.steps > 0)
            .ok_or_else(|| anyhow::anyhow!("the start of a film couldn't be read"))
    }

    /// How many seconds of the film are in a part.
    fn length(&self, moof: &[u8]) -> anyhow::Result<f64> {
        let steps = || {
            let mut steps = 0;
            for (_, part) in inside(moof.get(8..)?).filter(|(kind, _)| kind == b"traf") {
                let head = find(part, &[b"tfhd"])?;
                if number(head, 4)? != self.track {
                    continue;
                }
                let flags = number(head, 0)?;
                let skipped = [(0x1, 8), (0x2, 4)]
                    .iter()
                    .filter(|(flag, _)| flags & flag != 0);
                let at = 8 + skipped.map(|(_, size)| size).sum::<usize>();
                let usual = if flags & 0x8 == 0 {
                    self.usual
                } else {
                    number(head, at)?
                };
                for (_, run) in inside(part).filter(|(kind, _)| kind == b"trun") {
                    steps += in_run(run, usual)?;
                }
            }
            Some(steps)
        };
        let steps = steps().ok_or_else(|| anyhow::anyhow!("a part of a film couldn't be read"))?;
        Ok(steps as f64 / f64::from(self.steps))
    }
}

/// How long all pictures in a row are shown together.
fn in_run(run: &[u8], usual: u32) -> Option<u64> {
    let (flags, count) = (number(run, 0)?, number(run, 4)?);
    if flags & 0x100 == 0 {
        return Some(u64::from(count) * u64::from(usual));
    }
    let size = |flags: u32| 4 * flags.count_ones() as usize;
    let first = 8 + size(flags & 0x5);
    let each = size(flags & 0xf00);
    (0..count as usize)
        .map(|index| number(run, first + index * each).map(u64::from))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(kind: &[u8; 4], content: &[&[u8]]) -> Vec<u8> {
        let content = content.concat();
        let size = (content.len() as u32 + 8).to_be_bytes();
        [&size[..], kind, &content].concat()
    }

    fn numbers(numbers: &[u32]) -> Vec<u8> {
        numbers
            .iter()
            .flat_map(|number| number.to_be_bytes())
            .collect()
    }

    fn start() -> Vec<u8> {
        let track = |id: u32, steps: u32, kind: &[u8; 4]| {
            let handler = [&numbers(&[0, 0])[..], kind].concat();
            let details = [
                part(b"mdhd", &[&numbers(&[0, 0, 0, steps])]),
                part(b"hdlr", &[&handler]),
            ];
            let head = part(b"tkhd", &[&numbers(&[7, 0, 0, id])]);
            part(b"trak", &[&head, &part(b"mdia", &[&details.concat()])])
        };
        let usual = [
            part(b"trex", &[&numbers(&[0, 1, 1, 1024, 0, 0])]),
            part(b"trex", &[&numbers(&[0, 2, 1, 512, 0, 0])]),
        ];
        part(
            b"moov",
            &[
                &track(1, 48000, b"soun"),
                &track(2, 12800, b"vide"),
                &part(b"mvex", &[&usual.concat()]),
            ],
        )
    }

    #[test]
    fn knows_how_long_a_part_is() {
        let film = Film::read(&start()).unwrap();
        assert_eq!(
            film,
            Film {
                track: 2,
                steps: 12800,
                usual: 512
            }
        );

        // 25 pictures that take as long as usual, and other sound.
        let sound = [
            part(b"tfhd", &[&numbers(&[0x20000, 1])]),
            part(b"trun", &[&numbers(&[0x1, 500, 0])]),
        ];
        let picture = [
            part(b"tfhd", &[&numbers(&[0x20000, 2])]),
            part(b"trun", &[&numbers(&[0x1, 25, 0])]),
        ];
        let both = [
            part(b"traf", &[&sound.concat()]),
            part(b"traf", &[&picture.concat()]),
        ];
        assert_eq!(film.length(&part(b"moof", &[&both.concat()])).unwrap(), 1.0);

        // Two that say it themselves, each with its size as well.
        let picture = [
            part(b"tfhd", &[&numbers(&[0x20008, 2, 100])]),
            part(b"trun", &[&numbers(&[0x305, 2, 0, 0, 6400, 9, 12800, 9])]),
            part(b"trun", &[&numbers(&[0, 64])]),
        ];
        let one = part(b"moof", &[&part(b"traf", &[&picture.concat()])]);
        assert_eq!(film.length(&one).unwrap(), 2.0);

        for end in 8..one.len() {
            let _ = film.length(&one[..end]);
        }
        assert!(Film::read(&part(b"moov", &[])).is_err());
    }

    #[tokio::test]
    async fn finds_the_parts_of_a_file() {
        let file = [part(b"ftyp", &[b"iso6"]), part(b"mdat", &[])].concat();
        let mut from = &file[..];
        let (kind, bytes) = next_box(&mut from).await.unwrap().unwrap();
        assert_eq!((&kind, bytes.len()), (b"ftyp", 12));
        assert_eq!(next_box(&mut from).await.unwrap().unwrap().0, *b"mdat");
        assert!(next_box(&mut from).await.unwrap().is_none());
        assert!(next_box(&mut &file[..10]).await.is_err());
        assert!(next_box(&mut &b"\0\0\0\x04mdat"[..]).await.is_err());
        assert!(next_box(&mut &b"\xff\xff\xff\xffmdat"[..]).await.is_err());
    }

    fn showing(user: i64) -> Arc<Showing> {
        Arc::new(Showing {
            user,
            media: 1,
            headers: HeaderMap::new(),
            state: Mutex::default(),
            changed: Notify::new(),
            asked: AtomicU64::new(0),
            began: Instant::now(),
        })
    }

    #[tokio::test]
    async fn nobody_waits_for_a_film_that_was_closed() {
        let showing = showing(1);
        let both = async { tokio::join!(showing.send_list(), async { showing.end() }) };
        let (list, ()) = timeout(Duration::from_secs(5), both).await.unwrap();
        assert!(list.is_err());
    }

    #[test]
    fn one_person_cant_fill_the_memory() {
        let showings = Showings::default();
        let begin = |user: i64, key: &str| {
            let showing = showing(user);
            showings.add(key.to_owned(), showing.clone());
            showing
        };
        let ended = |one: &Showing| one.asked.load(Ordering::Relaxed) == u64::MAX;
        let first = begin(1, "a");
        let other = begin(2, "b");
        let rest = ["c", "d", "e"].map(|key| begin(1, key));
        assert!(ended(&first));
        assert!(!ended(&other));
        assert!(!rest.iter().any(|one| ended(one)));
        assert_eq!(showings.0.lock().unwrap().len(), 4);
    }

    #[test]
    fn keeps_only_what_is_near() {
        let mut pieces = Pieces::default();
        let add = |pieces: &mut Pieces| {
            let bytes = vec![0; 10 * 1024 * 1024].into();
            pieces.add(Piece {
                bytes,
                seconds: 6.0,
            });
        };
        for _ in 0..6 {
            assert!(!pieces.is_enough());
            add(&mut pieces);
        }
        add(&mut pieces);
        assert!(pieces.is_enough(), "a lot of it is there");
        pieces.wanted = 6;
        pieces.forget();
        assert_eq!((pieces.first, pieces.kept.len()), (3, 4));
        assert!(!pieces.is_enough());
        assert_eq!(pieces.lengths.len(), 7, "the list still has all");

        let list = pieces.list();
        assert!(list.contains("#EXTINF:6.000,\n6.m4s\n"), "{list}");
        assert!(!list.contains("ENDLIST"));
        pieces.end = Some(End::Complete);
        assert!(pieces.list().ends_with("#EXT-X-ENDLIST\n"));
    }
}
