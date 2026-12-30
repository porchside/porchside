//! SSH connections to devices.
//!
//! A device's host key is always read with [`probe_host_key`] and approved
//! before anything signs in, so credentials never reach an unknown server.

use std::{
    io::SeekFrom,
    sync::{Arc, Mutex},
    time::Duration,
};

use base64::{Engine, prelude::BASE64_STANDARD};
use russh::{
    Channel, ChannelMsg, MethodKind,
    client::{self, AuthResult, KeyboardInteractiveAuthResponse},
    keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
};
use russh_sftp::{
    client::{SftpSession, fs::File},
    protocol::StatusCode,
};
use tokio::{io::AsyncSeekExt, sync::OnceCell};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(30);
const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_OUTPUT: usize = 1024 * 1024;
/// Large enough that a slow link is not held back while streaming a movie.
const WINDOW_SIZE: u32 = 16 * 1024 * 1024;
/// How many blocks to ask for at once. Measured with the streaming benchmark:
/// more than this makes skipping slower without making streaming faster.
pub const DEFAULT_READ_AHEAD: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum SshError {
    #[error("the device did not answer in time")]
    Timeout,
    #[error("the device did not show a host key")]
    NoHostKey,
    #[error("the device's host key has changed (now {found})")]
    HostKeyChanged { found: String },
    #[error("the device did not accept this sign-in")]
    AuthRejected,
    #[error("a command on the device failed: {0}")]
    Command(String),
    #[error(transparent)]
    Ssh(#[from] russh::Error),
    #[error(transparent)]
    Sftp(#[from] russh_sftp::client::error::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl SshError {
    pub fn status(&self) -> Option<StatusCode> {
        match self {
            Self::Sftp(russh_sftp::client::error::Error::Status(status)) => {
                Some(status.status_code)
            }
            _ => None,
        }
    }

    pub fn is_missing(&self) -> bool {
        self.status() == Some(StatusCode::NoSuchFile)
    }
}

#[derive(Debug, Clone)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub user: String,
}

pub enum Credential {
    Key(Arc<PrivateKey>),
    Password(String),
}

struct HostKeyCheck {
    expected: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

impl client::Handler for HostKeyCheck {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let found = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        let trusted = self.expected.as_deref() == Some(found.as_str());
        *self.seen.lock().expect("host key lock") = Some(found);
        Ok(trusted)
    }
}

async fn open(
    target: &Target,
    expected: Option<String>,
) -> (
    Result<client::Handle<HostKeyCheck>, SshError>,
    Option<String>,
) {
    let mut config = client::Config::default();
    config.window_size = WINDOW_SIZE;
    config.nodelay = true;
    config.keepalive_interval = Some(Duration::from_secs(20));
    let seen = Arc::new(Mutex::new(None));
    let check = HostKeyCheck {
        expected,
        seen: seen.clone(),
    };
    let connecting = client::connect(Arc::new(config), (target.host.as_str(), target.port), check);
    let result = match tokio::time::timeout(CONNECT_TIMEOUT, connecting).await {
        Ok(result) => result.map_err(SshError::from),
        Err(_) => Err(SshError::Timeout),
    };
    let seen = seen.lock().expect("host key lock").clone();
    (result, seen)
}

/// Reads the device's host key fingerprint without signing in.
pub async fn probe_host_key(target: &Target) -> Result<String, SshError> {
    match open(target, None).await {
        (_, Some(fingerprint)) => Ok(fingerprint),
        (Err(error), None) => Err(error),
        (Ok(_), None) => Err(SshError::NoHostKey),
    }
}

pub struct Session {
    handle: client::Handle<HostKeyCheck>,
    files: OnceCell<SftpSession>,
}

pub struct Output {
    pub code: Option<u32>,
    pub text: String,
}

impl Session {
    /// Signs in, but only if the device still has the approved host key.
    pub async fn connect(
        target: &Target,
        credential: &Credential,
        approved_fingerprint: &str,
    ) -> Result<Self, SshError> {
        let (result, seen) = open(target, Some(approved_fingerprint.to_owned())).await;
        let mut handle = match (result, seen) {
            (Ok(handle), _) => handle,
            (Err(_), Some(found)) if found != approved_fingerprint => {
                return Err(SshError::HostKeyChanged { found });
            }
            (Err(error), _) => return Err(error),
        };

        let work = sign_in(&mut handle, &target.user, credential);
        let accepted = tokio::time::timeout(SIGN_IN_TIMEOUT, work)
            .await
            .map_err(|_| SshError::Timeout)??;
        if !accepted {
            return Err(SshError::AuthRejected);
        }
        Ok(Self {
            handle,
            files: OnceCell::new(),
        })
    }

    /// The shared file connection. Devices limit how many channels one sign-in
    /// may open, so everything that reads or writes files uses this one.
    pub async fn files(&self) -> Result<&SftpSession, SshError> {
        self.files
            .get_or_try_init(|| self.sftp(DEFAULT_READ_AHEAD))
            .await
    }

    pub async fn home(&self) -> Result<String, SshError> {
        Ok(self.files().await?.canonicalize(".").await?)
    }

    pub async fn terminal(&self, cols: u32, rows: u32) -> Result<Channel<client::Msg>, SshError> {
        let channel = self.handle.channel_open_session().await?;
        channel
            .request_pty(false, "xterm-256color", cols, rows, 0, 0, &[])
            .await?;
        channel.request_shell(false).await?;
        Ok(channel)
    }

    pub async fn run(&self, command: &str) -> Result<Output, SshError> {
        let work = async {
            let mut channel = self.handle.channel_open_session().await?;
            channel.exec(true, command).await?;
            let (mut code, mut bytes) = (None, Vec::new());
            while let Some(message) = channel.wait().await {
                match message {
                    ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. } => {
                        let room = MAX_OUTPUT.saturating_sub(bytes.len());
                        bytes.extend_from_slice(&data[..data.len().min(room)]);
                    }
                    ChannelMsg::ExitStatus { exit_status } => code = Some(exit_status),
                    _ => {}
                }
            }
            Ok(Output {
                code,
                text: String::from_utf8_lossy(&bytes).into_owned(),
            })
        };
        tokio::time::timeout(COMMAND_TIMEOUT, work)
            .await
            .map_err(|_| SshError::Timeout)?
    }

    /// Returns "linux", "macos", "windows" or the system's own name.
    pub async fn detect_os(&self) -> Result<String, SshError> {
        let unix = self.run("uname -s").await?;
        if unix.code == Some(0) {
            return Ok(system_name(&unix.text));
        }
        let windows = self.run("cmd /c ver").await?;
        if windows.text.contains("Windows") {
            return Ok("windows".into());
        }
        Err(SshError::Command(
            "its system could not be recognised".into(),
        ))
    }

    /// Lets Porchside sign in with its key from now on.
    pub async fn install_key(&self, os: &str, public_key: &str) -> Result<(), SshError> {
        // The key goes inside quotes in a command, so allow nothing unexpected.
        let safe = |c: char| c.is_ascii_alphanumeric() || " +/=-_.@".contains(c);
        if !public_key.chars().all(safe) {
            return Err(SshError::Command(
                "the key has unexpected characters".into(),
            ));
        }
        let output = if os == "windows" {
            let script = include_str!("install_key.ps1").replace("PUBLIC_KEY", public_key);
            let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let encoded = BASE64_STANDARD.encode(utf16);
            self.run(&format!("powershell -NoProfile -EncodedCommand {encoded}"))
                .await?
        } else {
            self.run(&format!(
                "sh -c 'umask 077; mkdir -p ~/.ssh; f=~/.ssh/authorized_keys; touch \"$f\"; \
                 grep -qxF \"{public_key}\" \"$f\" || printf \"\\n%s\\n\" \"{public_key}\" >> \"$f\"'"
            ))
            .await?
        };
        if output.code == Some(0) {
            Ok(())
        } else {
            Err(SshError::Command(output.text.trim().to_owned()))
        }
    }

    pub fn is_closed(&self) -> bool {
        self.handle.is_closed()
    }

    pub async fn sftp(&self, read_ahead: usize) -> Result<SftpSession, SshError> {
        let channel = self.handle.channel_open_session().await?;
        channel.request_subsystem(true, "sftp").await?;
        let config = russh_sftp::client::Config {
            max_concurrent_reads: read_ahead,
            ..Default::default()
        };
        Ok(SftpSession::new_with_config(channel.into_stream(), config).await?)
    }
}

/// Opens a file at an offset, which is what a player asks for when skipping.
pub async fn open_at(sftp: &SftpSession, path: &str, offset: u64) -> Result<File, SshError> {
    let mut file = sftp.open(path).await?;
    if offset > 0 {
        file.seek(SeekFrom::Start(offset)).await?;
    }
    Ok(file)
}

fn system_name(uname: &str) -> String {
    let name = uname.trim().to_lowercase();
    if name == "darwin" {
        "macos".into()
    } else if name.contains("_nt") {
        // Windows has this command too when Git or Cygwin is installed, and
        // answers with something like MINGW64_NT-10.0-26100.
        "windows".into()
    } else {
        name
    }
}

async fn sign_in(
    handle: &mut client::Handle<HostKeyCheck>,
    user: &str,
    credential: &Credential,
) -> Result<bool, SshError> {
    let password = match credential {
        Credential::Key(key) => {
            let hash = handle.best_supported_rsa_hash().await?.flatten();
            let key = PrivateKeyWithHashAlg::new(key.clone(), hash);
            return Ok(handle.authenticate_publickey(user, key).await?.success());
        }
        Credential::Password(password) => password,
    };
    match handle.authenticate_password(user, password).await? {
        AuthResult::Success => Ok(true),
        // Trying a rejected password again another way could lock the account.
        AuthResult::Failure {
            remaining_methods, ..
        } if remaining_methods.contains(&MethodKind::Password) => Ok(false),
        AuthResult::Failure {
            remaining_methods, ..
        } if remaining_methods.contains(&MethodKind::KeyboardInteractive) => {
            answer_prompts(handle, user, password).await
        }
        AuthResult::Failure { .. } => Ok(false),
    }
}

/// Some devices ask for the password as a question instead.
async fn answer_prompts(
    handle: &mut client::Handle<HostKeyCheck>,
    user: &str,
    password: &str,
) -> Result<bool, SshError> {
    let mut response = handle
        .authenticate_keyboard_interactive_start(user, None::<String>)
        .await?;
    // A few rounds are normal; more means the server keeps asking.
    for _ in 0..4 {
        match response {
            KeyboardInteractiveAuthResponse::Success => return Ok(true),
            KeyboardInteractiveAuthResponse::Failure { .. } => return Ok(false),
            KeyboardInteractiveAuthResponse::InfoRequest { prompts, .. } => {
                let answers = prompts.iter().map(|_| password.to_owned()).collect();
                response = handle
                    .authenticate_keyboard_interactive_respond(answers)
                    .await?;
            }
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::system_name;

    #[test]
    fn recognises_windows_with_unix_tools() {
        assert_eq!(system_name("Linux\n"), "linux");
        assert_eq!(system_name("Darwin\n"), "macos");
        assert_eq!(system_name("FreeBSD\n"), "freebsd");
        for name in [
            "MINGW64_NT-10.0-26100",
            "MSYS_NT-10.0-20348",
            "CYGWIN_NT-10.0",
            "Windows_NT",
        ] {
            assert_eq!(system_name(name), "windows");
        }
    }
}
