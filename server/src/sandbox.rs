//! Keeps ffmpeg away from everything except the video it should read.
//!
//! Videos come from devices, and a harmful one could take over ffmpeg. On
//! Linux, Porchside starts itself as "porchside sandbox <port> ffmpeg ...",
//! which gives up its rights to everything that ffmpeg doesn't need and then
//! turns into ffmpeg. Other systems start ffmpeg directly.

use tokio::process::Command;

use crate::App;

/// Instead of a program, only tells how well this works here.
const CHECK: &str = "--check";

pub fn command(app: &App, program: &str) -> Command {
    let Some(own) = &app.config.sandbox else {
        return Command::new(program);
    };
    let mut command = Command::new(own);
    command.args(["sandbox", &app.config.listen.port().to_string(), program]);
    command
}

/// Tells in the log if videos aren't kept apart from the rest.
pub async fn check(app: App) {
    if app.config.sandbox.is_none() {
        return;
    }
    let works = match command(&app, CHECK).output().await {
        Ok(output) => output.stdout.starts_with(b"yes"),
        Err(_) => false,
    };
    if !works {
        tracing::warn!(
            "This system can't keep ffmpeg away from Porchside's own files. Only add movies \
             that you trust, or use Linux 5.13 or newer with Landlock turned on."
        );
    }
}

#[cfg(not(target_os = "linux"))]
pub fn run(_args: impl Iterator<Item = std::ffi::OsString>) -> anyhow::Result<()> {
    anyhow::bail!("This only works on Linux.")
}

#[cfg(target_os = "linux")]
pub use linux::run;

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        env,
        ffi::{OsStr, OsString},
        os::unix::process::CommandExt,
        path::{Path, PathBuf},
        process::Command,
    };

    use anyhow::Context;
    use landlock::{
        ABI, Access, AccessFs, AccessNet, NetPort, RestrictionStatus, Ruleset, RulesetAttr,
        RulesetCreatedAttr, RulesetError, RulesetStatus, Scope, path_beneath_rules,
    };
    use nix::sys::resource::{Resource, setrlimit};

    /// Programs and what they load. Nothing of Porchside or a person is here.
    const SYSTEM: [&str; 13] = [
        "/usr",
        "/lib",
        "/lib64",
        "/bin",
        "/nix/store",
        "/etc/ld.so.cache",
        "/etc/ld.so.conf",
        "/etc/ld.so.conf.d",
        "/proc/cpuinfo",
        "/proc/meminfo",
        "/sys/devices/system/cpu",
        "/dev/urandom",
        "/dev/null",
    ];
    const KEEP: [&str; 3] = ["PATH", "LD_LIBRARY_PATH", "LANG"];
    const MAX_MEMORY: u64 = 4 << 30;

    /// Becomes another program, so this only returns if that didn't work.
    pub fn run(mut args: impl Iterator<Item = OsString>) -> anyhow::Result<()> {
        let mut next = || {
            args.next()
                .context("porchside sandbox <port> <program> ...")
        };
        let port = next()?.to_string_lossy().parse()?;
        let name = next()?;
        if name == super::CHECK {
            let status = restrict(port, None)?;
            let works = status.ruleset != RulesetStatus::NotEnforced;
            println!("{} {:?}", if works { "yes" } else { "no" }, status.ruleset);
            return Ok(());
        }

        let program = find(&name).with_context(|| format!("looking for {}", name.display()))?;
        restrict(port, program.parent())?;
        setrlimit(Resource::RLIMIT_DATA, MAX_MEMORY, MAX_MEMORY)?;
        setrlimit(Resource::RLIMIT_CORE, 0, 0)?;
        let mut command = Command::new(program);
        command.args(args).env_clear();
        for name in KEEP {
            if let Some(value) = env::var_os(name) {
                command.env(name, value);
            }
        }
        Err(command.exec().into())
    }

    fn find(name: &OsStr) -> anyhow::Result<PathBuf> {
        let folders = env::var_os("PATH").unwrap_or_default();
        let mut found = env::split_paths(&folders).map(|folder| folder.join(name));
        let program = found.find(|path| path.is_file());
        Ok(program.context("it isn't installed")?.canonicalize()?)
    }

    /// Older systems can only do a part of this, which is still worth having.
    fn restrict(port: u16, programs: Option<&Path>) -> Result<RestrictionStatus, RulesetError> {
        let abi = ABI::V6;
        let read = AccessFs::from_read(abi);
        Ruleset::default()
            .handle_access(AccessFs::from_all(abi))?
            .handle_access(AccessNet::from_all(abi))?
            .scope(Scope::from_all(abi))?
            .create()?
            .add_rules(path_beneath_rules(SYSTEM, read))?
            .add_rules(path_beneath_rules(programs, read))?
            .add_rules(path_beneath_rules(["/dev/null"], AccessFs::WriteFile))?
            .add_rule(NetPort::new(port, AccessNet::ConnectTcp))?
            .restrict_self()
    }
}
