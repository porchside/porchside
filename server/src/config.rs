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
        })
    }

    pub fn is_https(&self) -> bool {
        self.public_url
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
    }
}
