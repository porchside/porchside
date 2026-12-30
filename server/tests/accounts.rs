use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode, header},
};
use http_body_util::BodyExt;
use porchside::{App, config::Config, db::Db, router};
use serde_json::{Value, json};
use tower::ServiceExt;

const PASSWORD: &str = "a long enough password";

fn server() -> Router {
    router(App {
        db: Db::in_memory().unwrap(),
        config: Arc::new(Config {
            data_dir: "/nowhere".into(),
            listen: "127.0.0.1:0".parse().unwrap(),
            public_url: Some("https://home.example.com".into()),
            setup_code: "the-code".into(),
        }),
        logins: Arc::default(),
    })
}

/// Returns the status, the body and the session cookie, if one was set.
async fn call(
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

async fn set_up(server: &Router) -> String {
    let form = json!({ "code": "the-code", "name": "Owner", "password": PASSWORD });
    let (status, _, cookie) = call(server, "POST", "/api/setup", "", form).await;
    assert_eq!(status, StatusCode::OK);
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Lax"));
    assert!(cookie.contains("Secure"));
    cookie.split(';').next().unwrap().to_owned()
}

#[tokio::test]
async fn setup_needs_the_code_and_works_once() {
    let server = server();
    let (_, status, _) = call(&server, "GET", "/api/status", "", Value::Null).await;
    assert_eq!(status["setup_needed"], true);

    let wrong = json!({ "code": "guess", "name": "Stranger", "password": PASSWORD });
    let (code, _, _) = call(&server, "POST", "/api/setup", "", wrong).await;
    assert_eq!(code, StatusCode::FORBIDDEN);

    let cookie = set_up(&server).await;
    let (_, status, _) = call(&server, "GET", "/api/status", &cookie, Value::Null).await;
    assert_eq!(status["setup_needed"], false);
    assert_eq!(status["user"]["name"], "Owner");
    assert_eq!(status["user"]["is_admin"], true);

    let again = json!({ "code": "the-code", "name": "Second", "password": PASSWORD });
    let (code, _, _) = call(&server, "POST", "/api/setup", "", again).await;
    assert_eq!(code, StatusCode::CONFLICT);
}

#[tokio::test]
async fn signing_out_ends_the_session() {
    let server = server();
    let cookie = set_up(&server).await;
    call(&server, "POST", "/api/logout", &cookie, Value::Null).await;
    let (code, _, _) = call(&server, "GET", "/api/users", &cookie, Value::Null).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn only_admins_manage_people() {
    let server = server();
    let owner = set_up(&server).await;

    let short = json!({ "name": "Mum", "password": "short" });
    let (code, _, _) = call(&server, "POST", "/api/users", &owner, short).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);

    let mum = json!({ "name": "Mum", "password": PASSWORD });
    let (code, _, _) = call(&server, "POST", "/api/users", &owner, mum.clone()).await;
    assert_eq!(code, StatusCode::OK);
    let same = json!({ "name": "mum", "password": PASSWORD });
    let (code, _, _) = call(&server, "POST", "/api/users", &owner, same).await;
    assert_eq!(code, StatusCode::CONFLICT);

    let (code, _, cookie) = call(&server, "POST", "/api/login", "", mum).await;
    assert_eq!(code, StatusCode::OK);
    let cookie = cookie.split(';').next().unwrap();
    for (method, path) in [("GET", "/api/users"), ("DELETE", "/api/users/1")] {
        let (code, _, _) = call(&server, method, path, cookie, Value::Null).await;
        assert_eq!(code, StatusCode::FORBIDDEN, "{method} {path}");
    }

    let (code, _, _) = call(&server, "DELETE", "/api/users/2", &owner, Value::Null).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let (code, _, _) = call(&server, "GET", "/api/users", cookie, Value::Null).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED, "removed people are signed out");
}

#[tokio::test]
async fn guessing_passwords_gets_slower() {
    let server = server();
    set_up(&server).await;
    let guess = json!({ "name": "Owner", "password": "wrong password" });
    for _ in 0..5 {
        let (code, _, _) = call(&server, "POST", "/api/login", "", guess.clone()).await;
        assert_eq!(code, StatusCode::UNAUTHORIZED);
    }
    let (code, _, _) = call(&server, "POST", "/api/login", "", guess).await;
    assert_eq!(code, StatusCode::TOO_MANY_REQUESTS);
}
