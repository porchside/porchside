//! A terminal on a device, carried over a WebSocket.
//!
//! Binary messages are what is typed and shown. The only text message is a new
//! size, sent as {"cols": 80, "rows": 24}.

use std::sync::Arc;

use axum::{
    extract::{
        Path, Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    http::{HeaderMap, header},
    response::Response,
};
use russh::{Channel, ChannelMsg, client::Msg};
use serde::Deserialize;

use crate::{
    App,
    auth::User,
    devices,
    error::{ApiError, ApiResult},
    ssh::Session,
};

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

/// Browsers let any website open a WebSocket, so only accept our own pages.
fn from_our_page(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    match (text(header::ORIGIN), text(header::HOST)) {
        (Some(origin), Some(host)) => origin
            .split_once("://")
            .is_some_and(|(_, address)| address.eq_ignore_ascii_case(host)),
        _ => false,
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
    if !from_our_page(&headers) {
        return Err(ApiError::forbidden());
    }
    let (device, access) = devices::find(&app, &user, id)?;
    if !access.terminal {
        return Err(ApiError::forbidden());
    }
    let session = app.pool.session(&app, &device).await?;
    let (cols, rows) = size.limited();
    let channel = session.terminal(cols, rows).await?;
    app.db.log(user.id, "open terminal", &device.name)?;
    Ok(upgrade.on_upgrade(move |socket| carry(socket, channel, session)))
}

/// Holds the session so the connection stays open as long as the terminal.
async fn carry(mut socket: WebSocket, mut channel: Channel<Msg>, _session: Arc<Session>) {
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
    let _ = channel.close().await;
    let _ = socket.send(Message::Close(None)).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(origin: &str, host: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::ORIGIN, origin.parse().unwrap());
        headers.insert(header::HOST, host.parse().unwrap());
        headers
    }

    #[test]
    fn only_our_own_pages_open_terminals() {
        assert!(from_our_page(&headers(
            "https://home.example.com",
            "home.example.com"
        )));
        assert!(from_our_page(&headers(
            "http://10.0.0.2:8080",
            "10.0.0.2:8080"
        )));
        assert!(!from_our_page(&headers(
            "https://evil.example",
            "home.example.com"
        )));
        assert!(!from_our_page(&headers("null", "home.example.com")));
        assert!(!from_our_page(&HeaderMap::new()));
    }
}
