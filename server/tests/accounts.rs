mod common;

use axum::http::StatusCode;
use common::{PASSWORD, call, server, set_up};
use serde_json::{Value, json};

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
async fn changing_a_password_signs_out_other_browsers() {
    let server = server();
    let here = set_up(&server).await;
    let login = json!({ "name": "Owner", "password": PASSWORD });
    let (_, _, elsewhere) = call(&server, "POST", "/api/login", "", login.clone()).await;
    let elsewhere = elsewhere.split(';').next().unwrap();

    let wrong = json!({ "current": "not this one", "next": "another long password" });
    let (code, _, _) = call(&server, "PUT", "/api/password", &here, wrong).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let right = json!({ "current": PASSWORD, "next": "another long password" });
    let (code, _, _) = call(&server, "PUT", "/api/password", &here, right).await;
    assert_eq!(code, StatusCode::NO_CONTENT);

    let (code, _, _) = call(&server, "GET", "/api/users", &here, Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    let (code, _, _) = call(&server, "GET", "/api/users", elsewhere, Value::Null).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    let (code, _, _) = call(&server, "POST", "/api/login", "", login).await;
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
    assert_eq!(
        code,
        StatusCode::UNAUTHORIZED,
        "removed people are signed out"
    );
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
