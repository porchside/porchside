//! Tokens that let an AI assistant use Porchside for one person.

use axum::{
    Json,
    extract::{Path, Request, State},
    http::{StatusCode, header},
    middleware::Next,
    response::Response,
};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    App,
    auth::{User, hash_token, new_token},
    error::{ApiError, ApiResult},
};

pub async fn list(State(app): State<App>, user: User) -> ApiResult<Json<Vec<Value>>> {
    let tokens = app.db.with(|db| {
        db.prepare(
            "SELECT id, name, created_at, used_at FROM tokens WHERE user_id = ?1 ORDER BY id",
        )?
        .query_map([user.id], |row| {
            Ok(json!({
                "id": row.get::<_, i64>(0)?,
                "name": row.get::<_, String>(1)?,
                "created_at": row.get::<_, i64>(2)?,
                "used_at": row.get::<_, Option<i64>>(3)?,
            }))
        })?
        .collect()
    })?;
    Ok(Json(tokens))
}

#[derive(Deserialize)]
pub struct NewToken {
    name: String,
}

/// The token is only ever shown in this reply.
pub async fn add(
    State(app): State<App>,
    user: User,
    Json(form): Json<NewToken>,
) -> ApiResult<Json<Value>> {
    let name = form.name.trim();
    if name.is_empty() {
        return Err(ApiError::bad("Give the token a name."));
    }
    let token = format!("porchside_{}", new_token());
    app.db.with(|db| {
        db.execute(
            "INSERT INTO tokens (user_id, name, token_hash) VALUES (?1, ?2, ?3)",
            (user.id, name, hash_token(&token)),
        )
    })?;
    app.db.log(user.id, "add token", name)?;
    Ok(Json(json!({ "token": token })))
}

pub async fn remove(
    State(app): State<App>,
    user: User,
    Path(id): Path<i64>,
) -> ApiResult<StatusCode> {
    app.db.with(|db| {
        db.execute(
            "DELETE FROM tokens WHERE id = ?1 AND user_id = ?2",
            [id, user.id],
        )
    })?;
    Ok(StatusCode::NO_CONTENT)
}

/// Lets a request through only with a token, and notes whose it is.
pub async fn require(
    State(app): State<App>,
    mut request: Request,
    next: Next,
) -> ApiResult<Response> {
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .ok_or_else(ApiError::sign_in)?;
    let user = app
        .db
        .with(|db| {
            db.query_row(
                "UPDATE tokens SET used_at = unixepoch() WHERE token_hash = ?1
                 RETURNING user_id",
                [hash_token(token.trim())],
                |row| row.get::<_, i64>(0),
            )
            .optional()
        })?
        .and_then(|id| User::load(&app, id).ok().flatten())
        .ok_or_else(ApiError::sign_in)?;
    request.extensions_mut().insert(user);
    Ok(next.run(request).await)
}
