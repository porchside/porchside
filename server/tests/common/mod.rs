#![allow(dead_code)] // Each test file uses a different part of this.

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use porchside::{App, config::Config, db::Db, router};
use serde_json::{Value, json};
use tower::ServiceExt;

pub const PASSWORD: &str = "a long enough password";

pub fn server() -> Router {
    server_and_app().0
}

pub fn server_and_app() -> (Router, App) {
    let config = Config {
        data_dir: "/nowhere".into(),
        listen: "127.0.0.1:0".parse().unwrap(),
        public_url: Some("https://home.example.com".into()),
        setup_code: "the-code".into(),
        conversions: 1,
        proxy: None,
        sandbox: None,
        headscale: None,
    };
    let app = App::with_db(config, Db::in_memory().unwrap()).unwrap();
    (router(app.clone()), app)
}

/// Returns the status, the body and the session cookie, if one was set.
pub async fn call(
    server: &Router,
    method: &str,
    path: &str,
    cookie: &str,
    body: Value,
) -> (StatusCode, Value, String) {
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let response = server.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let set_cookie = response
        .headers()
        .get(header::SET_COOKIE)
        .map(|value| value.to_str().unwrap().to_owned())
        .unwrap_or_default();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, body, set_cookie)
}

pub async fn set_up(server: &Router) -> String {
    let form = json!({ "code": "the-code", "name": "Owner", "password": PASSWORD });
    let (status, _, cookie) = call(server, "POST", "/api/setup", "", form).await;
    assert_eq!(status, StatusCode::OK);
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));
    assert!(cookie.contains("Secure"));
    cookie.split(';').next().unwrap().to_owned()
}
