//! A device's own screen, through the screen sharing that is already on it.
//!
//! Porchside reaches it through the device's SSH server, so nothing new has to
//! be open on the network. It speaks RDP or VNC with the device, and shows
//! everyone the same simple thing over a WebSocket:
//!
//! - The first message from a person signs in, as in [`SignIn`]. What they
//!   write is used once and never saved.
//! - After that they send what they do, as in [`Said`].
//! - Porchside sends JSON for everything but the picture, as in [`Told`].
//! - A binary message is a new picture. It has one or more parts, each with its
//!   x, y, width and height (two bytes each), its length (four bytes) and a PNG
//!   or JPEG. Once it is on the screen, "drawn" asks for more.

mod clipboard;
mod keys;
mod pasteboard;
pub mod picture;
mod rdp;
mod vnc;

use std::{
    collections::HashMap,
    pin::pin,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    Json,
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::HeaderMap,
    response::Response,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use futures_util::{
    SinkExt, StreamExt,
    future::join_all,
    stream::{SplitSink, SplitStream},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    runtime::Handle,
    sync::{Semaphore, mpsc},
    time::timeout,
};
use tokio_util::sync::CancellationToken;

use self::{
    pasteboard::Pasteboard,
    picture::{News, View},
};
use crate::{
    App,
    auth::{Client, User},
    devices::{self, Access, Device},
    error::{ApiError, ApiResult},
    sockets,
    ssh::{Session, SshError},
};

/// Where screen sharing usually is. Only these can be reached this way.
const PLACES: [(u16, Kind); 3] = [(3389, Kind::Rdp), (5900, Kind::Vnc), (5901, Kind::Vnc)];
/// Macs always use the same one.
const PLACES_ON_A_MAC: [(u16, Kind); 1] = [(5900, Kind::Vnc)];
/// Every open screen needs memory and a thread.
const MOST: usize = 16;
const MOST_PER_PERSON: usize = 4;
const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
const START_TIMEOUT: Duration = Duration::from_secs(45);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(20);
const LET_GO_TIMEOUT: Duration = Duration::from_secs(2);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
/// Enough for the longest text that can be copied, whatever its letters are.
const MAX_MESSAGE: usize = 4 * 1024 * 1024;
/// How many of them may wait for a slow device.
const WAITING: usize = 16;
/// Nobody types more than this at once.
const MAX_TYPED: usize = 256 * 1024;
/// Pictures on their way at once. With two, the next is there when one is drawn.
const PICTURES: usize = 2;
const MAX_FIELD: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Rdp,
    Vnc,
}

/// What the device wants to know before it shows its screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Needs {
    Nothing,
    /// A password that was chosen for screen sharing.
    Password,
    /// The name and password of an account on the device.
    Account,
}

#[derive(Deserialize)]
pub struct SignIn {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    /// The size that would fit best. Only RDP can change it.
    width: u16,
    height: u16,
    /// Whether the device has to show that it knows the password as well, and
    /// never gets to see it.
    #[serde(skip)]
    only_with_proof: bool,
}

/// What a person does. Places are in the size that they were sent.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Said {
    /// A picture is on the screen, so there is room for the next.
    Drawn,
    /// Which buttons are held: 1 is the left, 2 the middle and 4 the right one.
    Pointer { x: u16, y: u16, buttons: u8 },
    /// Steps to the right and down.
    Wheel {
        #[serde(default)]
        x: i16,
        #[serde(default)]
        y: i16,
    },
    Key {
        code: String,
        key: String,
        down: bool,
    },
    /// From keyboards on phones, which have no real keys.
    Text { text: String },
    /// Something new to paste on the device.
    Copied { text: String },
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Told<'a> {
    /// Comes first, and again if the size changes.
    Size {
        width: usize,
        height: usize,
    },
    /// A PNG, and which of its pixels points. It is hidden if there is none.
    Cursor {
        x: usize,
        y: usize,
        picture: String,
    },
    Copied {
        text: String,
    },
    Ended {
        error: &'a str,
        /// Whether trying again with another password makes sense.
        sign_in: bool,
    },
}

#[derive(Debug, thiserror::Error)]
enum ScreenError {
    #[error("The device didn't accept this sign-in.")]
    Refused,
    /// In the device's own words.
    #[error("The device didn't accept this sign-in. It says: {0}")]
    RefusedBecause(String),
    /// Wrong passwords are slowed down, as when signing in to Porchside.
    #[error("{0}")]
    TooOften(String),
    #[error("Too many screens are open right now. Try again later.")]
    TooMany,
    #[error("You opened more screens elsewhere, so this one was closed.")]
    Replaced,
    #[error("The device didn't answer in time.")]
    Timeout,
    #[error("The device ended this.")]
    Closed,
    #[error("The device ended this. It says: {0}")]
    ClosedBecause(String),
    #[error("{0}")]
    Unsupported(&'static str),
    /// The device said something that makes no sense.
    #[error("The device's screen sharing doesn't work as expected ({0}).")]
    Strange(String),
}

impl From<std::io::Error> for ScreenError {
    fn from(error: std::io::Error) -> Self {
        tracing::debug!(%error, "screen sharing ended");
        Self::Closed
    }
}

/// Like [`ScreenError::Strange`], for things that never happen by themselves.
fn strange(what: impl Into<String>) -> ScreenError {
    ScreenError::Strange(what.into())
}

/// The screens that are open. The oldest come first.
#[derive(Default)]
pub struct Screens(Mutex<Vec<Arc<Opened>>>);

struct Opened {
    user: i64,
    replaced: CancellationToken,
}

impl Screens {
    /// Makes room for one more, by closing the oldest of the same person. It
    /// may belong to a phone that was switched off, so that isn't an error.
    fn enter(self: &Arc<Self>, user: i64) -> Option<Entered> {
        let mut open = self.0.lock().expect("screens");
        if open.iter().filter(|one| one.user == user).count() >= MOST_PER_PERSON {
            let oldest = open.iter().position(|one| one.user == user)?;
            open.remove(oldest).replaced.cancel();
        }
        if open.len() >= MOST {
            return None;
        }
        let opened = Arc::new(Opened {
            user,
            replaced: CancellationToken::new(),
        });
        open.push(opened.clone());
        Some(Entered {
            screens: self.clone(),
            opened,
        })
    }
}

/// Holds the place of one screen until it is dropped.
struct Entered {
    screens: Arc<Screens>,
    opened: Arc<Opened>,
}

impl Drop for Entered {
    fn drop(&mut self) {
        let mut open = self.screens.0.lock().expect("screens");
        open.retain(|one| !Arc::ptr_eq(one, &self.opened));
    }
}

trait Line: AsyncRead + AsyncWrite + Send + Unpin + 'static {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin + 'static> Line for T {}

/// Opens a way to a place on the device itself. The result is `None` if nothing
/// is there.
async fn reach(session: &Session, port: u16) -> Result<Option<impl Line + use<>>, SshError> {
    match timeout(OPEN_TIMEOUT, session.tunnel(port)).await {
        Ok(Ok(line)) => Ok(Some(line)),
        Ok(Err(SshError::Ssh(russh::Error::ChannelOpenFailure(
            russh::ChannelOpenFailure::ConnectFailed,
        )))) => Ok(None),
        Ok(Err(error)) => Err(error),
        Err(_) => Err(SshError::Timeout),
    }
}

/// A connection that works. One from before may have died while it was idle.
async fn session(app: &App, device: &Device) -> ApiResult<Arc<Session>> {
    let session = app.pool.session(app, device).await?;
    if matches!(timeout(OPEN_TIMEOUT, session.home()).await, Ok(Ok(_))) {
        return Ok(session);
    }
    app.pool.forget(device);
    app.pool.session(app, device).await
}

fn may_see(app: &App, user: &User, id: i64) -> ApiResult<(Device, Access)> {
    let (device, access) = devices::find(app, user, id)?;
    if access.screen {
        Ok((device, access))
    } else {
        Err(ApiError::forbidden())
    }
}

/// Anyone with an account on a device could answer in a place that nothing else
/// uses, and ask for a password there. So this only looks where it has to.
fn places(device: &Device) -> &'static [(u16, Kind)] {
    if device.os == "macos" {
        &PLACES_ON_A_MAC
    } else {
        &PLACES
    }
}

/// How the screen of a device can be reached, and what it needs for that.
pub async fn ways(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<Json<Value>> {
    let (device, _) = may_see(&app, &user, id)?;
    let session = session(&app, &device).await?;
    let looks = places(&device).iter().map(|&(port, kind)| {
        let session = &session;
        async move {
            let line = reach(session, port).await?;
            let Some(line) = line else {
                return Ok(None);
            };
            let needs = match kind {
                Kind::Rdp => Needs::Account,
                Kind::Vnc => match timeout(OPEN_TIMEOUT, vnc::needs(line)).await {
                    Ok(Ok(needs)) => needs,
                    _ => return Ok(None),
                },
            };
            Ok::<_, SshError>(Some(json!({ "port": port, "kind": kind, "needs": needs })))
        }
    });
    let mut blocked = false;
    let mut found = Vec::new();
    for look in join_all(looks).await {
        match look {
            Ok(way) => found.extend(way),
            // Some SSH servers are set up to never pass anything on.
            Err(SshError::Ssh(russh::Error::ChannelOpenFailure(_))) => blocked = true,
            Err(error) => return Err(error.into()),
        }
    }
    Ok(Json(json!({
        "ways": found,
        "blocked": blocked && found.is_empty(),
        "username": device.username,
    })))
}

#[derive(Deserialize)]
pub struct Place {
    port: u16,
}

pub async fn open(
    State(app): State<App>,
    user: User,
    client: Client,
    Path(id): Path<i64>,
    Query(place): Query<Place>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    if !sockets::from_our_page(&headers) {
        return Err(ApiError::forbidden());
    }
    let (device, access) = may_see(&app, &user, id)?;
    let found = places(&device).iter().find(|(port, _)| *port == place.port);
    let Some(&(port, kind)) = found else {
        return Err(ApiError::not_found());
    };
    let session = session(&app, &device).await?;
    let Some(line) = reach(&session, port).await? else {
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            "Screen sharing isn't on any more on this device.",
        ));
    };
    app.db.log(user.id, "open screen", &device.name)?;
    let only_with_proof = device.os == "windows";
    // Macs keep what is copied to themselves, unless they are asked this way. It
    // is done as the account that Porchside uses, so it is only for people who
    // can use that account anyway.
    let mac = (device.os == "macos" && access.terminal)
        .then(|| (device.username.clone(), session.clone()));
    Ok(upgrade
        .max_message_size(MAX_MESSAGE)
        .on_upgrade(move |mut socket| async move {
            // Losing access also ends what is open, even while something is being sent.
            let refused = sockets::until_refused(app.clone(), headers, id, |access| access.screen);
            let work = async {
                let Some(mut sign_in) = first_message(&mut socket).await? else {
                    return Ok(());
                };
                sign_in.only_with_proof = only_with_proof;
                let entered = app.screens.enter(user.id).ok_or(ScreenError::TooMany)?;
                let replaced = entered.opened.replaced.clone();
                let attempts = Attempts::new(&app, client, &user, &device)?;
                let work = carry(&mut socket, line, kind, sign_in, mac, entered, &attempts);
                let result = tokio::select! {
                    () = replaced.cancelled() => Err(ScreenError::Replaced),
                    result = work => result,
                };
                attempts.end(&result);
                result
            };
            let result = tokio::select! {
                () = refused => Ok(()),
                result = work => result,
            };
            if let Err(error) = result {
                let told = Told::Ended {
                    error: &error.to_string(),
                    sign_in: matches!(
                        error,
                        ScreenError::Refused
                            | ScreenError::RefusedBecause(_)
                            | ScreenError::TooOften(_)
                    ),
                };
                let _ = timeout(CLOSE_TIMEOUT, socket.send(told.message())).await;
            }
            let _ = timeout(CLOSE_TIMEOUT, socket.send(Message::Close(None))).await;
            // The connection stays open as long as the screen is used.
            drop(session);
        }))
}

impl Told<'_> {
    fn message(&self) -> Message {
        Message::Text(json!(self).to_string().into())
    }
}

/// Someone who may see a screen may still not know its password. The device
/// can't tell who tries one, because everyone comes from Porchside.
struct Attempts<'a> {
    app: &'a App,
    client: Client,
    key: String,
}

impl<'a> Attempts<'a> {
    fn new(
        app: &'a App,
        client: Client,
        user: &User,
        device: &Device,
    ) -> Result<Self, ScreenError> {
        let key = format!(" screen {} {}", user.id, device.id);
        let allowed = app.logins.attempt(client, &key);
        allowed.map_err(|error| ScreenError::TooOften(error.message))?;
        Ok(Self { app, client, key })
    }

    fn succeeded(&self) {
        self.app.logins.succeeded(self.client, &self.key);
    }

    fn end(&self, result: &Result<(), ScreenError>) {
        if let Err(ScreenError::Refused | ScreenError::RefusedBecause(_)) = result {
            self.app.logins.failed(self.client, &self.key);
        }
    }
}

/// Ends without an error if the person leaves.
async fn carry(
    socket: &mut WebSocket,
    line: impl Line,
    kind: Kind,
    sign_in: SignIn,
    mac: Option<(String, Arc<Session>)>,
    entered: Entered,
    attempts: &Attempts<'_>,
) -> Result<(), ScreenError> {
    let view = Arc::new(View::default());
    let pasteboard = mac
        .filter(|(username, _)| *username == sign_in.username)
        .map(|(_, session)| Pasteboard::new(session, view.clone()));
    let (tell, said) = mpsc::channel(WAITING);
    let work = follow(line, kind, sign_in, view.clone(), said, pasteboard, entered);
    let mut device = pin!(work);
    let (mut sink, mut stream) = socket.split();
    let room = Semaphore::new(PICTURES);
    let mut held = Held::default();
    tokio::select! {
        result = &mut device => return result,
        () = listen(&mut stream, &tell, &room, &mut held) => {}
        () = show(&mut sink, &view, &room, attempts) => {}
    }
    // A key that is still held would stay so on the device, and write there
    // all night.
    let let_go = async {
        for said in held.let_go() {
            if tell.send(said).await.is_err() {
                break;
            }
        }
        drop(tell);
        std::future::pending::<()>().await;
    };
    let _ = timeout(LET_GO_TIMEOUT, async {
        tokio::select! {
            _ = &mut device => {}
            () = let_go => {}
        }
    })
    .await;
    Ok(())
}

/// Unpacking pictures is real work, so every screen has a thread of its own.
async fn follow(
    line: impl Line,
    kind: Kind,
    sign_in: SignIn,
    view: Arc<View>,
    said: mpsc::Receiver<Said>,
    pasteboard: Option<Pasteboard>,
    entered: Entered,
) -> Result<(), ScreenError> {
    let stop = CancellationToken::new();
    let _stopped_at_the_end = stop.clone().drop_guard();
    let work = async move || {
        let follow = async {
            match kind {
                Kind::Rdp => rdp::run(line, sign_in, &view, said).await,
                Kind::Vnc => vnc::run(line, sign_in, &view, said, pasteboard).await,
            }
        };
        tokio::select! {
            result = follow => result,
            () = stop.cancelled() => Ok(()),
        }
    };
    let thread = move || {
        // Until the thread is free again.
        let _entered = entered;
        Handle::current().block_on(work())
    };
    match tokio::task::spawn_blocking(thread).await {
        Ok(result) => result,
        Err(error) => {
            tracing::error!(%error, "following a screen failed");
            Err(strange("something there made it stop"))
        }
    }
}

/// None if the person leaves before that, or says something else.
async fn first_message(socket: &mut WebSocket) -> Result<Option<SignIn>, ScreenError> {
    let first = async {
        loop {
            match socket.recv().await?.ok()? {
                Message::Text(text) => return serde_json::from_str::<SignIn>(&text).ok(),
                Message::Ping(_) | Message::Pong(_) => {}
                _ => return None,
            }
        }
    };
    let first = timeout(START_TIMEOUT, first).await;
    let first = first.map_err(|_| ScreenError::Timeout)?;
    let too_long = |text: &str| text.len() > MAX_FIELD;
    match first {
        Some(first) if too_long(&first.username) || too_long(&first.password) => {
            Err(ScreenError::Refused)
        }
        first => Ok(first),
    }
}

/// What a person holds right now.
#[derive(Default)]
struct Held {
    keys: HashMap<String, String>,
    pointer: Option<(u16, u16)>,
}

impl Held {
    fn notice(&mut self, said: &Said) {
        match said {
            Said::Key { code, key, down } => {
                let name = if code.is_empty() { key } else { code };
                if *down {
                    // Nobody has more fingers than this.
                    if self.keys.len() < 32 {
                        self.keys.insert(name.clone(), key.clone());
                    }
                } else {
                    self.keys.remove(name);
                }
            }
            Said::Pointer { x, y, buttons } => {
                self.pointer = (*buttons != 0).then_some((*x, *y));
            }
            _ => {}
        }
    }

    fn let_go(self) -> Vec<Said> {
        let keys = self.keys.into_iter().map(|(code, key)| Said::Key {
            code,
            key,
            down: false,
        });
        let pointer = self
            .pointer
            .map(|(x, y)| Said::Pointer { x, y, buttons: 0 });
        keys.chain(pointer).collect()
    }
}

async fn listen(
    stream: &mut SplitStream<&mut WebSocket>,
    tell: &mpsc::Sender<Said>,
    room: &Semaphore,
    held: &mut Held,
) {
    while let Some(Ok(message)) = stream.next().await {
        let text = match message {
            Message::Text(text) => text,
            Message::Close(_) => return,
            _ => continue,
        };
        match serde_json::from_str(&text) {
            Ok(Said::Drawn) => {
                if room.available_permits() < PICTURES {
                    room.add_permits(1);
                }
            }
            Ok(Said::Text { text }) if text.len() > MAX_TYPED => {}
            Ok(said) => {
                held.notice(&said);
                if tell.send(said).await.is_err() {
                    return;
                }
            }
            // Newer apps may say things that this version doesn't know.
            Err(_) => {}
        }
    }
}

async fn show(
    sink: &mut SplitSink<&mut WebSocket, Message>,
    view: &View,
    room: &Semaphore,
    attempts: &Attempts<'_>,
) {
    while let Ok(space) = room.acquire().await {
        let news = view.news().await;
        // The size is only known after signing in.
        if news.size.is_some() {
            attempts.succeeded();
        }
        let has_picture = !news.parts.is_empty();
        let Ok(Ok(messages)) = tokio::task::spawn_blocking(move || messages(news)).await else {
            return;
        };
        for message in messages {
            if sink.send(message).await.is_err() {
                return;
            }
        }
        // It is given back once the picture is drawn.
        if has_picture {
            space.forget();
        }
    }
}

fn messages(news: News) -> anyhow::Result<Vec<Message>> {
    let mut messages = Vec::new();
    if let Some((width, height)) = news.size {
        messages.push(Told::Size { width, height }.message());
    }
    if let Some(cursor) = news.cursor {
        let hidden = cursor.pixels.is_empty();
        let told = Told::Cursor {
            x: cursor.x,
            y: cursor.y,
            picture: if hidden {
                String::new()
            } else {
                BASE64_STANDARD.encode(cursor.encode()?)
            },
        };
        messages.push(told.message());
    }
    if let Some(text) = news.copied {
        messages.push(Told::Copied { text }.message());
    }
    let mut picture = Vec::new();
    for part in &news.parts {
        let encoded = part.encode()?;
        let area = part.area;
        for number in [area.x, area.y, area.width, area.height] {
            picture.extend(u16::try_from(number)?.to_be_bytes());
        }
        picture.extend(u32::try_from(encoded.len())?.to_be_bytes());
        picture.extend(encoded);
    }
    if !picture.is_empty() {
        messages.push(Message::Binary(picture.into()));
    }
    Ok(messages)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_can_open_too_many() {
        let screens = Arc::new(Screens::default());
        let mut own: Vec<_> = (0..MOST_PER_PERSON).map(|_| screens.enter(1)).collect();
        let replaced = |one: &Option<Entered>| one.as_ref().unwrap().opened.replaced.is_cancelled();
        assert!(!own.iter().any(replaced));
        own.push(screens.enter(1));
        assert!(replaced(&own[0]), "the oldest makes room");
        assert!(!own[1..].iter().any(replaced));

        let others: Vec<_> = (2..100).map_while(|user| screens.enter(user)).collect();
        assert_eq!(others.len(), MOST - MOST_PER_PERSON);
        drop(own);
        assert!(screens.enter(100).is_some());
        drop(others);
        assert!(screens.0.lock().unwrap().is_empty());
    }

    fn said(text: &str) -> Said {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn everything_held_is_let_go() {
        let mut held = Held::default();
        for text in [
            r#"{"type":"key","code":"KeyA","key":"a","down":true}"#,
            r#"{"type":"key","code":"ShiftLeft","key":"Shift","down":true}"#,
            r#"{"type":"key","code":"KeyA","key":"A","down":false}"#,
            r#"{"type":"pointer","x":5,"y":6,"buttons":1}"#,
            r#"{"type":"wheel","y":1}"#,
            r#"{"type":"text","text":"hello"}"#,
        ] {
            held.notice(&said(text));
        }
        let shift = r#"{"type":"key","code":"ShiftLeft","key":"Shift","down":false}"#;
        let pointer = r#"{"type":"pointer","x":5,"y":6,"buttons":0}"#;
        assert_eq!(held.let_go(), [said(shift), said(pointer)]);
    }

    #[test]
    fn a_picture_says_where_it_belongs() {
        let view = View::default();
        assert!(view.resize(70, 10));
        let news = futures_util::FutureExt::now_or_never(view.news()).unwrap();
        let messages = messages(news).unwrap();
        let [Message::Text(size), Message::Binary(picture)] = &messages[..] else {
            panic!("{messages:?}");
        };
        let size: Value = serde_json::from_str(size).unwrap();
        assert_eq!(size, json!({ "type": "size", "width": 70, "height": 10 }));
        assert_eq!(picture[..8], [0, 0, 0, 0, 0, 70, 0, 10]);
        let length = u32::from_be_bytes(picture[8..12].try_into().unwrap());
        assert_eq!(picture.len(), 12 + length as usize);
        assert!(picture[12..].starts_with(b"\x89PNG"));
    }
}
