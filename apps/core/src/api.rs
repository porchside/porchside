//! Everything the server can be asked for.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

use crate::{Header, Http, HttpRequest, HttpResponse, Problem, address::encode, squares};

type Result<T> = std::result::Result<T, Problem>;

const COOKIE: &str = "porchside_session=";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub is_admin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Status {
    pub version: String,
    /// Nobody has an account yet.
    pub setup_needed: bool,
    pub user: Option<User>,
}

/// A browser or an app that someone is signed in with.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Place {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub used_at: i64,
    /// The one that asks.
    #[serde(rename = "this")]
    pub here: bool,
}

/// What a TV shows, so that someone can sign it in with their phone.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Code {
    pub code: String,
    /// Only the TV knows this. It gets its sign-in with it.
    pub secret: String,
    pub seconds: u32,
    /// The page to open on the phone, also as a picture for its camera.
    pub page: String,
    pub squares: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Asking {
    pub name: String,
    pub address: String,
    /// Whether it can be in the same home as the person who is asked.
    pub near: bool,
}

/// A picture that signs in a phone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Offer {
    pub seconds: u32,
    pub squares: Vec<String>,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, uniffi::Enum,
)]
#[serde(rename_all = "lowercase")]
pub enum FileAccess {
    #[serde(rename = "none")]
    Nothing,
    Read,
    Write,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct Access {
    pub files: FileAccess,
    pub terminal: bool,
    #[serde(default)]
    pub screen: bool,
    /// Limits files to one folder. Empty means every folder.
    pub folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Device {
    pub id: i64,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub os: String,
    pub icon: String,
    pub group: String,
    pub online: bool,
    pub access: Access,
}

/// What a computer says about itself before anyone signs in to it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Identity {
    pub fingerprint: String,
    pub public_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, uniffi::Record)]
pub struct NewDevice {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub fingerprint: String,
    /// Used once, and empty if the key is already there.
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PersonAccess {
    pub person: User,
    pub access: Access,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Entry {
    pub name: String,
    pub folder: bool,
    pub link: bool,
    pub size: u64,
    pub modified: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Listing {
    pub path: String,
    pub parent: Option<String>,
    pub writable: bool,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum CopyStage {
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Copying {
    pub id: i64,
    pub name: String,
    pub from: String,
    pub to: String,
    pub total: u64,
    pub copied: u64,
    pub stage: CopyStage,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum LibraryKind {
    Movies,
    Shows,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct MediaLibrary {
    pub id: i64,
    pub device_id: i64,
    pub device: String,
    pub path: String,
    pub name: String,
    pub kind: LibraryKind,
    pub everyone: bool,
    pub scanned_at: Option<i64>,
    pub items: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, uniffi::Record)]
pub struct Sharing {
    pub everyone: bool,
    pub people: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Deserialize, uniffi::Record)]
pub struct Media {
    pub id: i64,
    pub title: String,
    pub year: Option<i64>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub size: i64,
    pub poster: bool,
    pub kind: LibraryKind,
    pub device_id: i64,
    pub device: String,
    pub online: bool,
    pub position: Option<f64>,
    pub duration: Option<f64>,
    pub watched_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Picture {
    pub codec: String,
    pub pixels: Option<String>,
    pub height: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Sound {
    pub codec: String,
    pub channels: Option<i64>,
    pub language: Option<String>,
    pub title: Option<String>,
}

/// Subtitles inside a file. The index is their number for the server.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct InsideText {
    pub index: u32,
    pub language: Option<String>,
    pub title: Option<String>,
    #[serde(rename = "default")]
    pub usual: bool,
    pub forced: bool,
}

/// What is inside a video file.
#[derive(Debug, Clone, PartialEq, Deserialize, uniffi::Record)]
pub struct Info {
    pub duration: Option<f64>,
    pub format: Option<String>,
    pub video: Option<Picture>,
    pub audio: Vec<Sound>,
    pub texts: Vec<InsideText>,
    /// How many subtitles there are that are pictures, which can't be shown.
    pub pictures: u32,
}

/// Subtitles in a file next to the video.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct TextFile {
    pub id: i64,
    pub label: String,
}

/// A film that the server cuts into pieces while it plays.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Pieces {
    pub key: String,
    pub list: String,
    /// Where in the film the first piece begins, in seconds.
    pub start: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Token {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub used_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Node {
    pub name: String,
    pub address: String,
    pub online: bool,
}

/// The private network that Headscale looks after.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct Network {
    pub enabled: bool,
    pub address: String,
    pub nodes: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct NetworkKey {
    pub address: String,
    pub key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct KeyReplaced {
    pub devices: u32,
    pub old_key_left_on: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, uniffi::Enum)]
#[serde(rename_all = "lowercase")]
pub enum ScreenNeeds {
    Nothing,
    Password,
    Account,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct ScreenWay {
    pub port: u16,
    /// "rdp" or "vnc".
    pub kind: String,
    pub needs: ScreenNeeds,
}

/// How the screen of a device can be opened.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, uniffi::Record)]
pub struct ScreenWays {
    pub ways: Vec<ScreenWay>,
    /// The SSH server on the device doesn't pass connections on.
    pub blocked: bool,
    pub username: String,
}

/// One server, and who is signed in there.
#[derive(uniffi::Object)]
pub struct Server {
    address: String,
    http: Arc<dyn Http>,
    session: RwLock<Option<String>>,
}

impl Server {
    async fn send(&self, method: &str, path: &str, body: Option<Value>) -> Result<HttpResponse> {
        let mut headers = self.headers();
        if body.is_some() {
            headers.push(header("Content-Type", "application/json"));
        }
        let request = HttpRequest {
            method: method.to_owned(),
            address: format!("{}/api/{path}", self.address),
            headers,
            body: body.map(|body| body.to_string().into_bytes()),
            seconds: patience(method, path),
        };
        self.http.send(request).await?.check()
    }

    async fn ask<T: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<T> {
        read(&self.send(method, path, body).await?)
    }

    pub(crate) async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        self.ask("GET", path, None).await
    }

    async fn tell(&self, method: &str, path: &str, body: Option<Value>) -> Result<()> {
        self.send(method, path, body).await.map(|_| ())
    }

    pub(crate) async fn text(&self, path: &str) -> Result<String> {
        let answer = self.send("GET", path, None).await?;
        Ok(String::from_utf8_lossy(&answer.body).into_owned())
    }

    /// Signs in with one of the ways to do that.
    async fn enter(&self, path: &str, form: Value) -> Result<Option<User>> {
        let answer =
            self.send("POST", path, Some(form))
                .await
                .map_err(|problem| match problem {
                    // Nobody was signed in, so this is about what they typed.
                    Problem::SignedOut { reason } => Problem::Refused {
                        status: 401,
                        reason,
                    },
                    other => other,
                })?;
        if answer.status == 202 {
            return Ok(None);
        }
        let session = answer
            .header("Set-Cookie")
            .and_then(|cookies| {
                let at = cookies.find(COOKIE)?;
                cookies[at..].split(';').next()
            })
            .map(str::to_owned);
        if session.is_none() {
            return Err(strange());
        }
        let user = read(&answer)?;
        *self.session.write().expect("session") = session;
        Ok(Some(user))
    }
}

/// Most answers come at once, but some only after a device has done a lot.
fn patience(method: &str, path: &str) -> u32 {
    let slow = path.starts_with("libraries") || path == "key" || path.contains("/files?");
    // The server has to look through the whole file for some of this.
    let reads = ["/info", "/inside/", "/start?"];
    let film = path.starts_with("media/") && reads.iter().any(|part| path.contains(part))
        || path.starts_with("pieces/");
    match method {
        "GET" if film => 110,
        "GET" => 40,
        _ if slow => 900,
        _ => 40,
    }
}

fn header(name: &str, value: &str) -> Header {
    Header {
        name: name.to_owned(),
        value: value.to_owned(),
    }
}

fn strange() -> Problem {
    Problem::Refused {
        status: 0,
        reason: "This Porchside answers in a way that the app doesn't know. Update both."
            .to_owned(),
    }
}

fn read<T: DeserializeOwned>(answer: &HttpResponse) -> Result<T> {
    serde_json::from_slice(&answer.body).map_err(|_| strange())
}

/// The sign-in has to give someone.
fn someone(user: Option<User>) -> Result<User> {
    user.ok_or_else(strange)
}

#[uniffi::export]
impl Server {
    /// The session is what `session` returned earlier, if someone has signed in.
    #[uniffi::constructor]
    pub fn new(address: String, session: Option<String>, http: Arc<dyn Http>) -> Arc<Self> {
        Arc::new(Self {
            address: address.trim_end_matches('/').to_owned(),
            http,
            session: RwLock::new(session),
        })
    }

    pub fn address(&self) -> String {
        self.address.clone()
    }

    /// To keep somewhere safe, because it is as good as the password.
    pub fn session(&self) -> Option<String> {
        self.session.read().expect("session").clone()
    }

    /// For requests that the app makes by itself, such as for pictures and films.
    pub fn headers(&self) -> Vec<Header> {
        self.session()
            .map(|session| header("Cookie", &session))
            .into_iter()
            .collect()
    }

    // Accounts

    pub async fn status(&self) -> Result<Status> {
        self.get("status").await
    }

    /// Makes the first account, with the code from the server.
    pub async fn set_up(
        &self,
        code: String,
        name: String,
        password: String,
        device: String,
    ) -> Result<User> {
        let form = json!({ "code": code, "name": name, "password": password, "device": device });
        someone(self.enter("setup", form).await?)
    }

    pub async fn sign_in(&self, name: String, password: String, device: String) -> Result<User> {
        let form = json!({ "name": name, "password": password, "device": device });
        someone(self.enter("login", form).await?)
    }

    /// Forgets the sign-in here, even if the server can't be told.
    pub async fn sign_out(&self) -> Result<()> {
        let told = self.tell("POST", "logout", None).await;
        *self.session.write().expect("session") = None;
        told
    }

    pub async fn change_password(&self, current: String, next: String) -> Result<()> {
        let form = json!({ "current": current, "next": next });
        self.tell("PUT", "password", Some(form)).await
    }

    /// Everywhere this person is signed in.
    pub async fn places(&self) -> Result<Vec<Place>> {
        self.get("sessions").await
    }

    pub async fn sign_out_place(&self, id: i64) -> Result<()> {
        self.tell("DELETE", &format!("sessions/{id}"), None).await
    }

    /// For a TV: asks for a code to show.
    pub async fn ask_for_code(&self, name: String) -> Result<Code> {
        #[derive(Deserialize)]
        struct Asked {
            code: String,
            secret: String,
            seconds: u32,
        }
        let asked: Asked = self
            .ask("POST", "pair", Some(json!({ "name": name })))
            .await?;
        let page = format!("{}/link#{}", self.address, asked.code);
        Ok(Code {
            squares: squares(page.clone()),
            code: asked.code,
            secret: asked.secret,
            seconds: asked.seconds,
            page,
        })
    }

    /// For a TV: signs in if someone has said yes, and gives nothing until then.
    pub async fn finish_code(&self, secret: String) -> Result<Option<User>> {
        self.enter("pair/finish", json!({ "secret": secret })).await
    }

    /// Who asks with a code that a TV shows.
    pub async fn look_at_code(&self, code: String) -> Result<Asking> {
        self.get(&format!("pair/code/{}", encode(code.trim())))
            .await
    }

    pub async fn answer_code(&self, code: String, allow: bool) -> Result<()> {
        let path = format!("pair/code/{}", encode(code.trim()));
        self.tell("POST", &path, Some(json!({ "allow": allow })))
            .await
    }

    /// A picture that signs in another phone as the same person.
    pub async fn offer(&self) -> Result<Offer> {
        let form = json!({ "address": self.address });
        self.ask("POST", "pair/offer", Some(form)).await
    }

    /// Signs in with what such a picture says.
    pub async fn accept(&self, secret: String, device: String) -> Result<User> {
        let form = json!({ "secret": secret, "name": device });
        someone(self.enter("pair/accept", form).await?)
    }

    pub async fn people(&self) -> Result<Vec<User>> {
        self.get("users").await
    }

    pub async fn add_person(&self, name: String, password: String, is_admin: bool) -> Result<User> {
        let form = json!({ "name": name, "password": password, "is_admin": is_admin });
        self.ask("POST", "users", Some(form)).await
    }

    pub async fn remove_person(&self, id: i64) -> Result<()> {
        self.tell("DELETE", &format!("users/{id}"), None).await
    }

    // Devices

    pub async fn devices(&self) -> Result<Vec<Device>> {
        self.get("devices").await
    }

    /// The first step of adding a device: who answers there?
    pub async fn look_at_host(&self, host: String, port: u16) -> Result<Identity> {
        let form = json!({ "host": host, "port": port });
        self.ask("POST", "devices/probe", Some(form)).await
    }

    pub async fn add_device(&self, device: NewDevice) -> Result<Device> {
        #[derive(Deserialize)]
        struct Added {
            id: i64,
        }
        let added: Added = self.ask("POST", "devices", Some(json!(device))).await?;
        let devices = self.devices().await?;
        let found = devices.into_iter().find(|device| device.id == added.id);
        found.ok_or_else(strange)
    }

    pub async fn edit_device(
        &self,
        id: i64,
        name: String,
        icon: String,
        group: String,
    ) -> Result<()> {
        let form = json!({ "name": name, "icon": icon, "group": group });
        self.tell("PATCH", &format!("devices/{id}"), Some(form))
            .await
    }

    /// Whether the device could be told to forget Porchside's key.
    pub async fn remove_device(&self, id: i64) -> Result<bool> {
        let told: Value = self.ask("DELETE", &format!("devices/{id}"), None).await?;
        Ok(told["key_removed"].as_bool().unwrap_or(false))
    }

    /// What everyone who isn't in charge may do on a device.
    pub async fn device_access(&self, id: i64) -> Result<Vec<PersonAccess>> {
        #[derive(Deserialize)]
        struct Given {
            user_id: i64,
            access: Access,
        }
        let people = self.people().await?;
        let given: Vec<Given> = self.get(&format!("devices/{id}/access")).await?;
        let mut given: HashMap<i64, Access> = given
            .into_iter()
            .map(|given| (given.user_id, given.access))
            .collect();
        Ok(people
            .into_iter()
            .filter(|person| !person.is_admin)
            .map(|person| PersonAccess {
                access: given.remove(&person.id).unwrap_or(Access {
                    files: FileAccess::Nothing,
                    terminal: false,
                    screen: false,
                    folder: String::new(),
                }),
                person,
            })
            .collect())
    }

    pub async fn set_device_access(&self, id: i64, person: i64, access: Access) -> Result<()> {
        let path = format!("devices/{id}/access/{person}");
        self.tell("PUT", &path, Some(json!(access))).await
    }

    pub async fn screen_ways(&self, id: i64) -> Result<ScreenWays> {
        self.get(&format!("devices/{id}/screen")).await
    }

    /// Where to connect for a terminal. What goes there is described at `Terminal`.
    pub fn terminal_address(&self, id: i64, columns: u16, rows: u16) -> String {
        self.live(&format!("devices/{id}/terminal?cols={columns}&rows={rows}"))
    }

    /// Where to connect for a screen. What goes there is described at `Screen`.
    pub fn screen_address(&self, id: i64, port: u16) -> String {
        self.live(&format!("devices/{id}/screen/open?port={port}"))
    }

    /// The headers for such a connection. The server refuses it without the
    /// first one, so that no other website can open it in a browser.
    pub fn live_headers(&self) -> Vec<Header> {
        let mut headers = vec![header("Origin", &self.address)];
        headers.extend(self.headers());
        headers
    }

    /// Why a terminal couldn't be opened, because connections don't tell.
    pub async fn why_no_terminal(&self, id: i64) -> String {
        let other = "The terminal couldn't be opened.".to_owned();
        match self
            .send(
                "GET",
                &format!("devices/{id}/terminal?cols=80&rows=24"),
                None,
            )
            .await
        {
            Ok(_)
            | Err(Problem::Refused {
                status: 400 | 426, ..
            }) => other,
            Err(problem) => problem.to_string(),
        }
    }

    /// Replaces the key that Porchside opens all devices with.
    pub async fn replace_key(&self) -> Result<KeyReplaced> {
        self.ask("POST", "key", None).await
    }

    // Files

    /// An empty path is where the person's files are.
    pub async fn files(&self, device: i64, path: String) -> Result<Listing> {
        self.get(&format!("devices/{device}/files?path={}", encode(&path)))
            .await
    }

    pub async fn delete_file(&self, device: i64, path: String) -> Result<()> {
        let path = format!("devices/{device}/files?path={}", encode(&path));
        self.tell("DELETE", &path, None).await
    }

    pub async fn new_folder(&self, device: i64, path: String) -> Result<()> {
        let form = json!({ "path": path });
        self.tell("POST", &format!("devices/{device}/folder"), Some(form))
            .await
    }

    /// Gives something a new name, or moves it on the same device.
    pub async fn move_file(&self, device: i64, from: String, to: String) -> Result<()> {
        let form = json!({ "from": from, "to": to });
        self.tell("POST", &format!("devices/{device}/rename"), Some(form))
            .await
    }

    /// With `show`, the server says what kind of file it is.
    pub fn download_address(&self, device: i64, path: String, show: bool) -> String {
        let path = encode(&path);
        format!(
            "{}/api/devices/{device}/download?path={path}&show={show}",
            self.address
        )
    }

    /// Several files or folders from one folder, as a ZIP file.
    pub fn archive_address(&self, device: i64, folder: String, names: Vec<String>) -> String {
        format!(
            "{}/api/devices/{device}/archive?folder={}&names={}",
            self.address,
            encode(&folder),
            encode(&names.join("/"))
        )
    }

    /// Where to PUT the content of a file.
    pub fn upload_address(&self, device: i64, path: String, replace: bool) -> String {
        let path = encode(&path);
        format!(
            "{}/api/devices/{device}/upload?path={path}&replace={replace}",
            self.address
        )
    }

    /// What the server says about something that the app sent by itself.
    pub fn check(&self, status: u16, body: Vec<u8>) -> Result<()> {
        let answer = HttpResponse {
            status,
            headers: Vec::new(),
            body,
        };
        answer.check().map(|_| ())
    }

    pub async fn copies(&self) -> Result<Vec<Copying>> {
        self.get("copies").await
    }

    /// Copies files between devices, or into another folder. It goes on without the app.
    pub async fn copy(
        &self,
        from: i64,
        paths: Vec<String>,
        to: i64,
        folder: String,
    ) -> Result<Copying> {
        let form =
            json!({ "from_device": from, "paths": paths, "to_device": to, "to_folder": folder });
        self.ask("POST", "copies", Some(form)).await
    }

    pub async fn cancel_copy(&self, id: i64) -> Result<()> {
        self.tell("DELETE", &format!("copies/{id}"), None).await
    }

    // Films

    pub async fn libraries(&self) -> Result<Vec<MediaLibrary>> {
        self.get("libraries").await
    }

    pub async fn add_library(
        &self,
        device: i64,
        path: String,
        name: String,
        kind: LibraryKind,
    ) -> Result<MediaLibrary> {
        let form = json!({ "device_id": device, "path": path, "name": name, "kind": kind });
        self.ask("POST", "libraries", Some(form)).await
    }

    pub async fn remove_library(&self, id: i64) -> Result<()> {
        self.tell("DELETE", &format!("libraries/{id}"), None).await
    }

    /// How many films it found.
    pub async fn scan_library(&self, id: i64) -> Result<u32> {
        let found: Value = self
            .ask("POST", &format!("libraries/{id}/scan"), None)
            .await?;
        Ok(found["items"].as_u64().unwrap_or(0) as u32)
    }

    pub async fn library_sharing(&self, id: i64) -> Result<Sharing> {
        self.get(&format!("libraries/{id}/sharing")).await
    }

    pub async fn share_library(&self, id: i64, sharing: Sharing) -> Result<()> {
        let path = format!("libraries/{id}/sharing");
        self.tell("PUT", &path, Some(json!(sharing))).await
    }

    pub async fn media(&self) -> Result<Vec<Media>> {
        self.get("media").await
    }

    pub async fn info(&self, media: i64) -> Result<Info> {
        self.get(&format!("media/{media}/info")).await
    }

    pub async fn text_files(&self, media: i64) -> Result<Vec<TextFile>> {
        self.get(&format!("media/{media}/subtitles")).await
    }

    pub fn poster_address(&self, media: i64) -> String {
        format!("{}/api/media/{media}/poster", self.address)
    }

    /// The film as it is.
    pub fn film_address(&self, media: i64) -> String {
        format!("{}/api/media/{media}/stream", self.address)
    }

    /// Where a film really begins if it should begin at some moment and only
    /// its sound is converted.
    pub async fn start_point(&self, media: i64, at: f64) -> Result<f64> {
        if at <= 0.0 {
            return Ok(0.0);
        }
        let found: Value = self.get(&format!("media/{media}/start?at={at}")).await?;
        Ok(found["start"].as_f64().unwrap_or(0.0))
    }

    /// The film, converted while it plays, as one long stream from some moment on.
    pub fn converted_address(
        &self,
        media: i64,
        start: f64,
        picture_too: bool,
        track: u32,
    ) -> String {
        format!(
            "{}/api/media/{media}/convert?start={start}&copy={}&audio={track}",
            self.address, !picture_too
        )
    }

    /// The film, converted while it plays, in pieces as Apple's players want it.
    pub async fn begin_pieces(
        &self,
        media: i64,
        at: f64,
        picture_too: bool,
        track: u32,
        codec: String,
    ) -> Result<Pieces> {
        let start = if picture_too {
            at.max(0.0)
        } else {
            self.start_point(media, at).await?
        };
        let form = json!({ "start": start, "copy": !picture_too, "audio": track, "codec": codec });
        let begun: Value = self
            .ask("POST", &format!("media/{media}/pieces"), Some(form))
            .await?;
        let (Some(key), Some(list)) = (begun["key"].as_str(), begun["list"].as_str()) else {
            return Err(strange());
        };
        Ok(Pieces {
            key: key.to_owned(),
            list: format!("{}{list}", self.address),
            start,
        })
    }

    /// Waits until there is enough to begin. Apple's players must not get the
    /// list before that: when it comes late, they wait forever without a word.
    pub async fn wait_for_pieces(&self, key: String) -> Result<()> {
        self.tell("GET", &format!("pieces/{key}/list.m3u8"), None)
            .await
    }

    pub async fn end_pieces(&self, key: String) -> Result<()> {
        self.tell("DELETE", &format!("pieces/{key}"), None).await
    }

    pub async fn save_progress(&self, media: i64, position: f64, duration: f64) -> Result<()> {
        let form = json!({ "position": position, "duration": duration });
        self.tell("PUT", &format!("media/{media}/progress"), Some(form))
            .await
    }

    // The network and assistants

    pub async fn network(&self) -> Result<Network> {
        self.get("network").await
    }

    /// Lets one computer join the network, within an hour.
    pub async fn network_key(&self) -> Result<NetworkKey> {
        self.ask("POST", "network/keys", None).await
    }

    pub async fn tokens(&self) -> Result<Vec<Token>> {
        self.get("tokens").await
    }

    /// A token for an assistant. It is only shown this once.
    pub async fn add_token(&self, name: String) -> Result<String> {
        let made: Value = self
            .ask("POST", "tokens", Some(json!({ "name": name })))
            .await?;
        made["token"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(strange)
    }

    pub async fn remove_token(&self, id: i64) -> Result<()> {
        self.tell("DELETE", &format!("tokens/{id}"), None).await
    }
}

impl Server {
    /// "http" becomes "ws", and "https" becomes "wss".
    fn live(&self, path: &str) -> String {
        format!("{}/api/{path}", self.address.replacen("http", "ws", 1))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::HttpError;

    /// Answers with what it was given, and remembers what it was asked.
    #[derive(Default)]
    pub struct Fake {
        answers: Mutex<Vec<HttpResponse>>,
        asked: Mutex<Vec<HttpRequest>>,
    }

    #[async_trait::async_trait]
    impl Http for Fake {
        async fn send(&self, request: HttpRequest) -> std::result::Result<HttpResponse, HttpError> {
            self.asked.lock().unwrap().push(request);
            self.answers
                .lock()
                .unwrap()
                .pop()
                .ok_or(HttpError::NoAnswer)
        }
    }

    fn answer(status: u16, body: &Value, headers: Vec<Header>) -> HttpResponse {
        HttpResponse {
            status,
            headers,
            body: body.to_string().into_bytes(),
        }
    }

    #[test]
    fn what_takes_long_may_take_long() {
        assert_eq!(patience("GET", "devices"), 40);
        assert_eq!(patience("GET", "media/3/info"), 110);
        assert_eq!(patience("GET", "media/3/start?at=20"), 110);
        assert_eq!(patience("GET", "media/3/inside/1?from=0"), 110);
        assert_eq!(patience("GET", "pieces/abc/list.m3u8"), 110);
        assert_eq!(patience("PUT", "media/3/progress"), 40);
        assert_eq!(patience("POST", "key"), 900);
    }

    #[tokio::test]
    async fn signs_in_and_stays_signed_in() {
        let http = Arc::new(Fake::default());
        let server = Server::new("https://home.example.com/".into(), None, http.clone());
        let maya = json!({ "id": 1, "name": "Maya", "is_admin": true });
        *http.answers.lock().unwrap() = vec![
            answer(200, &json!([]), Vec::new()),
            answer(
                200,
                &maya,
                vec![header(
                    "set-cookie",
                    "porchside_session=abc; Path=/; HttpOnly; Secure",
                )],
            ),
            answer(401, &json!({ "error": "That isn't right." }), Vec::new()),
        ];
        // The answers are the same for every password.
        let wrong = server
            .sign_in("Maya".into(), String::new(), "Phone".into())
            .await;
        assert_eq!(
            wrong,
            Err(Problem::Refused {
                status: 401,
                reason: "That isn't right.".into()
            })
        );
        assert_eq!(server.session(), None);
        let user = server
            .sign_in("Maya".into(), String::new(), "Phone".into())
            .await
            .unwrap();
        assert_eq!(user.name, "Maya");
        assert_eq!(server.session().unwrap(), "porchside_session=abc");
        server.devices().await.unwrap();
        let asked = http.asked.lock().unwrap();
        assert_eq!(asked[2].address, "https://home.example.com/api/devices");
        assert_eq!(
            asked[2].headers,
            [header("Cookie", "porchside_session=abc")]
        );
    }

    #[test]
    fn makes_addresses() {
        let server = Server::new(
            "http://nas:8080".into(),
            Some("porchside_session=x".into()),
            Arc::new(Fake::default()),
        );
        assert_eq!(
            server.terminal_address(3, 80, 24),
            "ws://nas:8080/api/devices/3/terminal?cols=80&rows=24"
        );
        assert_eq!(
            server.download_address(3, "/a b&c".into(), true),
            "http://nas:8080/api/devices/3/download?path=%2Fa%20b%26c&show=true"
        );
        assert_eq!(
            server.live_headers()[0],
            header("Origin", "http://nas:8080")
        );
    }

    #[test]
    fn says_what_the_server_says() {
        let server = Server::new("http://nas".into(), None, Arc::new(Fake::default()));
        assert!(server.check(201, Vec::new()).is_ok());
        let problem = server
            .check(409, br#"{"error":"Something is there."}"#.to_vec())
            .unwrap_err();
        assert_eq!(problem.to_string(), "Something is there.");
        let problem = server.check(502, b"<html>".to_vec()).unwrap_err();
        assert_eq!(problem.to_string(), "Something went wrong.");
    }
}
