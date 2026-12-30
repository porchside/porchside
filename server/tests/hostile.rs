//! A device that someone else controls must not be able to harm the others.

mod common;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{Router, http::StatusCode};
use common::{call, server, set_up};
use russh::{
    Channel, ChannelId,
    keys::{Algorithm, PrivateKey},
    server::{Auth, ChannelOpenHandle, Config, Handler, Msg, Session, VerifiedPublicKey},
};
use russh_sftp::protocol::{
    Attrs, Data, File, FileAttributes, Handle, Name, OpenFlags, SftpHandle, SftpString, Status,
    StatusCode as Reply,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

/// Everything that was created or renamed on the device.
type Changes = Arc<Mutex<Vec<String>>>;

struct Device {
    changes: Changes,
    channels: HashMap<ChannelId, Channel<Msg>>,
}

impl Handler for Device {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        _user: &str,
        _key: VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        Ok(Auth::Accept)
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.channels.insert(channel.id(), channel);
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        _command: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        session.data(channel, "Linux\n")?;
        session.exit_status_request(channel, 0)?;
        session.close(channel)
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        _name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let stream = self.channels.remove(&channel).unwrap().into_stream();
        session.channel_success(channel)?;
        let files = Files {
            changes: self.changes.clone(),
            listed: false,
        };
        russh_sftp::server::run(stream, files).await;
        Ok(())
    }
}

struct Files {
    changes: Changes,
    listed: bool,
}

impl Files {
    fn changed(&self, id: u32, path: String) -> Result<Status, Reply> {
        self.changes.lock().unwrap().push(path);
        done(id)
    }
}

fn done(id: u32) -> Result<Status, Reply> {
    Ok(Status {
        id,
        status_code: Reply::Ok,
        error_message: String::new(),
        language_tag: String::new(),
    })
}

fn details(folder: bool) -> FileAttributes {
    FileAttributes {
        size: Some(5),
        permissions: Some(if folder { 0o040_755 } else { 0o100_644 }),
        ..FileAttributes::empty()
    }
}

impl russh_sftp::server::Handler for Files {
    type Error = Reply;

    fn unimplemented(&self) -> Reply {
        Reply::OpUnsupported
    }

    async fn realpath(&mut self, id: u32, path: SftpString) -> Result<Name, Reply> {
        let path = if path == "." { "/home".into() } else { path };
        let files = vec![File::dummy(path)];
        Ok(Name { id, files })
    }

    async fn stat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Reply> {
        if path.starts_with("/in/") {
            return Err(Reply::NoSuchFile);
        }
        let attrs = details(true);
        Ok(Attrs { id, attrs })
    }

    async fn lstat(&mut self, id: u32, path: SftpString) -> Result<Attrs, Reply> {
        self.stat(id, path).await
    }

    async fn opendir(&mut self, id: u32, path: SftpString) -> Result<Handle, Reply> {
        self.listed = false;
        let handle = path.into();
        Ok(Handle { id, handle })
    }

    async fn readdir(&mut self, id: u32, handle: SftpHandle) -> Result<Name, Reply> {
        let endless = handle.as_bytes() == b"/endless";
        if self.listed && !endless {
            return Err(Reply::Eof);
        }
        self.listed = true;
        let names: Vec<String> = match handle.as_bytes() {
            b"/out" => vec![
                "../../.ssh/authorized_keys".into(),
                "..".into(),
                "fine".into(),
            ],
            b"/out-windows" => vec!["fine".into(), "..\\..\\startup.bat".into()],
            b"/endless" => (0..1000).map(|number| number.to_string()).collect(),
            _ => Vec::new(),
        };
        let file = |name| File::new(name, details(false));
        let files = names.into_iter().map(file).collect();
        Ok(Name { id, files })
    }

    async fn open(
        &mut self,
        id: u32,
        path: SftpString,
        flags: OpenFlags,
        _: FileAttributes,
    ) -> Result<Handle, Reply> {
        if flags.contains(OpenFlags::WRITE) {
            self.changed(id, path)?;
        }
        let handle = "file".to_owned().into();
        Ok(Handle { id, handle })
    }

    /// Never ends, whatever the size it told before.
    async fn read(&mut self, id: u32, _: SftpHandle, _: u64, length: u32) -> Result<Data, Reply> {
        let data = vec![b'x'; length as usize];
        Ok(Data { id, data })
    }

    async fn write(
        &mut self,
        id: u32,
        _: SftpHandle,
        _: u64,
        data: Vec<u8>,
    ) -> Result<Status, Reply> {
        self.changed(id, format!("{} bytes", data.len()))
    }

    async fn close(&mut self, id: u32, _: SftpHandle) -> Result<Status, Reply> {
        done(id)
    }

    async fn mkdir(
        &mut self,
        id: u32,
        path: SftpString,
        _: FileAttributes,
    ) -> Result<Status, Reply> {
        self.changed(id, path)
    }

    async fn rename(&mut self, id: u32, _: SftpString, path: SftpString) -> Result<Status, Reply> {
        self.changed(id, path)
    }
}

async fn start_device() -> (u16, Changes) {
    let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    let mut config = Config::default();
    config.keys.push(key);
    let config = Arc::new(config);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let changes = Changes::default();
    let seen = changes.clone();
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let device = Device {
                changes: seen.clone(),
                channels: HashMap::new(),
            };
            let config = config.clone();
            tokio::spawn(async move {
                if let Ok(session) = russh::server::run_stream(config, stream, device).await {
                    let _ = session.await;
                }
            });
        }
    });
    (port, changes)
}

async fn add(server: &Router, cookie: &str, port: u16) -> i64 {
    let place = json!({ "host": "127.0.0.1", "port": port });
    let (_, found, _) = call(server, "POST", "/api/devices/probe", cookie, place).await;
    let form = json!({
        "name": "Device", "host": "127.0.0.1", "port": port, "username": "me",
        "fingerprint": found["fingerprint"],
    });
    let (status, device, _) = call(server, "POST", "/api/devices", cookie, form).await;
    assert_eq!(status, StatusCode::OK, "{device}");
    device["id"].as_i64().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_can_not_choose_where_files_go() {
    let server = server();
    let cookie = set_up(&server).await;
    let (bad_port, _) = start_device().await;
    let (good_port, changes) = start_device().await;
    let bad = add(&server, &cookie, bad_port).await;
    let good = add(&server, &cookie, good_port).await;

    let copy = async |folder: &str| {
        changes.lock().unwrap().clear();
        let form = json!({
            "from_device": bad, "paths": [folder], "to_device": good, "to_folder": "/in",
        });
        let (status, body, _) = call(&server, "POST", "/api/copies", &cookie, form).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        for _ in 0..600 {
            let (_, copies, _) = call(&server, "GET", "/api/copies", &cookie, Value::Null).await;
            if copies[0]["stage"] != "running" {
                return (copies[0].clone(), changes.lock().unwrap().clone());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("the copy of {folder} never ended");
    };

    let (result, changed) = copy("/out").await;
    assert_eq!(result["stage"], "done", "{result}");
    assert_eq!(changed[0], "/in/out");
    assert_eq!(changed.last().unwrap(), "/in/out/fine");
    assert!(
        changed.iter().all(|path| !path.contains("..")),
        "{changed:?}"
    );
    assert!(changed.contains(&"5 bytes".into()), "{changed:?}");

    let (result, changed) = copy("/out-windows").await;
    assert_eq!(result["stage"], "failed", "{result}");
    assert!(result["error"].as_str().unwrap().contains("startup.bat"));
    assert!(changed.is_empty(), "nothing is copied then: {changed:?}");

    let (result, changed) = copy("/endless").await;
    assert_eq!(result["stage"], "failed", "{result}");
    assert!(changed.is_empty(), "{changed:?}");
}
