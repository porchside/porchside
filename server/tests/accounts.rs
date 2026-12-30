mod common;

use axum::http::StatusCode;
use common::{PASSWORD, call, server, server_and_app, set_up};
use porchside::auth::reset_password;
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
    let assistant = json!({ "name": "Assistant" });
    call(&server, "POST", "/api/tokens", &here, assistant).await;
    let right = json!({ "current": PASSWORD, "next": "another long password" });
    let (code, _, _) = call(&server, "PUT", "/api/password", &here, right).await;
    assert_eq!(code, StatusCode::NO_CONTENT);

    let (code, _, _) = call(&server, "GET", "/api/users", &here, Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    let (_, tokens, _) = call(&server, "GET", "/api/tokens", &here, Value::Null).await;
    assert_eq!(tokens, json!([]), "assistants are disconnected");
    let (code, _, _) = call(&server, "GET", "/api/users", elsewhere, Value::Null).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    let (code, _, _) = call(&server, "POST", "/api/login", "", login).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_forgotten_password_can_be_replaced() {
    let (server, app) = server_and_app();
    let cookie = set_up(&server).await;
    let error = reset_password(&app.db, "Nobody").await.unwrap_err();
    assert!(error.to_string().contains("Owner"), "{error}");

    let password = reset_password(&app.db, "owner").await.unwrap();
    let (code, _, _) = call(&server, "GET", "/api/users", &cookie, Value::Null).await;
    assert_eq!(
        code,
        StatusCode::UNAUTHORIZED,
        "old browsers are signed out"
    );
    for (password, expected) in [
        (PASSWORD, StatusCode::UNAUTHORIZED),
        (password.as_str(), StatusCode::OK),
    ] {
        let login = json!({ "name": "Owner", "password": password });
        let (code, _, _) = call(&server, "POST", "/api/login", "", login).await;
        assert_eq!(code, expected);
    }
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

#[tokio::test]
async fn guessing_many_at_once_does_not_help() {
    let server = server();
    set_up(&server).await;
    let guesses = (0..40).map(|number| {
        let guess = json!({ "name": "Owner", "password": format!("wrong password {number}") });
        let server = server.clone();
        async move { call(&server, "POST", "/api/login", "", guess).await.0 }
    });
    let answers = futures_util::future::join_all(guesses).await;
    let checked = answers
        .iter()
        .filter(|code| **code == StatusCode::UNAUTHORIZED)
        .count();
    assert!(checked <= 6, "{checked} guesses were checked");
}
