//! Measures how well a movie-sized file streams over SFTP, and checks every
//! byte that arrives.
//!
//! stream_bench generate <file> <megabytes>
//! stream_bench run <label> <host> <port> <user> <private key> <remote file>

use std::{
    io::Write,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail, ensure};
use porchside::ssh::{Credential, Session, Target, open_at, probe_host_key};
use tokio::io::AsyncReadExt;

const MB: u64 = 1024 * 1024;
const SEEKS: u64 = 20;
/// A high-bitrate 4K film peaks at roughly 100 Mbit/s.
const NEEDED_MB_PER_SECOND: f64 = 12.5;

/// Every 8 bytes hold a value derived from their position, so data from the
/// wrong place in the file is always noticed.
fn word(index: u64) -> [u8; 8] {
    index.wrapping_mul(0x9E37_79B9_7F4A_7C15).to_le_bytes()
}

fn matches_position(data: &[u8], offset: u64) -> bool {
    data.iter().enumerate().all(|(i, byte)| {
        let position = offset + i as u64;
        word(position / 8)[(position % 8) as usize] == *byte
    })
}

fn generate(path: &str, megabytes: u64) -> Result<()> {
    let mut out = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(path)?);
    for index in 0..megabytes * MB / 8 {
        out.write_all(&word(index))?;
    }
    out.flush()?;
    Ok(())
}

fn median(mut times: Vec<Duration>) -> (f64, f64) {
    times.sort();
    let ms = |time: Duration| time.as_secs_f64() * 1000.0;
    (ms(times[times.len() / 2]), ms(times[times.len() - 1]))
}

async fn run(label: &str, target: Target, key_path: &str, path: &str) -> Result<()> {
    let key = russh::keys::load_secret_key(key_path, None).context("reading the private key")?;
    let fingerprint = probe_host_key(&target).await.context("host key")?;

    let wrong = Session::connect(
        &target,
        &Credential::Key(Arc::new(key.clone())),
        "SHA256:not-the-right-key",
    )
    .await;
    ensure!(wrong.is_err(), "a changed host key was accepted");

    let started = Instant::now();
    let credential = Credential::Key(Arc::new(key));
    let session = Session::connect(&target, &credential, &fingerprint)
        .await
        .context("signing in")?;
    let connect_ms = started.elapsed().as_secs_f64() * 1000.0;

    for read_ahead in [1, 16, 32, 64] {
        let sftp = session.sftp(read_ahead).await?;
        let size = sftp.metadata(path).await?.size.context("no file size")?;

        let mut file = open_at(&sftp, path, 0).await?;
        let mut buffer = vec![0; 256 * 1024];
        let mut offset = 0;
        let mut checking = Duration::ZERO;
        let started = Instant::now();
        // One request at a time is slow with network delay, so read less.
        let wanted = if read_ahead == 1 {
            size.min(64 * MB)
        } else {
            size
        };
        while offset < wanted {
            let count = file.read(&mut buffer).await?;
            ensure!(count > 0, "the file ended early at byte {offset}");
            let check = Instant::now();
            ensure!(
                matches_position(&buffer[..count], offset),
                "wrong data near byte {offset}"
            );
            checking += check.elapsed();
            offset += count as u64;
        }
        let speed = offset as f64 / MB as f64 / (started.elapsed() - checking).as_secs_f64();

        let (mut first, mut playable) = (Vec::new(), Vec::new());
        for i in 0..SEEKS {
            let offset = (i * 7919 % SEEKS) * (size / SEEKS) + i * 4099;
            let mut data = vec![0; 2 * MB as usize];
            let started = Instant::now();
            let mut file = open_at(&sftp, path, offset).await?;
            file.read_exact(&mut data[..64 * 1024]).await?;
            first.push(started.elapsed());
            file.read_exact(&mut data[64 * 1024..]).await?;
            playable.push(started.elapsed());
            ensure!(matches_position(&data, offset), "wrong data after a skip");
        }
        let (first_ms, first_worst) = median(first);
        let (playable_ms, playable_worst) = median(playable);

        println!(
            "| {label} | {read_ahead} | {speed:.0} | {first_ms:.0} ({first_worst:.0}) | \
             {playable_ms:.0} ({playable_worst:.0}) | {connect_ms:.0} |"
        );
        if read_ahead == porchside::ssh::DEFAULT_READ_AHEAD {
            ensure!(
                speed >= NEEDED_MB_PER_SECOND,
                "{speed:.1} MB/s is too slow for a 4K film"
            );
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["generate", path, megabytes] => generate(path, megabytes.parse()?),
        ["run", label, host, port, user, key, path] => {
            let target = Target {
                host: host.to_string(),
                port: port.parse()?,
                user: user.to_string(),
            };
            run(label, target, key, path).await
        }
        _ => bail!("see the top of this file for how to run it"),
    }
}
