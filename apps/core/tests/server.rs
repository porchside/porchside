//! Uses a real Porchside, with a real computer behind it, the way the apps do.
//! It needs `PORCHSIDE_BIN`, the server's program, and an account on this computer
//! that accepts `PORCHSIDE_TEST_PASSWORD` over SSH and has films in ~/Movies.

use std::{
    collections::HashMap,
    hash::{BuildHasher, RandomState},
    path::PathBuf,
    sync::{Arc, LazyLock},
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use porchside_core::*;
use tokio::{
    process::{Child, Command},
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{Message, client::IntoClientRequest},
};

struct Client(reqwest::Client);

impl Client {
    fn new() -> Arc<Self> {
        let none = reqwest::redirect::Policy::none();
        Arc::new(Self(
            reqwest::Client::builder().redirect(none).build().unwrap(),
        ))
    }
}

#[async_trait::async_trait]
impl Http for Client {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
        let method = request.method.parse().unwrap();
        let mut asked = self.0.request(method, &request.address);
        for header in request.headers {
            asked = asked.header(header.name, header.value);
        }
        if let Some(body) = request.body {
            asked = asked.body(body);
        }
        let answer = asked.send().await.map_err(|_| HttpError::NoAnswer)?;
        Ok(HttpResponse {
            status: answer.status().as_u16(),
            headers: answer
                .headers()
                .iter()
                .map(|(name, value)| Header {
                    name: name.to_string(),
                    value: value.to_str().unwrap_or("").to_owned(),
                })
                .collect(),
            body: answer
                .bytes()
                .await
                .map_err(|_| HttpError::NoAnswer)?
                .to_vec(),
        })
    }
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is missing"))
}

const CODE: &str = "only-for-this-test";
static PASSWORD: LazyLock<String> = LazyLock::new(made_up);

/// A password that is different each time.
fn made_up() -> String {
    format!("{:020}", RandomState::new().hash_one(()))
}

struct Running {
    _server: Child,
    folder: PathBuf,
    address: String,
}

fn start(port: u16) -> Running {
    let folder = std::env::temp_dir().join(format!("porchside-core-{port}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let server = Command::new(env("PORCHSIDE_BIN"))
        .env("PORCHSIDE_DATA", &folder)
        .env("PORCHSIDE_LISTEN", format!("127.0.0.1:{port}"))
        .env("PORCHSIDE_SETUP_CODE", CODE)
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    Running {
        _server: server,
        folder,
        address: format!("127.0.0.1:{port}"),
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn found(running: &Running) -> Found {
    for _ in 0..100 {
        match find_server(running.address.clone(), Client::new()).await {
            Ok(found) => return found,
            Err(_) => sleep(Duration::from_millis(100)).await,
        }
    }
    panic!("the server never answered");
}

/// Signs up, and adds this computer.
async fn set_up(running: &Running) -> (Arc<Server>, Device) {
    let found = found(running).await;
    assert!(found.status.setup_needed);
    let server = Server::new(found.address, None, Client::new());
    let maya = server
        .set_up(CODE.into(), "Maya".into(), PASSWORD.clone(), "Test".into())
        .await
        .unwrap();
    assert!(maya.is_admin);
    let identity = server.look_at_host("127.0.0.1".into(), 22).await.unwrap();
    assert!(identity.fingerprint.starts_with("SHA256:"));
    let device = server
        .add_device(NewDevice {
            name: "Attic".into(),
            host: "127.0.0.1".into(),
            port: 22,
            username: env("PORCHSIDE_TEST_USER"),
            fingerprint: identity.fingerprint,
            password: env("PORCHSIDE_TEST_PASSWORD"),
        })
        .await
        .unwrap();
    (server, device)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a server"]
async fn accounts_and_devices() {
    let running = start(18081);
    let (server, device) = set_up(&running).await;
    assert_eq!(device.os, "linux");
    server
        .edit_device(device.id, "Attic".into(), "mini".into(), "Home".into())
        .await
        .unwrap();
    let devices = server.devices().await.unwrap();
    assert_eq!(
        (devices[0].icon.as_str(), devices[0].online),
        ("mini", true)
    );

    // Someone else, who may only look at one folder.
    let robin = server
        .add_person("Robin".into(), PASSWORD.clone(), false)
        .await
        .unwrap();
    let mut access = server.device_access(device.id).await.unwrap().remove(0);
    assert_eq!(access.access.files, FileAccess::Nothing);
    access.access.files = FileAccess::Read;
    server
        .set_device_access(device.id, robin.id, access.access.clone())
        .await
        .unwrap();
    let theirs = Server::new(server.address(), None, Client::new());
    let wrong = theirs
        .sign_in("Robin".into(), made_up(), String::new())
        .await;
    assert!(matches!(wrong, Err(Problem::Refused { status: 401, .. })));
    theirs
        .sign_in("Robin".into(), PASSWORD.clone(), "Robin's phone".into())
        .await
        .unwrap();
    assert_eq!(theirs.devices().await.unwrap()[0].access, access.access);
    assert!(theirs.people().await.is_err());

    // The app starts again, with what it kept.
    let again = Server::new(server.address(), theirs.session(), Client::new());
    assert_eq!(again.status().await.unwrap().user, Some(robin.clone()));
    server.remove_person(robin.id).await.unwrap();
    assert!(matches!(
        again.devices().await,
        Err(Problem::SignedOut { .. })
    ));

    // A TV asks with a code, and a phone reads a picture.
    let tv = Server::new(server.address(), None, Client::new());
    let code = tv.ask_for_code("Living room TV".into()).await.unwrap();
    assert!(code.page.ends_with(&format!("/link#{}", code.code)));
    assert_eq!(tv.finish_code(code.secret.clone()).await.unwrap(), None);
    let asking = server.look_at_code(code.code.clone()).await.unwrap();
    assert_eq!(asking.name, "Living room TV");
    server.answer_code(code.code, true).await.unwrap();
    assert_eq!(
        tv.finish_code(code.secret).await.unwrap().unwrap().name,
        "Maya"
    );
    assert_eq!(tv.devices().await.unwrap().len(), 1);
    assert!(server.offer().await.unwrap().squares.len() > 20);
    let places = server.places().await.unwrap();
    assert_eq!(places.iter().filter(|place| place.here).count(), 1);
    let place = places
        .iter()
        .find(|place| place.name == "Living room TV")
        .unwrap();
    server.sign_out_place(place.id).await.unwrap();
    assert!(tv.devices().await.is_err());

    let token = server.add_token("Assistant".into()).await.unwrap();
    assert!(token.len() > 20);
    let id = server.tokens().await.unwrap()[0].id;
    server.remove_token(id).await.unwrap();
    assert!(!server.network().await.unwrap().enabled);

    server
        .change_password(PASSWORD.clone(), made_up())
        .await
        .unwrap();
    assert!(server.devices().await.is_ok());
    assert!(server.remove_device(device.id).await.unwrap());
    server.sign_out().await.unwrap();
    assert_eq!(server.session(), None);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a server"]
async fn files() {
    let running = start(18082);
    let (server, device) = set_up(&running).await;
    let home = server.files(device.id, String::new()).await.unwrap();
    assert!(home.writable);
    let folder = join_path(home.path.clone(), "core & test".into());
    let _ = server.delete_file(device.id, folder.clone()).await;
    server.new_folder(device.id, folder.clone()).await.unwrap();

    let client = reqwest::Client::new();
    let headers = |mut request: reqwest::RequestBuilder| {
        for header in server.headers() {
            request = request.header(header.name, header.value);
        }
        request
    };
    let path = join_path(folder.clone(), "50% #1.txt".into());
    let send = async |replace: bool| {
        let address = server.upload_address(device.id, path.clone(), replace);
        let answer = headers(client.put(address))
            .body("Hello")
            .send()
            .await
            .unwrap();
        server.check(
            answer.status().as_u16(),
            answer.bytes().await.unwrap().to_vec(),
        )
    };
    send(false).await.unwrap();
    assert!(matches!(
        send(false).await,
        Err(Problem::Refused { status: 409, .. })
    ));
    send(true).await.unwrap();
    let address = server.download_address(device.id, path.clone(), false);
    let answer = headers(client.get(address)).send().await.unwrap();
    assert_eq!(answer.text().await.unwrap(), "Hello");

    let copy = server
        .copy(device.id, vec![path.clone()], device.id, home.path.clone())
        .await
        .unwrap();
    let mut stage = copy.stage;
    for _ in 0..50 {
        if stage != CopyStage::Running {
            break;
        }
        sleep(Duration::from_millis(100)).await;
        let copies = server.copies().await.unwrap();
        stage = copies.iter().find(|one| one.id == copy.id).unwrap().stage;
    }
    assert_eq!(stage, CopyStage::Done);
    let moved = join_path(home.path.clone(), "moved.txt".into());
    server
        .move_file(
            device.id,
            join_path(home.path.clone(), "50% #1.txt".into()),
            moved.clone(),
        )
        .await
        .unwrap();
    let names = |listing: Listing| -> Vec<String> {
        listing
            .entries
            .into_iter()
            .map(|entry| entry.name)
            .collect()
    };
    let listing = names(server.files(device.id, home.path.clone()).await.unwrap());
    assert!(listing.contains(&"moved.txt".to_owned()));
    let archive = server.archive_address(
        device.id,
        home.path.clone(),
        vec!["moved.txt".into(), "core & test".into()],
    );
    let answer = headers(client.get(archive)).send().await.unwrap();
    assert!(answer.bytes().await.unwrap().starts_with(b"PK"));
    server.delete_file(device.id, moved).await.unwrap();
    server.delete_file(device.id, folder).await.unwrap();
}

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn connect(server: &Server, address: String) -> Socket {
    let mut request = address.into_client_request().unwrap();
    for header in server.live_headers() {
        let name: reqwest::header::HeaderName = header.name.parse().unwrap();
        request
            .headers_mut()
            .insert(name, header.value.parse().unwrap());
    }
    connect_async(request).await.unwrap().0
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a server"]
async fn a_terminal() {
    let running = start(18083);
    let (server, device) = set_up(&running).await;
    let terminal = Terminal::new(60, 12);
    let mut socket = connect(&server, server.terminal_address(device.id, 60, 12)).await;
    let resize = terminal.resize(70, 15);
    socket.send(Message::text(resize)).await.unwrap();
    let command = "stty size; printf '\\033[32mgr\\145en\\033[0m\\n'\n";
    let typed = terminal.typed(command.into(), Held::default());
    socket.send(Message::binary(typed)).await.unwrap();
    let work = async {
        while let Some(Ok(message)) = socket.next().await {
            if let Message::Binary(bytes) = message {
                let reply = terminal.feed(bytes.to_vec());
                if !reply.is_empty() {
                    socket.send(Message::binary(reply)).await.unwrap();
                }
            }
            let runs: Vec<Run> = terminal
                .sheet()
                .rows
                .into_iter()
                .flat_map(|row| row.runs)
                .collect();
            let has = |text: &str| runs.iter().find(|run| run.text.trim() == text);
            if let (Some(_), Some(green)) = (has("15 70"), has("green")) {
                assert_ne!(green.ink, runs[0].ink ^ 1);
                return true;
            }
        }
        false
    };
    let done = timeout(Duration::from_secs(20), work).await;
    assert_eq!(done, Ok(true), "{:#?}", terminal.sheet().rows);
    assert!(server.why_no_terminal(999).await.len() > 10);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a server"]
async fn films() {
    let running = start(18084);
    let (server, device) = set_up(&running).await;
    let home = server.files(device.id, String::new()).await.unwrap().path;
    let library = server
        .add_library(
            device.id,
            join_path(home.clone(), "Movies".into()),
            "Films".into(),
            LibraryKind::Movies,
        )
        .await
        .unwrap();
    server
        .add_library(
            device.id,
            join_path(home, "Shows".into()),
            "Shows".into(),
            LibraryKind::Shows,
        )
        .await
        .unwrap();
    assert!(server.scan_library(library.id).await.unwrap() >= 3);
    let sharing = Sharing {
        everyone: true,
        people: vec![],
    };
    server
        .share_library(library.id, sharing.clone())
        .await
        .unwrap();
    assert_eq!(server.library_sharing(library.id).await.unwrap(), sharing);
    assert_eq!(server.libraries().await.unwrap().len(), 2);

    let items = server.media().await.unwrap();
    let shelf = shelve(items.clone());
    let garden = &shelf
        .films
        .iter()
        .find(|film| film.title == "Night Garden")
        .unwrap()
        .copies[0];
    let show = &shelf.shows[0].seasons[0].episodes;
    assert_eq!(
        next_episode(items, show[0].copies[0].id).unwrap().episode,
        Some(2)
    );

    // Its sound is one that some devices can't play.
    let info = server.info(garden.id).await.unwrap();
    assert_eq!(info.audio[0].codec, "ac3");
    assert_eq!(apple_way(info.clone(), 0), Way::Copy);
    let files = server.text_files(garden.id).await.unwrap();
    let choices = text_choices(files.clone(), Some(info.clone()), HashMap::default());
    assert_eq!(choices.len(), 3);
    for (choice, wanted) in [
        (files[0].id, "This is second 20.0"),
        (-1, "Im Film, second 20.0"),
    ] {
        let texts = Texts::new(server.clone(), garden.id, choice, 60.0);
        assert!(texts.follow(20.0).await);
        assert_eq!(texts.at(20.2)[0].text, wanted);
    }

    let pieces = server
        .begin_pieces(garden.id, 30.0, false, 0, "h264".into())
        .await
        .unwrap();
    assert!(pieces.start <= 30.0, "{}", pieces.start);
    server.wait_for_pieces(pieces.key.clone()).await.unwrap();
    let list = reqwest::get(&pieces.list)
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(list.starts_with("#EXTM3U"));
    server.end_pieces(pieces.key.clone()).await.unwrap();
    assert!(server.wait_for_pieces(pieces.key).await.is_err());

    server.save_progress(garden.id, 31.0, 60.0).await.unwrap();
    let shelf = shelve(server.media().await.unwrap());
    assert_eq!(shelf.carry_on[0].copies[0].position, Some(31.0));
    let film = server.film(garden.id).await.unwrap();
    assert_eq!(
        (film.start, film.length.round(), film.next),
        (31.0, 60.0, None)
    );
    assert!(server.film(999).await.is_err());
    server.remove_library(library.id).await.unwrap();
}

/// Follows what the server says until something is true.
async fn watch(socket: &mut Socket, screen: &Screen, mut done: impl FnMut(&ScreenNews) -> bool) {
    let work = async {
        while let Some(Ok(message)) = socket.next().await {
            match message {
                Message::Text(text) => {
                    if done(&screen.hear(text.to_string())) {
                        return true;
                    }
                }
                Message::Binary(data) => {
                    let parts = screen.parts(data.to_vec());
                    assert!(parts.iter().all(|part| part.picture.starts_with(b"\x89PNG")
                        || part.picture.starts_with(&[0xff, 0xd8])));
                    let drawn = screen.drawn_message();
                    socket.send(Message::text(drawn)).await.unwrap();
                }
                _ => {}
            }
        }
        false
    };
    assert_eq!(timeout(Duration::from_secs(20), work).await, Ok(true));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs a server"]
async fn a_screen() {
    let running = start(18085);
    let (server, device) = set_up(&running).await;
    let ways = server.screen_ways(device.id).await.unwrap();
    let way = &ways.ways[0];
    assert_eq!(
        (way.kind.as_str(), way.needs),
        ("vnc", ScreenNeeds::Password)
    );
    let open = async |password: String| {
        let screen = Screen::new(1280.0, 800.0);
        let mut socket = connect(&server, server.screen_address(device.id, way.port)).await;
        let message = screen.sign_in_message(String::new(), password);
        socket.send(Message::text(message)).await.unwrap();
        (screen, socket)
    };
    let (screen, mut socket) = open(made_up()).await;
    watch(&mut socket, &screen, |news| {
        matches!(news, ScreenNews::Ended { sign_in: true, .. })
    })
    .await;

    let (screen, mut socket) = open(env("PORCHSIDE_SCREEN_PASSWORD")).await;
    let size = |news: &ScreenNews| matches!(news, ScreenNews::Size { width: 1280, .. });
    watch(&mut socket, &screen, size).await;
    // Taps the terminal there, types into it, and lets it copy something.
    let fingers = Fingers::new(screen.clone());
    fingers.down(1, 400.0, 300.0);
    let mut messages = fingers.up(1);
    let command = "echo from-the-core | xclip -selection clipboard\n";
    messages.push(screen.type_message(command.into()));
    for message in messages {
        socket.send(Message::text(message)).await.unwrap();
    }
    watch(
        &mut socket,
        &screen,
        |news| matches!(news, ScreenNews::Copied { text } if text.contains("from-the-core")),
    )
    .await;
}
