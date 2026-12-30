//! Uses a real SSH server on this machine. Run it with an account made for it:
//!
//!     PORCHSIDE_TEST_USER=... PORCHSIDE_TEST_PASSWORD=... \
//!         cargo test --test devices -- --ignored

mod common;

use std::time::Duration;

use axum::{
    Router,
    body::{Body, Bytes},
    http::{HeaderMap, Request, StatusCode, header},
};
use common::{PASSWORD, call, server, set_up};
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use porchside::ssh::{Credential, Session, SshError, Target, probe_host_key};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::{Message, client::IntoClientRequest};
use tower::ServiceExt;

const SRT: &str = "1\r\n00:00:01,000 --> 00:00:02,500\r\nBonjour, \u{e9}t\u{e9}\r\n";

struct Person<'a> {
    server: &'a Router,
    cookie: String,
}

impl Person<'_> {
    async fn json(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let (status, body, _) = call(self.server, method, path, &self.cookie, body).await;
        (status, body)
    }

    async fn ok(&self, method: &str, path: &str, body: Value) -> Value {
        let (status, body) = self.json(method, path, body).await;
        assert!(status.is_success(), "{method} {path}: {status} {body}");
        body
    }

    async fn get(&self, path: &str) -> Value {
        self.ok("GET", path, Value::Null).await
    }

    async fn refused(&self, method: &str, path: &str) {
        let (status, body) = self.json(method, path, Value::Null).await;
        assert!(
            matches!(status, StatusCode::FORBIDDEN | StatusCode::NOT_FOUND),
            "{method} {path} should be refused: {status} {body}"
        );
    }

    async fn raw(
        &self,
        method: &str,
        path: &str,
        range: Option<&str>,
        body: Vec<u8>,
    ) -> (StatusCode, HeaderMap, Bytes) {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::COOKIE, &self.cookie);
        if let Some(range) = range {
            request = request.header(header::RANGE, range);
        }
        let request = request.body(Body::from(body)).unwrap();
        let response = self.server.clone().oneshot(request).await.unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, headers, bytes)
    }

    async fn upload(&self, device: i64, path: &str, data: &[u8]) -> StatusCode {
        let path = format!("/api/devices/{device}/upload?path={}", encode(path));
        self.raw("PUT", &path, None, data.to_vec()).await.0
    }
}

/// Needs an SSH server on port 2222 that asks for the password as a question.
#[tokio::test]
#[ignore = "needs an SSH server and a test account"]
async fn a_device_that_asks_questions() {
    let target = Target {
        host: "127.0.0.1".into(),
        port: 2222,
        user: std::env::var("PORCHSIDE_TEST_USER").unwrap(),
    };
    let fingerprint = probe_host_key(&target).await.unwrap();
    let right = Credential::Password(std::env::var("PORCHSIDE_TEST_PASSWORD").unwrap());
    let session = Session::connect(&target, &right, &fingerprint)
        .await
        .unwrap();
    assert_eq!(
        session.run("echo hello").await.unwrap().text.trim(),
        "hello"
    );
    let wrong = Credential::Password("not the password".into());
    let result = Session::connect(&target, &wrong, &fingerprint).await;
    assert!(matches!(result, Err(SshError::AuthRejected)));
}

fn encode(text: &str) -> String {
    text.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

fn names(listing: &Value) -> Vec<&str> {
    listing["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["name"].as_str().unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs an SSH server and a test account"]
async fn a_real_device() {
    let username = std::env::var("PORCHSIDE_TEST_USER").unwrap();
    let password = std::env::var("PORCHSIDE_TEST_PASSWORD").unwrap();
    let server = server();
    let owner = Person {
        server: &server,
        cookie: set_up(&server).await,
    };

    // Adding a device.
    let place = json!({ "host": "127.0.0.1", "port": 22 });
    let found = owner.ok("POST", "/api/devices/probe", place).await;
    let fingerprint = found["fingerprint"].as_str().unwrap().to_owned();
    let form = |name: &str, fingerprint: &str, password: &str| {
        json!({
            "name": name, "host": "127.0.0.1", "port": 22, "username": username,
            "fingerprint": fingerprint, "password": password,
        })
    };
    let other = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    let (status, body) = owner
        .json("POST", "/api/devices", form("Desk", other, &password))
        .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "wrong identity: {body}");
    let wrong = form("Desk", &fingerprint, "not the password");
    let (status, body) = owner.json("POST", "/api/devices", wrong).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "wrong password: {body}");
    let (status, body) = owner
        .json("POST", "/api/devices", form("Desk", &fingerprint, ""))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "no key yet: {body}");

    let desk = owner
        .ok(
            "POST",
            "/api/devices",
            form("Desk", &fingerprint, &password),
        )
        .await;
    assert_eq!(desk["os"], std::env::consts::OS);
    let desk = desk["id"].as_i64().unwrap();
    // The key is there now, so a password is no longer needed.
    let shelf = owner
        .ok("POST", "/api/devices", form("Shelf", &fingerprint, ""))
        .await["id"]
        .as_i64()
        .unwrap();
    let cards = owner.get("/api/devices").await;
    assert_eq!(cards.as_array().unwrap().len(), 2);
    assert_eq!(cards[0]["online"], true);
    println!("added");

    // Files.
    let home = owner.get(&format!("/api/devices/{desk}/files")).await;
    let base = format!("{}/porch test é", home["path"].as_str().unwrap());
    let at = |path: &str| format!("/api/devices/{desk}/files?path={}", encode(path));
    owner.json("DELETE", &at(&base), Value::Null).await;
    let folder = format!("/api/devices/{desk}/folder");
    for path in [
        base.clone(),
        format!("{base}/shared"),
        format!("{base}/films"),
        format!("{base}/copies"),
    ] {
        owner.ok("POST", &folder, json!({ "path": path })).await;
    }
    let data: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 / 3) as u8).collect();
    let file = format!("{base}/shared/big file.bin");
    assert_eq!(owner.upload(desk, &file, &data).await, StatusCode::CREATED);
    assert_eq!(owner.upload(desk, &file, b"x").await, StatusCode::CONFLICT);
    let download = |path: &str| format!("/api/devices/{desk}/download?path={}", encode(path));
    let (status, headers, bytes) = owner.raw("GET", &download(&file), None, vec![]).await;
    assert_eq!(status, StatusCode::OK);
    assert!(bytes == data, "the download matches the upload");
    let disposition = headers[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(disposition.starts_with("attachment"), "{disposition}");
    let (status, headers, bytes) = owner
        .raw(
            "GET",
            &download(&file),
            Some("bytes=1000000-1999999"),
            vec![],
        )
        .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        headers[header::CONTENT_RANGE],
        "bytes 1000000-1999999/3000000"
    );
    assert!(bytes == data[1_000_000..2_000_000]);

    let (status, _, _) = owner
        .raw(
            "PUT",
            &format!(
                "/api/devices/{desk}/upload?replace=true&path={}",
                encode(&file)
            ),
            None,
            b"short".to_vec(),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let listing = owner.get(&at(&format!("{base}/shared"))).await;
    assert_eq!(names(&listing), ["big file.bin"], "no leftovers");
    assert_eq!(listing["entries"][0]["size"], 5);
    owner
        .ok(
            "POST",
            &format!("/api/devices/{desk}/rename"),
            json!({ "from": file, "to": format!("{base}/shared/notes.txt") }),
        )
        .await;
    println!("files work");

    // Someone limited to reading one folder.
    owner
        .ok(
            "POST",
            "/api/users",
            json!({ "name": "Mum", "password": PASSWORD }),
        )
        .await;
    let login = json!({ "name": "Mum", "password": PASSWORD });
    let (_, body, cookie) = call(&server, "POST", "/api/login", "", login).await;
    let mum = Person {
        server: &server,
        cookie: cookie.split(';').next().unwrap().to_owned(),
    };
    let mum_id = body["id"].as_i64().unwrap();
    mum.refused("GET", &at(&base)).await;
    let access = |files: &str, folder: &str| json!({ "files": files, "terminal": false, "folder": format!("{base}/{folder}") });
    let access_path = format!("/api/devices/{desk}/access/{mum_id}");
    owner
        .ok("PUT", &access_path, access("read", "shared"))
        .await;
    let start = mum.get(&format!("/api/devices/{desk}/files")).await;
    assert_eq!(names(&start), ["notes.txt"]);
    assert_eq!(start["parent"], Value::Null);
    assert_eq!(start["writable"], false);
    mum.refused("GET", &at(&base)).await;
    mum.refused("GET", &at(&format!("{base}/shared/../films")))
        .await;
    mum.refused("DELETE", &at(&format!("{base}/shared/notes.txt")))
        .await;
    mum.refused("GET", &format!("/api/devices/{shelf}/files"))
        .await;
    let refused = mum.upload(desk, &format!("{base}/shared/new"), b"x").await;
    assert_eq!(refused, StatusCode::FORBIDDEN);

    // A link must not lead out of that folder, or be followed when deleting.
    let target = Target {
        host: "127.0.0.1".into(),
        port: 22,
        user: username.clone(),
    };
    let login = Credential::Password(password.clone());
    let session = Session::connect(&target, &login, &fingerprint)
        .await
        .unwrap();
    let (films, link) = (format!("{base}/films"), format!("{base}/shared/way out"));
    let keep = format!("{films}/keep.txt");
    assert_eq!(owner.upload(desk, &keep, b"x").await, StatusCode::CREATED);
    owner
        .ok("PUT", &access_path, access("write", "shared"))
        .await;
    make_link(&session, &link, &films).await;
    mum.refused("GET", &at(&link)).await;
    mum.refused("GET", &download(&format!("{link}/keep.txt")))
        .await;
    mum.refused("DELETE", &at(&format!("{link}/keep.txt")))
        .await;
    assert_eq!(names(&owner.get(&at(&link)).await), ["keep.txt"]);
    mum.ok("DELETE", &at(&link), Value::Null).await;
    assert_eq!(names(&owner.get(&at(&films)).await), ["keep.txt"]);
    let outer = format!("{base}/shared/outer");
    owner.ok("POST", &folder, json!({ "path": outer })).await;
    make_link(&session, &format!("{outer}/way out"), &films).await;
    mum.ok("DELETE", &at(&outer), Value::Null).await;
    assert_eq!(names(&owner.get(&at(&films)).await), ["keep.txt"]);
    // It stays there for the next part, which must not copy it.
    make_link(&session, &link, &films).await;
    println!("limits hold");

    // Copying between devices.
    for expected in ["shared", "shared (2)"] {
        let copy = json!({
            "from_device": desk, "paths": [format!("{base}/shared")],
            "to_device": shelf, "to_folder": format!("{base}/copies"),
        });
        owner.ok("POST", "/api/copies", copy).await;
        let mut copies = Value::Null;
        for _ in 0..100 {
            copies = owner.get("/api/copies").await;
            if copies[0]["stage"] != "running" {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        assert_eq!(copies[0]["stage"], "done", "{copies}");
        assert_eq!(copies[0]["copied"], 5);
        let copied = owner.get(&at(&format!("{base}/copies/{expected}"))).await;
        assert_eq!(names(&copied), ["notes.txt"]);
    }

    // Whole folders come as one ZIP file, which this system has to understand.
    if cfg!(unix) {
        let locked = format!("echo x > '{base}/shared/locked' && chmod 0 '{base}/shared/locked'");
        assert_eq!(session.run(&locked).await.unwrap().code, Some(0));
    }
    let archive = |path: &str, names: &str| {
        let (path, names) = (encode(path), encode(names));
        format!("/api/devices/{desk}/archive?folder={path}&names={names}")
    };
    let (status, headers, zip) = owner
        .raw("GET", &archive(&base, "shared/films"), None, vec![])
        .await;
    assert_eq!(status, StatusCode::OK);
    let disposition = headers[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(
        disposition.ends_with("porch%20test%20%C3%A9.zip"),
        "{disposition}"
    );
    let saved = format!("{base}/all.zip");
    assert_eq!(owner.upload(desk, &saved, &zip).await, StatusCode::CREATED);
    for (index, command) in unpackers().iter().enumerate() {
        let out = format!("{base}/out {index}");
        owner.ok("POST", &folder, json!({ "path": out })).await;
        let command = command
            .replace("ZIP", &local(&saved))
            .replace("OUT", &local(&out));
        let output = session.run(&command).await.unwrap();
        assert_eq!(output.code, Some(0), "{command}: {}", output.text);
        let top = owner.get(&at(&out)).await;
        assert_eq!(names(&top), ["films", "shared", "Not in this download.txt"]);
        let shared = owner.get(&at(&format!("{out}/shared"))).await;
        assert_eq!(names(&shared), ["notes.txt"], "{command}");
        let read = async |path: &str| {
            let path = download(&format!("{out}/{path}"));
            let (_, _, bytes) = owner.raw("GET", &path, None, vec![]).await;
            String::from_utf8(bytes.into()).unwrap()
        };
        assert_eq!(read("shared/notes.txt").await, "short");
        assert_eq!(read("films/keep.txt").await, "x");
        let missing = read("Not in this download.txt").await;
        assert!(missing.contains("shared/way out: a link"), "{missing}");
        assert_eq!(missing.contains("shared/locked"), cfg!(unix), "{missing}");
    }
    mum.refused("GET", &archive(&base, "shared")).await;
    mum.refused("GET", &archive(&format!("{base}/shared"), "way out"))
        .await;
    println!("folders can be downloaded");

    owner.ok("DELETE", &at(&link), Value::Null).await;
    let inside = json!({
        "from_device": desk, "paths": [base], "to_device": desk,
        "to_folder": format!("{base}/copies"),
    });
    let (status, _) = owner.json("POST", "/api/copies", inside).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    println!("copying works");

    // Movies. Not a real video, because this only checks finding and sending.
    for (name, content) in [
        ("Quiet.Harbour.2019.1080p.mp4", data.as_slice()),
        ("Quiet.Harbour.2019.1080p.fr.srt", SRT.as_bytes()),
        ("Quiet.Harbour.2019.1080p.jpg", b"picture"),
        ("Tide S01E02.mkv", b"episode"),
    ] {
        let path = format!("{films}/{name}");
        assert_eq!(
            owner.upload(desk, &path, content).await,
            StatusCode::CREATED
        );
    }
    let library = json!({ "device_id": desk, "path": films, "name": "", "kind": "movies" });
    let library = owner.ok("POST", "/api/libraries", library).await;
    assert_eq!(
        (&library["items"], &library["name"]),
        (&json!(2), &json!("films"))
    );
    let library = library["id"].as_i64().unwrap();
    let items = owner.get("/api/media").await;
    assert_eq!(items[0]["title"], "Quiet Harbour");
    assert_eq!(items[0]["year"], 2019);
    assert_eq!(items[0]["poster"], true);
    assert_eq!(items[1]["season"], 1);
    let film = format!("/api/media/{}", items[0]["id"]);
    let texts = owner.get(&format!("{film}/subtitles")).await;
    assert_eq!(texts[0]["label"], "French");
    let text = format!("{film}/subtitles/{}?shift=-500", texts[0]["id"]);
    let (_, headers, bytes) = owner.raw("GET", &text, None, vec![]).await;
    assert_eq!(headers[header::CONTENT_TYPE], "text/vtt; charset=utf-8");
    assert_eq!(
        std::str::from_utf8(&bytes).unwrap(),
        "WEBVTT\n\n00:00:00.500 --> 00:00:02.000\nBonjour, été\n"
    );
    let watched = json!({ "position": 61.5, "duration": 5400 });
    owner.ok("PUT", &format!("{film}/progress"), watched).await;
    owner
        .ok(
            "POST",
            &format!("/api/libraries/{library}/scan"),
            Value::Null,
        )
        .await;
    assert_eq!(owner.get("/api/media").await[0]["position"], 61.5);

    // Watching something shared doesn't open the rest of the device.
    let nothing = json!({ "files": "none", "terminal": false });
    owner.ok("PUT", &access_path, nothing).await;
    let stream = format!("{film}/stream");
    mum.refused("GET", &stream).await;
    assert_eq!(mum.get("/api/media").await, json!([]));
    let sharing = json!({ "everyone": false, "people": [mum_id] });
    owner
        .ok("PUT", &format!("/api/libraries/{library}/sharing"), sharing)
        .await;
    let (status, headers, bytes) = mum.raw("GET", &stream, Some("bytes=-1000"), vec![]).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(headers[header::CONTENT_TYPE], "video/mp4");
    assert!(bytes == data[data.len() - 1000..]);
    mum.refused("GET", &download(&format!("{films}/Tide S01E02.mkv")))
        .await;
    assert_eq!(mum.get("/api/devices").await, json!([]));
    println!("movies work");

    assistant(&server, &owner, desk, &format!("{base}/shared/notes.txt")).await;
    println!("the assistant works");
    terminal(&server, &owner, &mum, desk).await;
    println!("the terminal works");

    owner.ok("DELETE", &at(&base), Value::Null).await;
    owner.refused("GET", &at(&base)).await;

    // Both entries are the same account, so its key is replaced once.
    let replaced = owner.ok("POST", "/api/key", Value::Null).await;
    assert_eq!(replaced, json!({ "devices": 1, "old_key_left_on": [] }));
    let removed = owner
        .ok("DELETE", &format!("/api/devices/{desk}"), Value::Null)
        .await;
    assert_eq!(removed["key_removed"], true);
    assert_eq!(owner.get("/api/media").await, json!([]));
    // The other entry still works, with the new key.
    owner.get(&format!("/api/devices/{shelf}/files")).await;
    let removed = owner
        .ok("DELETE", &format!("/api/devices/{shelf}"), Value::Null)
        .await;
    assert_eq!(removed["key_removed"], true);
    let (status, body) = owner
        .json("POST", "/api/devices", form("Desk", &fingerprint, ""))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "the key is gone: {body}");
    println!("keys work");
}

/// How a path is written on the device itself.
fn local(path: &str) -> String {
    if cfg!(windows) {
        path.trim_start_matches('/').replace('/', "\\")
    } else {
        path.to_owned()
    }
}

/// What people unpack a ZIP file with, and programs that do it while it arrives.
fn unpackers() -> &'static [&'static str] {
    if cfg!(windows) {
        &[
            "powershell -NoProfile -Command \"Expand-Archive -LiteralPath 'ZIP' -DestinationPath 'OUT'\"",
            "tar -xf \"ZIP\" -C \"OUT\"",
            "tar -xf - -C \"OUT\" < \"ZIP\"",
        ]
    } else if cfg!(target_os = "macos") {
        &[
            "ditto -x -k 'ZIP' 'OUT'",
            "unzip -q 'ZIP' -d 'OUT'",
            "cat 'ZIP' | tar -xf - -C 'OUT'",
        ]
    } else {
        &[
            "unzip -q 'ZIP' -d 'OUT'",
            "python3 -m zipfile -e 'ZIP' 'OUT'",
        ]
    }
}

/// Makes a folder on the device that is really a link to another one.
async fn make_link(session: &Session, link: &str, folder: &str) {
    if cfg!(windows) {
        let command = format!("mklink /J \"{}\" \"{}\"", local(link), local(folder));
        let output = session.run(&command).await.unwrap();
        assert_eq!(output.code, Some(0), "{}", output.text);
        return;
    }
    // OpenSSH reads these two the other way round from the standard.
    let sftp = session.files().await.unwrap();
    sftp.symlink(folder, link).await.unwrap();
}

async fn assistant(server: &Router, owner: &Person<'_>, device: i64, path: &str) {
    let ask = async |token: &str, method: &str, params: Value| {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let request = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header(header::HOST, "home.example.com")
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header("mcp-protocol-version", "2025-06-18")
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = server.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let body: Value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|_| json!(String::from_utf8_lossy(&bytes)));
        (status, body)
    };
    let (status, _) = ask("wrong", "tools/list", json!({})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let new = owner
        .ok("POST", "/api/tokens", json!({ "name": "Laptop" }))
        .await;
    let token = new["token"].as_str().unwrap();
    let hello = json!({
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": { "name": "test", "version": "1" },
    });
    let (_, body) = ask(token, "initialize", hello).await;
    assert_eq!(body["result"]["serverInfo"]["name"], "porchside", "{body}");
    let (_, body) = ask(token, "tools/list", json!({})).await;
    let tools = body["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4, "{body}");
    for tool in tools {
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{tool}");
    }
    let read = json!({
        "name": "read_file", "arguments": { "device_id": device, "path": path },
    });
    let (_, body) = ask(token, "tools/call", read).await;
    let text = body["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains(r#""text":"short""#), "{body}");

    let tokens = owner.get("/api/tokens").await;
    owner
        .ok(
            "DELETE",
            &format!("/api/tokens/{}", tokens[0]["id"]),
            Value::Null,
        )
        .await;
    let (status, _) = ask(token, "tools/list", json!({})).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

async fn terminal(server: &Router, owner: &Person<'_>, mum: &Person<'_>, device: i64) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = server.clone();
    tokio::spawn(async move { axum::serve(listener, app).await });
    let connect = async |cookie: &str, origin: String| {
        let url = format!("ws://{address}/api/devices/{device}/terminal?cols=100&rows=30");
        let mut request = url.into_client_request().unwrap();
        let headers = request.headers_mut();
        headers.insert(header::COOKIE, cookie.parse().unwrap());
        headers.insert(header::ORIGIN, origin.parse().unwrap());
        tokio_tungstenite::connect_async(request).await
    };
    let here = format!("http://{address}");
    assert!(connect(&mum.cookie, here.clone()).await.is_err());
    let elsewhere = "https://evil.example".to_owned();
    assert!(connect(&owner.cookie, elsewhere).await.is_err());

    let (mut socket, _) = connect(&owner.cookie, here.clone()).await.unwrap();
    let size = json!({ "cols": 120, "rows": 40 }).to_string();
    socket.send(Message::text(size)).await.unwrap();
    // The answer isn't part of what is typed, so finding it means it ran.
    let sum = if cfg!(windows) {
        "set /a 123*1000+456\r"
    } else {
        "echo $((123*1000+456))\r"
    };
    socket.send(Message::binary(sum)).await.unwrap();
    let mut shown = String::new();
    let waiting = async {
        while let Some(Ok(message)) = socket.next().await {
            shown.push_str(&String::from_utf8_lossy(&message.into_data()));
            if shown.contains("123456") {
                return true;
            }
        }
        false
    };
    let answered = tokio::time::timeout(Duration::from_secs(30), waiting).await;
    assert_eq!(answered, Ok(true), "the terminal showed: {shown:?}");

    // Signing out also closes the terminals that were open in that browser.
    let login = json!({ "name": "Owner", "password": PASSWORD });
    let (_, _, cookie) = call(server, "POST", "/api/login", "", login).await;
    let cookie = cookie.split(';').next().unwrap();
    let (mut socket, _) = connect(cookie, here).await.unwrap();
    let first = tokio::time::timeout(Duration::from_secs(30), socket.next()).await;
    assert!(
        matches!(first, Ok(Some(Ok(Message::Binary(_))))),
        "the terminal should be open first: {first:?}"
    );
    call(server, "POST", "/api/logout", cookie, Value::Null).await;
    let closing = async {
        while let Some(Ok(message)) = socket.next().await {
            if message.is_close() {
                break;
            }
        }
    };
    let closed = tokio::time::timeout(Duration::from_secs(30), closing).await;
    assert!(closed.is_ok(), "the terminal stayed open after signing out");
}
