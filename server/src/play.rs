//! Makes videos playable in a browser, converting them when needed.
//!
//! ffmpeg reads the video through this server, using an address that only
//! exists while it runs, because it can't sign in to devices itself.

use std::{
    collections::HashMap,
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    time::Duration,
};

use axum::{
    Json,
    body::{Body, Bytes},
    extract::{Path, Query, State},
    http::{HeaderMap, header},
    response::{IntoResponse, Response},
};
use futures_util::{StreamExt, future};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::AsyncReadExt,
    process::{Child, ChildStdout, Command},
    sync::{Semaphore, mpsc},
    time::timeout,
};

use crate::{
    App,
    auth::{User, new_token},
    error::{ApiError, ApiResult},
    library::{self, Media},
    sandbox,
    subtitles::{self, Line},
};

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
const QUEUE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a player may read nothing, such as while it is paused, before its
/// place goes to someone else. It starts again by itself when it goes on.
const IDLE_TIMEOUT: Duration = Duration::from_secs(180);
const CHUNK: usize = 64 * 1024;
const PROBES: usize = 4;
const MAX_PROBE: u64 = 4 * 1024 * 1024;
const TEXTS: usize = 4;
const TEXT_TIMEOUT: Duration = Duration::from_secs(90);
const MAX_TEXT: u64 = 1024 * 1024;
/// The longest part of a video to read subtitles from at once, in seconds.
const MAX_PART: f64 = 300.0;
/// Subtitles can only be found by when they start, so look for some that began
/// this many seconds earlier and are still shown.
const EARLIER: f64 = 10.0;
/// Subtitles that are text. Those on discs are pictures, which browsers can't
/// show and which nobody could read out.
const TEXT_KINDS: [&str; 7] = ["subrip", "srt", "ass", "ssa", "mov_text", "webvtt", "text"];
/// The only kinds of file ffmpeg may open. Others, such as playlists, could
/// make it fetch things from addresses that are written inside the file.
const KINDS: &str = "matroska,webm,mov,mp4,avi,mpegts,mpeg,mpegvideo,asf,flv,ogg";
/// Rules for everything that reads a video. The last one is the most memory for
/// one picture, which is plenty for 8K.
const LIMITS: [&str; 6] = [
    "-format_whitelist",
    KINDS,
    "-protocol_whitelist",
    "http,tcp",
    "-max_alloc",
    "268435456",
];

pub struct Player {
    tickets: Tickets,
    slots: Arc<Semaphore>,
    probes: Semaphore,
    texts: Semaphore,
}

type Tickets = Arc<Mutex<HashMap<String, Arc<Reading>>>>;

/// A video that ffmpeg is reading.
struct Reading {
    media: Media,
    /// How many bytes it may still read.
    left: AtomicI64,
}

fn busy() -> ApiError {
    ApiError::new(
        axum::http::StatusCode::SERVICE_UNAVAILABLE,
        "Too many videos are being converted right now. Try again soon.",
    )
}

impl Player {
    pub fn new(conversions: usize) -> Self {
        Self {
            tickets: Arc::default(),
            slots: Arc::new(Semaphore::new(conversions)),
            probes: Semaphore::new(PROBES),
            texts: Semaphore::new(TEXTS),
        }
    }

    fn ticket(&self, media: Media, most: i64) -> Ticket {
        let key = new_token();
        let reading = Arc::new(Reading {
            media,
            left: AtomicI64::new(most),
        });
        self.tickets
            .lock()
            .expect("tickets")
            .insert(key.clone(), reading);
        Ticket {
            key,
            tickets: self.tickets.clone(),
        }
    }
}

/// Lets ffmpeg read one video until this is dropped.
struct Ticket {
    key: String,
    tickets: Tickets,
}

impl Ticket {
    fn url(&self, app: &App) -> String {
        let listen = app.config.listen;
        let host = if listen.ip().is_unspecified() {
            "127.0.0.1".to_owned()
        } else if listen.is_ipv6() {
            format!("[{}]", listen.ip())
        } else {
            listen.ip().to_string()
        };
        format!("http://{host}:{}/api/play/{}", listen.port(), self.key)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.tickets.lock().expect("tickets").remove(&self.key);
    }
}

pub async fn source(
    State(app): State<App>,
    Path(key): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Response> {
    let reading = app
        .player
        .tickets
        .lock()
        .expect("tickets")
        .get(&key)
        .cloned()
        .ok_or_else(ApiError::not_found)?;
    if reading.left.load(Ordering::Relaxed) <= 0 {
        return Err(ApiError::not_found());
    }
    let response = reading.media.send_video(&app, &headers).await?;
    let (parts, body) = response.into_parts();
    let chunks = body.into_data_stream().take_while(move |chunk| {
        let count = chunk.as_ref().map_or(0, Bytes::len) as i64;
        future::ready(reading.left.fetch_sub(count, Ordering::Relaxed) > 0)
    });
    Ok(Response::from_parts(parts, Body::from_stream(chunks)))
}

async fn ffprobe(app: &App, args: &[&str], url: &str) -> ApiResult<Value> {
    let _turn = timeout(QUEUE_TIMEOUT, app.player.probes.acquire())
        .await
        .map_err(|_| busy())?;
    let mut command = sandbox::command(app, "ffprobe");
    command.args(["-v", "error", "-of", "json"]).args(LIMITS);
    let mut child = command
        .args(args)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| ApiError::internal(format!("ffprobe didn't start: {error}")))?;
    let output = child.stdout.take().expect("stdout is piped");
    let work = async {
        let mut text = Vec::new();
        output.take(MAX_PROBE).read_to_end(&mut text).await?;
        Ok::<_, std::io::Error>((child.wait().await?, text))
    };
    let (status, text) = timeout(PROBE_TIMEOUT, work)
        .await
        .map_err(|_| ApiError::bad("Reading this video took too long."))?
        .map_err(ApiError::internal)?;
    if !status.success() {
        return Err(ApiError::bad("This file couldn't be read as a video."));
    }
    serde_json::from_slice(&text).map_err(ApiError::internal)
}

/// What is in a video, so the player can decide if it needs converting.
fn summarise(probe: &Value) -> Value {
    let streams = probe["streams"].as_array().cloned().unwrap_or_default();
    let of_kind = |kind: &'static str| {
        streams
            .iter()
            .filter(move |stream| stream["codec_type"] == kind)
    };
    // Some kinds are unknown to ffmpeg as well.
    let codec = |stream: &Value| {
        stream["codec_name"]
            .as_str()
            .unwrap_or("unknown")
            .to_owned()
    };
    let video = of_kind("video")
        .find(|stream| stream["disposition"]["attached_pic"] != 1)
        .map(|stream| {
            json!({
                "codec": codec(stream),
                "profile": stream["profile"],
                "pixels": stream["pix_fmt"],
                "height": stream["height"],
            })
        });
    let audio: Vec<Value> = of_kind("audio")
        .map(|stream| {
            json!({
                "codec": codec(stream),
                "channels": stream["channels"],
                "language": stream["tags"]["language"],
                "title": stream["tags"]["title"],
            })
        })
        .collect();
    // Their place among the subtitles is what ffmpeg finds them by.
    let (texts, pictures): (Vec<_>, Vec<_>) =
        of_kind("subtitle").enumerate().partition(|(_, stream)| {
            stream["codec_name"]
                .as_str()
                .is_some_and(|codec| TEXT_KINDS.contains(&codec))
        });
    let texts: Vec<Value> = texts
        .into_iter()
        .map(|(index, stream)| {
            json!({
                "index": index,
                "language": stream["tags"]["language"],
                "title": stream["tags"]["title"],
                "default": stream["disposition"]["default"] == 1,
                "forced": stream["disposition"]["forced"] == 1,
            })
        })
        .collect();
    let seconds = |value: &Value| value.as_str().and_then(|text| text.parse::<f64>().ok());
    json!({
        "duration": seconds(&probe["format"]["duration"]),
        "format": probe["format"]["format_name"],
        "video": video,
        "audio": audio,
        "texts": texts,
        "pictures": pictures.len(),
    })
}

pub async fn info(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let media = library::find(&app, &user, id)?;
    let saved: Option<String> = app
        .db
        .with(|db| {
            db.query_row("SELECT info FROM media WHERE id = ?1", [id], |row| {
                row.get::<_, Option<String>>(0)
            })
            .optional()
        })?
        .flatten();
    if let Some(saved) = saved.and_then(|text| serde_json::from_str(&text).ok()) {
        return Ok(Json(saved));
    }
    let ticket = app.player.ticket(media, i64::MAX);
    let show = ["-show_format", "-show_streams"];
    let probe = ffprobe(&app, &show, &ticket.url(&app)).await?;
    let info = summarise(&probe);
    app.db.with(|db| {
        db.execute(
            "UPDATE media SET info = ?2 WHERE id = ?1",
            (id, info.to_string()),
        )
    })?;
    Ok(Json(info))
}

#[derive(Deserialize)]
pub struct At {
    at: f64,
}

/// Copied video can only start at certain points. Finds the last one before a
/// moment, so that the player and subtitles know exactly where it began.
pub async fn start_point(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Query(At { at }): Query<At>,
) -> ApiResult<Json<Value>> {
    let media = library::find(&app, &user, id)?;
    let at = at.max(0.0);
    let ticket = app.player.ticket(media, i64::MAX);
    let interval = format!("{at}%+#1");
    let args = [
        "-select_streams",
        "v:0",
        "-read_intervals",
        &interval,
        "-show_entries",
        "packet=pts_time",
    ];
    let probe = ffprobe(&app, &args, &ticket.url(&app)).await?;
    let start = probe["packets"][0]["pts_time"]
        .as_str()
        .and_then(|text| text.parse::<f64>().ok())
        .filter(|start| *start <= at)
        .unwrap_or(0.0);
    Ok(Json(json!({ "start": start.max(0.0) })))
}

#[derive(Deserialize)]
pub struct Convert {
    #[serde(default)]
    pub start: f64,
    /// Keeps the picture as it is and only converts the sound, which is much
    /// less work.
    #[serde(default)]
    copy: bool,
    #[serde(default)]
    audio: usize,
    /// "hevc" needs a label that Apple's players look for.
    #[serde(default)]
    codec: String,
}

pub async fn convert(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Query(form): Query<Convert>,
) -> ApiResult<Response> {
    let media = library::find(&app, &user, id)?;
    // Skipping around starts a new conversion before the old one has stopped,
    // so wait a moment for a free place.
    let slot = timeout(QUEUE_TIMEOUT, app.player.slots.clone().acquire_owned())
        .await
        .map_err(|_| busy())?
        .map_err(ApiError::internal)?;
    let ticket = app.player.ticket(media, i64::MAX);
    let mut command = conversion(&app, &form, &ticket);
    command.arg("pipe:1");
    let body = pass_on(command, (ticket, slot))?;
    Ok((
        [
            (header::CONTENT_TYPE, "video/mp4"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response())
}

/// What makes a video that can be played while it is still being made.
fn conversion(app: &App, form: &Convert, ticket: &Ticket) -> Command {
    let mut command = sandbox::command(app, "ffmpeg");
    command.args(["-nostdin", "-v", "error"]).args(LIMITS);
    // A little after the start point, so that ffmpeg doesn't pick the one
    // before it. The result is moved back to begin at zero below.
    let start = if form.copy && form.start > 0.0 {
        form.start + 0.15
    } else {
        form.start.max(0.0)
    };
    command.args(["-ss", &format!("{start:.3}"), "-i", &ticket.url(app)]);
    command.args(["-map", "0:v:0", "-map", &format!("0:a:{}?", form.audio)]);
    if form.copy {
        command.args(["-c:v", "copy"]);
        if form.codec == "hevc" {
            command.args(["-tag:v", "hvc1"]);
        }
    } else {
        command.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "22"]);
        command.args(["-maxrate", "10M", "-bufsize", "20M", "-pix_fmt", "yuv420p"]);
        command.args(["-vf", "scale=-2:'min(1080,ih)'"]);
        command.args(["-force_key_frames", "expr:gte(t,n_forced*2)"]);
    }
    command.args(["-c:a", "aac", "-ac", "2", "-b:a", "192k"]);
    command.args(["-avoid_negative_ts", "make_zero", "-f", "mp4"]);
    command.args(["-movflags", "frag_keyframe+empty_moov+default_base_moof"]);
    command
}

/// What a player that gets a film in pieces needs, besides the pieces.
pub struct Making {
    pub child: Child,
    pub output: ChildStdout,
    /// Has to be kept until it ends.
    pub held: Box<dyn Send>,
}

/// Starts a conversion for [`crate::pieces`].
pub async fn make(app: &App, media: Media, form: &Convert) -> ApiResult<Making> {
    let slot = timeout(QUEUE_TIMEOUT, app.player.slots.clone().acquire_owned())
        .await
        .map_err(|_| busy())?
        .map_err(ApiError::internal)?;
    let ticket = app.player.ticket(media, i64::MAX);
    let mut child = conversion(app, form, &ticket)
        // Nothing in it may be longer than this.
        .args(["-frag_duration", "6000000", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| ApiError::internal(format!("ffmpeg didn't start: {error}")))?;
    let output = child.stdout.take().expect("stdout is piped");
    Ok(Making {
        child,
        output,
        held: Box::new((ticket, slot)),
    })
}

#[derive(Deserialize)]
pub struct Part {
    from: f64,
    seconds: f64,
}

/// What is said in a part of a video, from subtitles that are inside the file.
///
/// They are spread over the whole file, and finding them all would mean reading
/// all of it, so the player asks for a few minutes at a time.
pub async fn texts(
    State(app): State<App>,
    user: User,
    Path((id, index)): Path<(i64, usize)>,
    Query(part): Query<Part>,
) -> ApiResult<Json<Value>> {
    let media = library::find(&app, &user, id)?;
    let from = part.from.max(0.0);
    let until = from + part.seconds.clamp(1.0, MAX_PART);
    let start = (from - EARLIER).max(0.0);
    let most = most_to_read(&app, id, until - start)?;
    let _turn = timeout(QUEUE_TIMEOUT, app.player.texts.acquire())
        .await
        .map_err(|_| busy())?;
    let ticket = app.player.ticket(media, most);

    let mut command = sandbox::command(&app, "ffmpeg");
    command.args(["-nostdin", "-v", "error"]).args(LIMITS);
    // So that the times are those of the whole film.
    command.args(["-copyts", "-start_at_zero"]);
    command.args(["-ss", &format!("{start:.3}"), "-i", &ticket.url(&app)]);
    command.args(["-map", &format!("0:s:{index}")]);
    command.args(["-to", &format!("{until:.3}"), "-f", "webvtt", "pipe:1"]);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| ApiError::internal(format!("ffmpeg didn't start: {error}")))?;
    let output = child.stdout.take().expect("stdout is piped");
    let work = async {
        let mut text = Vec::new();
        output.take(MAX_TEXT).read_to_end(&mut text).await?;
        Ok::<_, std::io::Error>((child.wait().await?, text))
    };
    let (status, text) = timeout(TEXT_TIMEOUT, work)
        .await
        .map_err(|_| ApiError::bad("Reading the subtitles took too long."))?
        .map_err(ApiError::internal)?;
    // It is stopped on purpose where there is nothing for a long time.
    if !status.success() && text.is_empty() {
        return Err(ApiError::bad(
            "The subtitles in this file couldn't be read.",
        ));
    }
    let lines: Vec<Value> = subtitles::read(&String::from_utf8_lossy(&text))
        .into_iter()
        .filter(|line| line.end as f64 > from * 1000.0 && !is_drawing(&line.text))
        .map(|Line { start, end, text }| json!([start, end, text]))
        .collect();
    Ok(Json(json!({ "until": until, "lines": lines })))
}

/// How much of a file ffmpeg may read to find what is said in some seconds of
/// it. It only knows that there is nothing more when it finds something later,
/// so it would go on until the end of a film where nobody speaks any more.
fn most_to_read(app: &App, id: i64, seconds: f64) -> ApiResult<i64> {
    /// What it reads to find out what is in the file.
    const TO_OPEN: f64 = 64e6;
    /// Some parts of a film need more than others.
    const MORE: f64 = 3.0;
    const UNKNOWN: f64 = 1e9;
    let (size, length): (f64, Option<f64>) = app.db.with(|db| {
        db.query_row(
            "SELECT CAST(size AS REAL), CAST(json_extract(info, '$.duration') AS REAL)
             FROM media WHERE id = ?1",
            [id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    })?;
    let part = match length {
        Some(length) if length > 0.0 => size / length * seconds * MORE,
        _ => UNKNOWN,
    };
    Ok((TO_OPEN + part) as i64)
}

/// Some subtitles also draw shapes, which are left as "m 0 0 l 100 0 ...".
fn is_drawing(text: &str) -> bool {
    text.strip_prefix("m ").is_some_and(|rest| {
        let is_step = |word: &str| matches!(word, "m" | "n" | "l" | "b" | "s" | "p" | "c");
        let mut words = rest.split_whitespace().peekable();
        words.peek().is_some() && words.all(|word| is_step(word) || word.parse::<f64>().is_ok())
    })
}

/// Starts ffmpeg and sends on what it makes, until it is done, or the player
/// goes away or reads nothing for too long. Holds on to `held` until then.
fn pass_on(mut command: Command, held: impl Send + 'static) -> ApiResult<Body> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| ApiError::internal(format!("ffmpeg didn't start: {error}")))?;
    let mut output = child.stdout.take().expect("stdout is piped");
    let (sender, receiver) = mpsc::channel(4);
    let done = Arc::new(AtomicBool::new(false));
    let is_done = done.clone();
    tokio::spawn(async move {
        let _held = (child, held);
        loop {
            let mut chunk = vec![0; CHUNK];
            let count = tokio::select! {
                count = output.read(&mut chunk) => count,
                () = sender.closed() => return,
            };
            match count {
                Ok(0) => return is_done.store(true, Ordering::Release),
                Ok(count) => chunk.truncate(count),
                Err(_) => return,
            }
            let sent = sender.send_timeout(Bytes::from(chunk), IDLE_TIMEOUT).await;
            if sent.is_err() {
                return;
            }
        }
    });
    // Without the error, the player would take the end of this for the end of
    // the film.
    let chunks = futures_util::stream::try_unfold(receiver, move |mut receiver| {
        let done = done.clone();
        async move {
            match receiver.recv().await {
                Some(chunk) => Ok(Some((chunk, receiver))),
                None if done.load(Ordering::Acquire) => Ok(None),
                None => Err(std::io::Error::other("the conversion was stopped")),
            }
        }
    });
    Ok(Body::from_stream(chunks))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summary_skips_cover_pictures() {
        let probe = json!({
            "format": { "duration": "5400.5", "format_name": "matroska,webm" },
            "streams": [
                { "codec_type": "video", "codec_name": "mjpeg", "disposition": { "attached_pic": 1 } },
                { "codec_type": "video", "codec_name": "hevc", "height": 2160 },
                { "codec_type": "audio", "codec_name": "ac3", "tags": { "language": "tam" } },
                { "codec_type": "subtitle", "codec_name": "hdmv_pgs_subtitle" },
                { "codec_type": "subtitle", "codec_name": "subrip", "disposition": { "forced": 1 } }
            ]
        });
        let info = summarise(&probe);
        assert_eq!(info["duration"], 5400.5);
        assert_eq!(info["video"]["codec"], "hevc");
        assert_eq!(info["audio"].as_array().unwrap().len(), 1);
        assert_eq!(info["audio"][0]["language"], "tam");
        assert_eq!(info["pictures"], 1);
        assert_eq!(info["texts"].as_array().unwrap().len(), 1);
        assert_eq!(info["texts"][0]["index"], 1);
        assert_eq!(info["texts"][0]["forced"], true);
    }

    #[test]
    fn unknown_kinds_have_a_name_too() {
        let probe = json!({ "streams": [{ "codec_type": "video" }, { "codec_type": "audio" }] });
        let info = summarise(&probe);
        assert_eq!(info["video"]["codec"], "unknown");
        assert_eq!(info["audio"][0]["codec"], "unknown");
    }

    #[test]
    fn knows_drawings_from_words() {
        assert!(is_drawing("m 0 0 l 100 0 100 50.5 0 50"));
        assert!(!is_drawing("m 0 0 is where we start"));
        assert!(!is_drawing("Mind the step"));
        assert!(!is_drawing("m "));
    }
}
