//! Looks at a real screen on this machine and types on it. It needs an SSH
//! server, and screen sharing that is turned on for the same account:
//!
//!     PORCHSIDE_TEST_USER=... PORCHSIDE_TEST_PASSWORD=... PORCHSIDE_SCREEN_PORT=5900 \
//!         cargo test --test screens -- --ignored

mod common;

use std::time::{Duration, Instant};

use axum::http::{StatusCode, header};
use common::{call, server, set_up};
use futures_util::{SinkExt, StreamExt};
use image::{GenericImage, RgbImage};
use serde_json::{Value, json};
use tokio::{net::TcpStream, time::timeout};
use tokio_tungstenite::{
    MaybeTlsStream, WebSocketStream,
    tungstenite::{Message, client::IntoClientRequest},
};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} isn't set"))
}

struct Viewer {
    socket: Socket,
    picture: RgbImage,
    pictures: usize,
    bytes: usize,
    pointers: usize,
    copied: Option<String>,
    ended: Option<Value>,
}

impl Viewer {
    async fn say(&mut self, what: Value) {
        self.socket
            .send(Message::text(what.to_string()))
            .await
            .unwrap();
    }

    async fn key(&mut self, code: &str, key: &str, down: bool) {
        self.say(json!({ "type": "key", "code": code, "key": key, "down": down }))
            .await;
    }

    async fn write(&mut self, text: &str) {
        self.say(json!({ "type": "text", "text": text })).await;
        self.press("Enter", "Enter").await;
        self.watch(Duration::from_secs(5)).await;
    }

    async fn press(&mut self, code: &str, key: &str) {
        self.key(code, key, true).await;
        self.key(code, key, false).await;
    }

    /// Follows what happens for a while, like a person who only watches.
    async fn watch(&mut self, time: Duration) {
        let _ = timeout(time, async {
            while self.ended.is_none() {
                self.next().await;
            }
        })
        .await;
    }

    async fn next(&mut self) {
        match self.socket.next().await {
            Some(Ok(Message::Text(text))) => {
                let told: Value = serde_json::from_str(&text).unwrap();
                match told["type"].as_str().unwrap() {
                    "size" => {
                        println!("size: {told}");
                        let side = |name: &str| told[name].as_u64().unwrap() as u32;
                        self.picture = RgbImage::new(side("width"), side("height"));
                    }
                    "cursor" => self.pointers += 1,
                    "ended" => self.ended = Some(told),
                    "copied" => self.copied = told["text"].as_str().map(str::to_owned),
                    other => panic!("nobody knows {other}"),
                }
            }
            Some(Ok(Message::Binary(data))) => {
                self.bytes += data.len();
                let mut rest = &data[..];
                while !rest.is_empty() {
                    let place = |at: usize| u32::from(u16::from_be_bytes([rest[at], rest[at + 1]]));
                    let [x, y, width, height] = [place(0), place(2), place(4), place(6)];
                    let length = u32::from_be_bytes(rest[8..12].try_into().unwrap()) as usize;
                    let part = image::load_from_memory(&rest[12..12 + length]).unwrap();
                    assert_eq!((part.width(), part.height()), (width, height));
                    self.picture.copy_from(&part.to_rgb8(), x, y).unwrap();
                    rest = &rest[12 + length..];
                }
                self.pictures += 1;
                self.say(json!({ "type": "drawn" })).await;
            }
            Some(Ok(_)) => {}
            _ => {
                self.ended.get_or_insert(Value::Null);
            }
        }
    }

    fn save(&self, name: &str) {
        println!(
            "{name}: {} pictures, {} KB, {} pointers",
            self.pictures,
            self.bytes / 1024,
            self.pointers
        );
        if let Ok(folder) = std::env::var("PORCHSIDE_PICTURES") {
            std::fs::create_dir_all(&folder).unwrap();
            self.picture.save(format!("{folder}/{name}.png")).unwrap();
        }
    }

    /// How many different colours there are, to tell an empty screen.
    fn colours(&self) -> usize {
        let all: std::collections::HashSet<_> = self.picture.pixels().step_by(7).collect();
        all.len()
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs screen sharing, an SSH server and a test account"]
async fn a_real_screen() {
    let filter = tracing_subscriber::EnvFilter::from_default_env();
    tracing_subscriber::fmt().with_env_filter(filter).init();
    let (username, password) = (env("PORCHSIDE_TEST_USER"), env("PORCHSIDE_TEST_PASSWORD"));
    let screen_password =
        std::env::var("PORCHSIDE_SCREEN_PASSWORD").unwrap_or_else(|_| password.clone());
    let port: u16 = env("PORCHSIDE_SCREEN_PORT").parse().unwrap();
    let server = server();
    let cookie = set_up(&server).await;
    let ask = async |method: &str, path: &str, body: Value| {
        let (status, body, _) = call(&server, method, path, &cookie, body).await;
        assert!(status.is_success(), "{method} {path}: {status} {body}");
        body
    };
    let place = json!({ "host": "127.0.0.1", "port": 22 });
    let found = ask("POST", "/api/devices/probe", place).await;
    let form = json!({
        "name": "Desk", "host": "127.0.0.1", "port": 22, "username": username,
        "fingerprint": found["fingerprint"], "password": password,
    });
    let device = ask("POST", "/api/devices", form).await["id"]
        .as_i64()
        .unwrap();
    let ways = ask("GET", &format!("/api/devices/{device}/screen"), Value::Null).await;
    println!("{ways}");
    let way = ways["ways"].as_array().unwrap().iter();
    let way = way.clone().find(|way| way["port"] == port);
    let way = way.expect("the screen should be found").clone();

    // Someone else needs to be allowed first.
    let person = json!({ "name": "Sam", "password": common::PASSWORD, "is_admin": false });
    let sam = ask("POST", "/api/users", person.clone()).await["id"]
        .as_i64()
        .unwrap();
    let (_, _, their) = call(&server, "POST", "/api/login", "", person).await;
    let their = their.split(';').next().unwrap().to_owned();
    let access = format!("/api/devices/{device}/access/{sam}");
    let path = format!("/api/devices/{device}/screen");
    let all_but = json!({ "files": "write", "terminal": true });
    ask("PUT", &access, all_but).await;
    let (status, _, _) = call(&server, "GET", &path, &their, Value::Null).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    ask(
        "PUT",
        &access,
        json!({ "files": "none", "terminal": false, "screen": true }),
    )
    .await;
    let (status, _, _) = call(&server, "GET", &path, &their, Value::Null).await;
    assert_eq!(status, StatusCode::OK);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = server.clone();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let connect = async |port: u16, origin: &str, password: &str| {
        let url = format!("ws://{address}/api/devices/{device}/screen/open?port={port}");
        let mut request = url.into_client_request().unwrap();
        let headers = request.headers_mut();
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        headers.insert(header::ORIGIN, origin.parse().unwrap());
        let (socket, _) = tokio_tungstenite::connect_async(request).await.ok()?;
        let mut viewer = Viewer {
            socket,
            picture: RgbImage::new(1, 1),
            pictures: 0,
            bytes: 0,
            pointers: 0,
            copied: None,
            ended: None,
        };
        viewer
            .say(json!({
                "username": username, "password": password, "width": 1280, "height": 800,
            }))
            .await;
        Some(viewer)
    };
    let here = format!("http://{address}");
    let right = screen_password.as_str();
    assert!(connect(port, "https://evil.example", right).await.is_none());
    assert!(connect(22, &here, right).await.is_none());

    // Some only ask once the picture is there, inside of it.
    let later = std::env::var("PORCHSIDE_ASKS_LATER").is_ok();
    if way["needs"] != "nothing" && !later {
        let mut viewer = connect(port, &here, "wrong").await.unwrap();
        viewer.watch(Duration::from_secs(40)).await;
        let ended = viewer.ended.expect("a wrong password should be refused");
        println!("a wrong password: {ended}");
        assert_eq!(ended["sign_in"], true, "{ended}");
    }

    let start = Instant::now();
    let mut viewer = connect(port, &here, right).await.unwrap();
    while viewer.pictures == 0 && viewer.ended.is_none() {
        let next = timeout(Duration::from_secs(40), viewer.next()).await;
        assert!(next.is_ok(), "there should be a picture");
    }
    println!("the first picture took {:?}", start.elapsed());
    viewer.watch(Duration::from_secs(20)).await;
    viewer.save("1-start");
    assert!(viewer.ended.is_none(), "it ended: {:?}", viewer.ended);
    assert!(viewer.colours() > 1, "the screen should not be empty");

    // Whatever is typed has to end up in a file on the device.
    let (x, y) = (viewer.picture.width() / 2, viewer.picture.height() / 2);
    for buttons in [0, 1, 0] {
        viewer
            .say(json!({ "type": "pointer", "x": x, "y": y, "buttons": buttons }))
            .await;
    }
    viewer.watch(Duration::from_secs(1)).await;
    if cfg!(windows) {
        viewer.key("MetaLeft", "Meta", true).await;
        viewer.press("KeyR", "r").await;
        viewer.key("MetaLeft", "Meta", false).await;
        viewer.watch(Duration::from_secs(4)).await;
        viewer.save("2-run");
        viewer
            .say(json!({ "type": "text", "text": "cmd /k cd %USERPROFILE%\n" }))
            .await;
        viewer.watch(Duration::from_secs(4)).await;
    }
    // GNOME, KDE and older versions of xrdp only know the letters of the
    // keyboard that is set there, which is an American one.
    let name = if later || std::env::var("PORCHSIDE_PLAIN_LETTERS").is_ok() {
        "typed-1.txt"
    } else {
        "typed-été-1.txt"
    };
    // One part as keys, with one that needs Shift, and one as text.
    for letter in "echo hello >".chars() {
        let code = match letter {
            ' ' => "Space".to_owned(),
            '>' => "Period".to_owned(),
            letter => format!("Key{}", letter.to_ascii_uppercase()),
        };
        let shift = letter == '>';
        if shift {
            viewer.key("ShiftLeft", "Shift", true).await;
        }
        viewer.press(&code, &letter.to_string()).await;
        if shift {
            viewer.key("ShiftLeft", "Shift", false).await;
        }
    }
    viewer
        .say(json!({ "type": "text", "text": format!(" {name}") }))
        .await;
    viewer.press("Enter", "Enter").await;
    viewer.watch(Duration::from_secs(5)).await;
    viewer.save("3-typed");

    let path = format!("/api/devices/{device}/files");
    let files = ask("GET", &path, Value::Null).await;
    let names: Vec<_> = files["entries"].as_array().unwrap().iter().collect();
    let typed = names.iter().any(|entry| entry["name"] == name);
    assert!(typed, "{name} should be there: {files}");
    println!("what was typed arrived");

    // What is copied on one side can be pasted on the other.
    let (copy, paste) = match std::env::consts::OS {
        "windows" => ("clip", "powershell -c Get-Clipboard"),
        "macos" => ("pbcopy", "pbpaste"),
        _ => (
            "xclip -selection clipboard",
            "xclip -o -selection clipboard",
        ),
    };
    viewer.write(&format!("echo from there| {copy}")).await;
    if cfg!(target_os = "macos") {
        // Porchside only looks after these keys, and nothing is selected here.
        viewer.key("MetaLeft", "Meta", true).await;
        viewer.press("KeyC", "c").await;
        viewer.key("MetaLeft", "Meta", false).await;
    }
    viewer.watch(Duration::from_secs(3)).await;
    let copied = viewer.copied.as_deref().map(str::trim);
    assert_eq!(copied, Some("from there"));
    viewer
        .say(json!({ "type": "copied", "text": "from here" }))
        .await;
    viewer.write(&format!("{paste} > pasted.txt")).await;
    viewer.watch(Duration::from_secs(5)).await;
    viewer.save("4-pasted");
    let home = files["path"].as_str().unwrap();
    let path = format!("/api/devices/{device}/download?path={home}/pasted.txt");
    let request = axum::http::Request::get(path).header(header::COOKIE, &cookie);
    let request = request.body(axum::body::Body::empty()).unwrap();
    let response = tower::ServiceExt::oneshot(server.clone(), request)
        .await
        .unwrap();
    let bytes = http_body_util::BodyExt::collect(response.into_body())
        .await
        .unwrap()
        .to_bytes();
    let pasted: String = String::from_utf8_lossy(&bytes).replace('\0', "");
    assert!(pasted.contains("from here"), "{pasted:?}");
    println!("both clipboards arrived");
}
