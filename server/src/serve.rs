//! Accepts connections, with limits so that nobody can use up the server by
//! opening many of them or by sending very slowly.

use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{StatusCode, header},
    middleware::Next,
    response::Response,
};
use hyper::{body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::{net::TcpListener, sync::Semaphore, time::timeout};
use tower::ServiceExt;

use crate::{
    App,
    error::{ApiError, ApiResult},
    router,
};

const MAX_CONNECTIONS: usize = 1000;
const MAX_PER_ADDRESS: usize = 200;
/// Also how long a connection may wait for its next request.
const HEADER_TIMEOUT: Duration = Duration::from_secs(60);
const JSON_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_JSON: usize = 2 * 1024 * 1024;

/// Where a connection comes from.
#[derive(Clone, Copy)]
pub struct Peer(pub SocketAddr);

/// One of the connections from an address, counted until this is dropped.
struct Seat {
    address: IpAddr,
    all: Arc<Mutex<HashMap<IpAddr, usize>>>,
}

impl Seat {
    fn take(all: &Arc<Mutex<HashMap<IpAddr, usize>>>, address: IpAddr) -> Option<Self> {
        let mut counts = all.lock().expect("seats");
        let count = counts.entry(address).or_default();
        if *count >= MAX_PER_ADDRESS {
            return None;
        }
        *count += 1;
        Some(Self {
            address,
            all: all.clone(),
        })
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut counts = self.all.lock().expect("seats");
        if let Some(count) = counts.get_mut(&self.address) {
            *count -= 1;
            if *count == 0 {
                counts.remove(&self.address);
            }
        }
    }
}

pub async fn serve(listener: TcpListener, app: App) {
    // Everyone has the same address behind a proxy.
    let count_addresses = app.config.proxy.is_none();
    let router = router(app);
    let places = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let seats = Arc::default();
    loop {
        let place = places.clone().acquire_owned().await;
        let (stream, peer) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                // Such as too many open files, which can pass.
                tracing::warn!(%error, "couldn't accept a connection");
                tokio::time::sleep(Duration::from_millis(500)).await;
                continue;
            }
        };
        let seat = Seat::take(&seats, peer.ip());
        if seat.is_none() && count_addresses {
            continue;
        }
        let _ = stream.set_nodelay(true);
        let router = router.clone();
        tokio::spawn(async move {
            let _held = (place, seat);
            let service = service_fn(move |mut request: hyper::Request<Incoming>| {
                request.extensions_mut().insert(Peer(peer));
                router.clone().oneshot(request)
            });
            let connection = http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(HEADER_TIMEOUT)
                .serve_connection(TokioIo::new(stream), service)
                .with_upgrades();
            if let Err(error) = connection.await {
                tracing::debug!(%error, "a connection ended early");
            }
        });
    }
}

/// Reads small requests completely before anything else happens.
pub async fn read_json(request: Request, next: Next) -> ApiResult<Response> {
    let is_json = request
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|kind| kind.as_bytes().starts_with(b"application/json"));
    if !is_json {
        return Ok(next.run(request).await);
    }
    let (parts, body) = request.into_parts();
    let bytes = timeout(JSON_TIMEOUT, to_bytes(body, MAX_JSON))
        .await
        .map_err(|_| ApiError::new(StatusCode::REQUEST_TIMEOUT, "That took too long to arrive."))?
        .map_err(|_| ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "That's too much at once."))?;
    let request = Request::from_parts(parts, Body::from(bytes));
    Ok(next.run(request).await)
}
