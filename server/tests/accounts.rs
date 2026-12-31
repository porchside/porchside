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

#[tokio::test]
async fn a_tv_signs_in_with_a_code() {
    let server = server();
    let owner = set_up(&server).await;
    let name = json!({ "name": "Living room" });
    let (_, asked, _) = call(&server, "POST", "/api/pair", "", name).await;
    let path = format!("/api/pair/code/{}", asked["code"].as_str().unwrap());
    let secret = json!({ "secret": asked["secret"] });

    let finish = async || call(&server, "POST", "/api/pair/finish", "", secret.clone()).await;
    let (code, _, cookie) = finish().await;
    assert_eq!((code, cookie.as_str()), (StatusCode::ACCEPTED, ""));
    let (code, _, _) = call(&server, "GET", &path, "", Value::Null).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED, "only for who is signed in");
    let (code, found, _) = call(&server, "GET", &path, &owner, Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(found["name"], "Living room");

    let yes = json!({ "allow": true });
    let (code, _, _) = call(&server, "POST", &path, &owner, yes).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let (code, user, cookie) = finish().await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(user["name"], "Owner");
    let tv = cookie.split(';').next().unwrap();
    let (code, _, _) = finish().await;
    assert_eq!(code, StatusCode::NOT_FOUND, "it works once");

    let (_, sessions, _) = call(&server, "GET", "/api/sessions", &owner, Value::Null).await;
    let sessions = sessions.as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    assert_eq!(sessions[0]["this"], true);
    assert_eq!(sessions[1]["name"], "Living room");
    let path = format!("/api/sessions/{}", sessions[1]["id"]);
    let (code, _, _) = call(&server, "DELETE", &path, &owner, Value::Null).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let (code, _, _) = call(&server, "GET", "/api/users", tv, Value::Null).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn someone_can_say_no_to_a_code() {
    let server = server();
    let owner = set_up(&server).await;
    let name = json!({ "name": "Strange" });
    let (_, asked, _) = call(&server, "POST", "/api/pair", "", name).await;
    let path = format!("/api/pair/code/{}", asked["code"].as_str().unwrap());
    let no = json!({ "allow": false });
    call(&server, "POST", &path, &owner, no).await;
    let secret = json!({ "secret": asked["secret"] });
    let (code, _, _) = call(&server, "POST", "/api/pair/finish", "", secret).await;
    assert_eq!(code, StatusCode::NOT_FOUND);

    // Trying many codes gets slower.
    let mut last = StatusCode::OK;
    for _ in 0..8 {
        let path = "/api/pair/code/BBBBBB";
        (last, _, _) = call(&server, "GET", path, &owner, Value::Null).await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_phone_signs_in_with_a_picture() {
    let server = server();
    let owner = set_up(&server).await;
    let address = json!({ "address": "https://home.example.com" });
    let (code, _, _) = call(&server, "POST", "/api/pair/offer", "", address.clone()).await;
    assert_eq!(code, StatusCode::UNAUTHORIZED);
    let strange = json!({ "address": "javascript:alert(1)" });
    let (code, _, _) = call(&server, "POST", "/api/pair/offer", &owner, strange).await;
    assert_eq!(code, StatusCode::BAD_REQUEST);
    let (_, offer, _) = call(&server, "POST", "/api/pair/offer", &owner, address).await;
    let squares = offer["squares"].as_array().unwrap();
    assert!(
        squares
            .iter()
            .all(|row| row.as_str().unwrap().len() == squares.len())
    );
    let form = json!({ "secret": offer["secret"], "name": "Phone" });
    let (code, user, cookie) = call(&server, "POST", "/api/pair/accept", "", form.clone()).await;
    assert_eq!(code, StatusCode::OK);
    assert_eq!(user["name"], "Owner");
    let phone = cookie.split(';').next().unwrap();
    let (code, _, _) = call(&server, "GET", "/api/users", phone, Value::Null).await;
    assert_eq!(code, StatusCode::OK);
    let (code, _, _) = call(&server, "POST", "/api/pair/accept", "", form).await;
    assert_eq!(code, StatusCode::NOT_FOUND, "it works once");
}

#[tokio::test]
async fn nobody_comes_back_after_signing_out() {
    let server = server();
    let owner = set_up(&server).await;
    let person = json!({ "name": "Owner", "password": PASSWORD });
    let (_, _, cookie) = call(&server, "POST", "/api/login", "", person).await;
    let lost = cookie.split(';').next().unwrap();
    let address = json!({ "address": "https://home.example.com" });
    let (_, offer, _) = call(&server, "POST", "/api/pair/offer", lost, address.clone()).await;
    let (_, kept, _) = call(&server, "POST", "/api/pair/offer", &owner, address).await;
    let name = json!({ "name": "TV" });
    let (_, asked, _) = call(&server, "POST", "/api/pair", "", name).await;
    let path = format!("/api/pair/code/{}", asked["code"].as_str().unwrap());
    let (_, found, _) = call(&server, "GET", &path, lost, Value::Null).await;
    assert_eq!(found["near"], true, "{found}");
    let yes = json!({ "allow": true });
    let (code, _, _) = call(&server, "POST", &path, lost, yes).await;
    assert_eq!(code, StatusCode::NO_CONTENT);

    call(&server, "POST", "/api/logout", lost, Value::Null).await;
    let accept = |offer: Value| json!({ "secret": offer["secret"], "name": "Phone" });
    let (code, _, _) = call(&server, "POST", "/api/pair/accept", "", accept(offer)).await;
    assert_eq!(code, StatusCode::NOT_FOUND, "the offer ended as well");
    let secret = json!({ "secret": asked["secret"] });
    let (code, _, _) = call(&server, "POST", "/api/pair/finish", "", secret).await;
    assert_eq!(code, StatusCode::NOT_FOUND, "and so did the yes");
    let (code, _, _) = call(&server, "POST", "/api/pair/accept", "", accept(kept)).await;
    assert_eq!(code, StatusCode::OK, "others aren't affected");
}

#[tokio::test]
async fn whoever_keeps_coming_back_stays_signed_in() {
    let (server, app) = server_and_app();
    let cookie = set_up(&server).await;
    let (_, _, again) = call(&server, "GET", "/api/status", &cookie, Value::Null).await;
    assert_eq!(again, "", "not every time");
    let days = |count: i64| {
        let change =
            "UPDATE sessions SET used_at = unixepoch() - ?1, expires_at = unixepoch() + 60";
        app.db
            .with(|db| db.execute(change, [count * 86400]))
            .unwrap();
    };
    days(3);
    let (_, _, again) = call(&server, "GET", "/api/status", &cookie, Value::Null).await;
    assert!(again.starts_with(&cookie), "the same one goes on");
    let left: i64 = app
        .db
        .with(|db| {
            let left = "SELECT expires_at - unixepoch() FROM sessions";
            db.query_row(left, [], |row| row.get(0))
        })
        .unwrap();
    assert!(left > 30 * 86400, "{left}");
}
