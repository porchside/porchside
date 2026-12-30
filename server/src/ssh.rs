//! SSH connections to devices.
//!
//! A device's host key is always read with [`probe_host_key`] and approved
//! before anything signs in, so credentials never reach an unknown server.

use std::{
    io::SeekFrom,
    sync::{Arc, Mutex},
    time::Duration,
};

use russh::{
    client,
    keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
};
use russh_sftp::client::{SftpSession, fs::File};
use tokio::io::AsyncSeekExt;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Large enough that a slow link is not held back while streaming a movie.
const WINDOW_SIZE: u32 = 16 * 1024 * 1024;
pub const DEFAULT_READ_AHEAD: usize = 32;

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
    #[error(transparent)]
    Ssh(#[from] russh::Error),
    #[error(transparent)]
    Sftp(#[from] russh_sftp::client::error::Error),
    #[error(transparent)]
    Io(#[from] std::io::Error),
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
) -> (Result<client::Handle<HostKeyCheck>, SshError>, Option<String>) {
    let config = client::Config {
        window_size: WINDOW_SIZE,
        nodelay: true,
        keepalive_interval: Some(Duration::from_secs(20)),
        ..Default::default()
    };
    let seen = Arc::new(Mutex::new(None));
    let check = HostKeyCheck {
        expected,
        seen: seen.clone(),
    };
    let connecting = client::connect(
        Arc::new(config),
        (target.host.as_str(), target.port),
        check,
    );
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

        let outcome = match credential {
            Credential::Key(key) => {
                let hash = handle.best_supported_rsa_hash().await?.flatten();
                let key = PrivateKeyWithHashAlg::new(key.clone(), hash);
                handle.authenticate_publickey(&target.user, key).await?
            }
            Credential::Password(password) => {
                handle
                    .authenticate_password(&target.user, password)
                    .await?
            }
        };
        if !outcome.success() {
            return Err(SshError::AuthRejected);
        }
        Ok(Self { handle })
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
