//! Copying files between devices in the background.

use std::{
    collections::BTreeMap,
    sync::{
        Mutex,
        atomic::{AtomicI64, Ordering},
    },
};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use russh_sftp::{client::SftpSession, protocol::OpenFlags};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

use crate::{
    App,
    auth::User,
    devices::Files,
    error::{ApiError, ApiResult},
    files::{Place, join, name_of, put_in_place},
    ssh::{SshError, open_at},
};

const KEEP_FINISHED: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
pub struct Copy {
    id: i64,
    #[serde(skip)]
    user_id: i64,
    name: String,
    from: String,
    to: String,
    total: u64,
    copied: u64,
    stage: Stage,
    error: Option<String>,
}

#[derive(Default)]
pub struct Copies {
    next: AtomicI64,
    all: Mutex<BTreeMap<i64, (Copy, CancellationToken)>>,
}

impl Copies {
    fn start(&self, mut copy: Copy) -> (i64, CancellationToken) {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        copy.id = id;
        let stop = CancellationToken::new();
        let mut all = self.all.lock().expect("copies");
        while all.len() >= KEEP_FINISHED {
            let finished = all
                .iter()
                .find(|(_, (copy, _))| copy.stage != Stage::Running)
                .map(|(id, _)| *id);
            let Some(finished) = finished else { break };
            all.remove(&finished);
        }
        all.insert(id, (copy, stop.clone()));
        (id, stop)
    }

    fn update(&self, id: i64, change: impl FnOnce(&mut Copy)) {
        if let Some((copy, _)) = self.all.lock().expect("copies").get_mut(&id) {
            change(copy);
        }
    }
}

#[derive(Deserialize)]
pub struct NewCopy {
    from_device: i64,
    paths: Vec<String>,
    to_device: i64,
    to_folder: String,
}

pub async fn start(
    State(app): State<App>,
    user: User,
    Json(form): Json<NewCopy>,
) -> ApiResult<Json<Copy>> {
    let from = Place::open(&app, &user, form.from_device, Files::Read).await?;
    let to = Place::open(&app, &user, form.to_device, Files::Write).await?;
    let folder = to.existing(&form.to_folder).await?;
    let mut sources = Vec::new();
    for path in &form.paths {
        sources.push(from.existing(path).await?);
    }
    let name = match sources.as_slice() {
        [] => return Err(ApiError::bad("Choose something to copy.")),
        [only] => name_of(only).to_owned(),
        many => format!("{} items", many.len()),
    };
    if form.from_device == form.to_device
        && sources
            .iter()
            .any(|source| folder == *source || folder.starts_with(&format!("{source}/")))
    {
        return Err(ApiError::bad("A folder can't be copied into itself."));
    }

    let copy = Copy {
        id: 0,
        user_id: user.id,
        name,
        from: from.device.name.clone(),
        to: to.device.name.clone(),
        total: 0,
        copied: 0,
        stage: Stage::Running,
        error: None,
    };
    let (id, stop) = app.copies.start(copy.clone());
    app.db.log(
        user.id,
        "copy",
        &format!("{} from {} to {}: {folder}", copy.name, copy.from, copy.to),
    )?;

    let background = app.clone();
    tokio::spawn(async move {
        let work = run(&background, id, &from, &to, sources, &folder);
        let result = tokio::select! {
            result = work => Some(result),
            () = stop.cancelled() => None,
        };
        background.copies.update(id, |copy| match result {
            Some(Ok(())) => copy.stage = Stage::Done,
            Some(Err(error)) => {
                copy.stage = Stage::Failed;
                copy.error = Some(ApiError::from(error).message);
            }
            None => copy.stage = Stage::Cancelled,
        });
    });
    Ok(Json(Copy { id, ..copy }))
}

/// One thing to create: a folder, or a file with its source and size.
struct Step {
    target: String,
    file: Option<(String, u64)>,
}

async fn run(
    app: &App,
    id: i64,
    from: &Place,
    to: &Place,
    sources: Vec<String>,
    folder: &str,
) -> Result<(), SshError> {
    let (source, target) = (from.sftp().await?, to.sftp().await?);
    let mut steps = Vec::new();
    for path in sources {
        let free = free_name(target, folder, name_of(&path)).await?;
        plan(source, path, free, &mut steps).await?;
    }
    let total = steps
        .iter()
        .filter_map(|step| step.file.as_ref())
        .map(|(_, size)| size)
        .sum();
    app.copies.update(id, |copy| copy.total = total);

    for step in steps {
        let Some((path, _)) = step.file else {
            target.create_dir(step.target.as_str()).await?;
            continue;
        };
        let part = format!("{}.{}.part", step.target, &crate::auth::new_token()[..8]);
        let cleanup = RemoveUnfinished {
            place: to.session_handle(),
            path: Some(part.clone()),
        };
        copy_file(app, id, source, &path, target, &part).await?;
        put_in_place(target, &part, &step.target).await?;
        cleanup.finished();
    }
    Ok(())
}

/// Lists everything to copy, folders before what is in them. Links are left
/// out, because they may point anywhere on the other device.
async fn plan(
    sftp: &SftpSession,
    path: String,
    target: String,
    steps: &mut Vec<Step>,
) -> Result<(), SshError> {
    let details = sftp.metadata(path.as_str()).await?;
    if !details.is_dir() {
        steps.push(Step {
            target,
            file: Some((path, details.size.unwrap_or(0))),
        });
        return Ok(());
    }
    let mut folders = vec![(path, target)];
    while let Some((path, target)) = folders.pop() {
        steps.push(Step {
            target: target.clone(),
            file: None,
        });
        for entry in sftp.read_dir(path.as_str()).await? {
            let name = entry.file_name().to_string_lossy().into_owned();
            let details = entry.metadata();
            if name == "." || name == ".." || details.is_symlink() {
                continue;
            }
            let (path, target) = (join(&path, &name), join(&target, &name));
            if details.is_dir() {
                folders.push((path, target));
            } else {
                steps.push(Step {
                    target,
                    file: Some((path, details.size.unwrap_or(0))),
                });
            }
        }
    }
    Ok(())
}

/// Keeps what is already there: "film.mkv" becomes "film (2).mkv".
async fn free_name(sftp: &SftpSession, folder: &str, name: &str) -> Result<String, SshError> {
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name, String::new()),
    };
    let mut candidate = join(folder, name);
    let mut number = 2;
    loop {
        match sftp.symlink_metadata(candidate.as_str()).await {
            Ok(_) => {
                candidate = join(folder, &format!("{stem} ({number}){extension}"));
                number += 1;
            }
            Err(error) => {
                let error = SshError::from(error);
                return if error.is_missing() {
                    Ok(candidate)
                } else {
                    Err(error)
                };
            }
        }
    }
}

async fn copy_file(
    app: &App,
    id: i64,
    source: &SftpSession,
    path: &str,
    target: &SftpSession,
    part: &str,
) -> Result<(), SshError> {
    let mut input = open_at(source, path, 0).await?;
    let mut output = target
        .open_with_flags(
            part,
            OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
        )
        .await?;
    let mut buffer = vec![0; 256 * 1024];
    loop {
        let count = input.read(&mut buffer).await?;
        if count == 0 {
            break;
        }
        output.write_all(&buffer[..count]).await?;
        app.copies.update(id, |copy| copy.copied += count as u64);
    }
    output.shutdown().await?;
    Ok(())
}

/// Deletes a partly copied file when a copy fails or is cancelled.
struct RemoveUnfinished {
    place: std::sync::Arc<crate::ssh::Session>,
    path: Option<String>,
}

impl RemoveUnfinished {
    fn finished(mut self) {
        self.path = None;
    }
}

impl Drop for RemoveUnfinished {
    fn drop(&mut self) {
        let Some(path) = self.path.take() else { return };
        let session = self.place.clone();
        tokio::spawn(async move {
            if let Ok(sftp) = session.files().await {
                let _ = sftp.remove_file(path).await;
            }
        });
    }
}

pub async fn list(State(app): State<App>, user: User) -> Json<Vec<Copy>> {
    let all = app.copies.all.lock().expect("copies");
    Json(
        all.values()
            .rev()
            .filter(|(copy, _)| copy.user_id == user.id)
            .map(|(copy, _)| copy.clone())
            .collect(),
    )
}

pub async fn cancel(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    let all = app.copies.all.lock().expect("copies");
    match all.get(&id) {
        Some((copy, stop)) if copy.user_id == user.id => {
            stop.cancel();
            Ok(StatusCode::NO_CONTENT)
        }
        _ => Err(ApiError::not_found()),
    }
}
