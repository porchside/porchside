//! A terminal on a device, carried over a WebSocket.
//!
//! Binary messages are what is typed and shown. The only text message is a new
//! size, sent as {"cols": 80, "rows": 24}.

use std::time::Duration;

use axum::{
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::HeaderMap,
    response::Response,
};
use russh::{Channel, ChannelMsg, client::Msg};
use serde::Deserialize;
use tokio::time::timeout;

use crate::{
    App,
    auth::User,
    devices,
    error::{ApiError, ApiResult},
    sockets,
    ssh::SshError,
};

const OPEN_TIMEOUT: Duration = Duration::from_secs(5);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Deserialize)]
pub struct Size {
    cols: u32,
    rows: u32,
}

impl Size {
    fn limited(self) -> (u32, u32) {
        (self.cols.clamp(2, 1000), self.rows.clamp(2, 1000))
    }
}

pub async fn open(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
    Query(size): Query<Size>,
    headers: HeaderMap,
    upgrade: WebSocketUpgrade,
) -> ApiResult<Response> {
    if !sockets::from_our_page(&headers) {
        return Err(ApiError::forbidden());
    }
    let (device, access) = devices::find(&app, &user, id)?;
    if !access.terminal {
        return Err(ApiError::forbidden());
    }
    let (cols, rows) = size.limited();
    let mut session = app.pool.session(&app, &device).await?;
    let mut channel = timeout(OPEN_TIMEOUT, session.terminal(cols, rows)).await;
    if !matches!(channel, Ok(Ok(_))) {
        // The connection may have died while idle, so try a fresh one once.
        app.pool.forget(&device);
        session = app.pool.session(&app, &device).await?;
        channel = timeout(OPEN_TIMEOUT, session.terminal(cols, rows)).await;
    }
    let mut channel = channel.map_err(|_| SshError::Timeout)??;
    app.db.log(user.id, "open terminal", &device.name)?;
    Ok(upgrade.on_upgrade(move |mut socket| async move {
        // Losing access also ends what is open, even while something is being sent.
        tokio::select! {
            () = sockets::until_refused(app, headers, id, |access| access.terminal) => {}
            () = pass_on(&mut socket, &mut channel) => {}
        }
        let _ = channel.close().await;
        let _ = timeout(CLOSE_TIMEOUT, socket.send(Message::Close(None))).await;
        // The connection stays open as long as the terminal.
        drop(session);
    }))
}

async fn pass_on(socket: &mut WebSocket, channel: &mut Channel<Msg>) {
    loop {
        let working = tokio::select! {
            typed = socket.recv() => match typed {
                Some(Ok(Message::Binary(data))) => channel.data_bytes(data).await.is_ok(),
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<Size>(&text) {
                    Ok(size) => {
                        let (cols, rows) = size.limited();
                        channel.window_change(cols, rows, 0, 0).await.is_ok()
                    }
                    Err(_) => true,
                },
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => true,
                Some(Ok(Message::Close(_)) | Err(_)) | None => false,
            },
            shown = channel.wait() => match shown {
                Some(ChannelMsg::Data { data } | ChannelMsg::ExtendedData { data, .. }) => {
                    socket.send(Message::Binary(data)).await.is_ok()
                }
                Some(ChannelMsg::Close) | None => false,
                Some(_) => true,
            },
        };
        if !working {
            break;
        }
    }
}
