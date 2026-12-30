//! Makes videos playable in a browser, converting them when needed.
//!
//! ffmpeg reads the video through this server, using an address that only
//! exists while it runs, because it can't sign in to devices itself.

use std::{
    collections::HashMap,
    process::Stdio,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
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
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::AsyncReadExt,
    process::Command,
    sync::{Semaphore, mpsc},
    time::timeout,
};

use crate::{
    App,
    auth::{User, new_token},
    error::{ApiError, ApiResult},
    library::{self, Media},
    sandbox,
};

const PROBE_TIMEOUT: Duration = Duration::from_secs(60);
const QUEUE_TIMEOUT: Duration = Duration::from_secs(10);
/// How long a player may read nothing, such as while it is paused, before its
/// place goes to someone else. It starts again by itself when it goes on.
const IDLE_TIMEOUT: Duration = Duration::from_secs(180);
const CHUNK: usize = 64 * 1024;
const PROBES: usize = 4;
const MAX_PROBE: u64 = 4 * 1024 * 1024;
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
    tickets: Arc<Mutex<HashMap<String, Arc<Media>>>>,
    slots: Arc<Semaphore>,
    probes: Semaphore,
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
        }
    }

    fn ticket(&self, media: Media) -> Ticket {
        let key = new_token();
        self.tickets
            .lock()
            .expect("tickets")
            .insert(key.clone(), Arc::new(media));
        Ticket {
            key,
            tickets: self.tickets.clone(),
        }
    }
}

/// Lets ffmpeg read one video until this is dropped.
struct Ticket {
    key: String,
    tickets: Arc<Mutex<HashMap<String, Arc<Media>>>>,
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
    let media = app
        .player
        .tickets
        .lock()
        .expect("tickets")
        .get(&key)
        .cloned()
        .ok_or_else(ApiError::not_found)?;
    media.send_video(&app, &headers).await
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
    let video = of_kind("video")
        .find(|stream| stream["disposition"]["attached_pic"] != 1)
        .map(|stream| {
            json!({
                "codec": stream["codec_name"],
                "profile": stream["profile"],
                "pixels": stream["pix_fmt"],
                "height": stream["height"],
            })
        });
    let audio: Vec<Value> = of_kind("audio")
        .map(|stream| {
            json!({
                "codec": stream["codec_name"],
                "channels": stream["channels"],
                "language": stream["tags"]["language"],
                "title": stream["tags"]["title"],
            })
        })
        .collect();
    let seconds = |value: &Value| value.as_str().and_then(|text| text.parse::<f64>().ok());
    json!({
        "duration": seconds(&probe["format"]["duration"]),
        "format": probe["format"]["format_name"],
        "video": video,
        "audio": audio,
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
    let ticket = app.player.ticket(media);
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
    let ticket = app.player.ticket(media);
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
    start: f64,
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
    let ticket = app.player.ticket(media);

    let mut command = sandbox::command(&app, "ffmpeg");
    command.args(["-nostdin", "-v", "error"]).args(LIMITS);
    // A little after the start point, so that ffmpeg doesn't pick the one
    // before it. The result is moved back to begin at zero below.
    let start = if form.copy && form.start > 0.0 {
        form.start + 0.15
    } else {
        form.start.max(0.0)
    };
    command.args(["-ss", &format!("{start:.3}"), "-i", &ticket.url(&app)]);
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
                { "codec_type": "subtitle", "codec_name": "subrip" }
            ]
        });
        let info = summarise(&probe);
        assert_eq!(info["duration"], 5400.5);
        assert_eq!(info["video"]["codec"], "hevc");
        assert_eq!(info["audio"].as_array().unwrap().len(), 1);
        assert_eq!(info["audio"][0]["language"], "tam");
    }
}
