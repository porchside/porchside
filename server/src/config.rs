//! Settings, read from environment variables so that one Compose file can set
//! everything. Every setting has a default that works for a beginner.

use std::{net::SocketAddr, path::PathBuf};

use anyhow::Context;

pub struct Config {
    /// PORCHSIDE_DATA: where the database and keys are kept.
    pub data_dir: PathBuf,
    /// PORCHSIDE_LISTEN: the address and port to serve on.
    pub listen: SocketAddr,
    /// PORCHSIDE_URL: the address people open, such as https://home.example.com.
    pub public_url: Option<String>,
    /// PORCHSIDE_SETUP_CODE: needed once, to create the first account. Without
    /// it, whoever opened a new server first could claim it.
    pub setup_code: String,
    /// PORCHSIDE_CONVERSIONS: how many videos may be converted at once.
    pub conversions: usize,
    /// PORCHSIDE_PROXY: the address or name of a proxy in front of Porchside.
    /// Only what this one says about who is asking is believed. "any" is for
    /// when nothing else can reach Porchside.
    pub proxy: Option<String>,
    /// Porchside itself, if it can keep ffmpeg away from other files here.
    pub sandbox: Option<PathBuf>,
    pub headscale: Option<Headscale>,
}

/// How to manage the network. Leave it out if you use something else, or
/// only have devices on your home network.
pub struct Headscale {
    /// PORCHSIDE_HEADSCALE_URL: where its API is.
    pub url: String,
    /// PORCHSIDE_LOGIN_SERVER: the address devices use to join, if different.
    pub login_server: String,
    /// PORCHSIDE_HEADSCALE_USER: who new devices belong to.
    pub user: String,
    /// PORCHSIDE_HEADSCALE_KEY, or PORCHSIDE_HEADSCALE_KEY_FILE for a file
    /// that has the API key in it.
    key: Key,
}

enum Key {
    Text(String),
    File(PathBuf),
}

impl Headscale {
    fn from_env(var: impl Fn(&str) -> Option<String>) -> anyhow::Result<Option<Self>> {
        let Some(url) = var("PORCHSIDE_HEADSCALE_URL") else {
            return Ok(None);
        };
        let url = url.trim_end_matches('/').to_owned();
        let key = match (
            var("PORCHSIDE_HEADSCALE_KEY"),
            var("PORCHSIDE_HEADSCALE_KEY_FILE"),
        ) {
            (Some(key), _) => Key::Text(key),
            (None, Some(path)) => Key::File(path.into()),
            (None, None) => anyhow::bail!(
                "PORCHSIDE_HEADSCALE_URL also needs PORCHSIDE_HEADSCALE_KEY, \
                 which you can make with: headscale apikeys create"
            ),
        };
        Ok(Some(Self {
            login_server: var("PORCHSIDE_LOGIN_SERVER").unwrap_or_else(|| url.clone()),
            user: var("PORCHSIDE_HEADSCALE_USER").unwrap_or_else(|| "home".into()),
            url,
            key,
        }))
    }

    /// Read every time, because the file may appear after Porchside starts.
    pub fn key(&self) -> anyhow::Result<String> {
        match &self.key {
            Key::Text(key) => Ok(key.clone()),
            Key::File(path) => Ok(std::fs::read_to_string(path)
                .with_context(|| format!("reading the Headscale key from {}", path.display()))?
                .trim()
                .to_owned()),
        }
    }
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let var = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
        Ok(Self {
            data_dir: var("PORCHSIDE_DATA")
                .unwrap_or_else(|| "/data".into())
                .into(),
            listen: var("PORCHSIDE_LISTEN")
                .unwrap_or_else(|| "0.0.0.0:8080".into())
                .parse()
                .context("PORCHSIDE_LISTEN must look like 0.0.0.0:8080")?,
            public_url: var("PORCHSIDE_URL").map(|url| url.trim_end_matches('/').to_owned()),
            setup_code: var("PORCHSIDE_SETUP_CODE").unwrap_or_else(crate::auth::new_token),
            conversions: var("PORCHSIDE_CONVERSIONS")
                .unwrap_or_else(|| "2".into())
                .parse()
                .context("PORCHSIDE_CONVERSIONS must be a number")?,
            proxy: var("PORCHSIDE_PROXY"),
            sandbox: std::env::current_exe()
                .ok()
                .filter(|_| cfg!(target_os = "linux")),
            headscale: Headscale::from_env(var)?,
        })
    }

    pub fn is_https(&self) -> bool {
        self.public_url
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
    }
}
