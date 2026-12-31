//! What everything that stays open over a WebSocket has in common.

use std::time::Duration;

use axum::http::{HeaderMap, header};
use tokio::time::interval;

use crate::{
    App,
    auth::find_user,
    devices::{self, Access},
};

const CHECK_ACCESS: Duration = Duration::from_secs(15);

/// Browsers let any website open a WebSocket, so only accept our own pages.
/// Apps name the server that they connect to in the same way.
pub fn from_our_page(headers: &HeaderMap) -> bool {
    let text = |name| headers.get(name).and_then(|value| value.to_str().ok());
    match (text(header::ORIGIN), text(header::HOST)) {
        (Some(origin), Some(host)) => origin
            .split_once("://")
            .is_some_and(|(_, address)| address.eq_ignore_ascii_case(host)),
        _ => false,
    }
}

/// Ends when someone may not use a device any more. Signing out, or changing
/// the password elsewhere, counts as well.
pub async fn until_refused(
    app: &App,
    headers: &HeaderMap,
    device: i64,
    may: impl Fn(&Access) -> bool,
) {
    let mut check = interval(CHECK_ACCESS);
    loop {
        check.tick().await;
        let Ok(Some(user)) = find_user(app, headers) else {
            return;
        };
        if !devices::find(app, &user, device).is_ok_and(|(_, access)| may(&access)) {
            return;
        }
    }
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
    fn only_our_own_pages_open_sockets() {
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
