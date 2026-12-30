//! The private network that devices are on, managed through Headscale.

use std::time::Duration;

use axum::{Json, extract::State};
use reqwest::Method;
use serde_json::{Value, json};

use crate::{
    App,
    auth::User,
    config::Headscale,
    error::{ApiError, ApiResult},
};

const TIMEOUT: Duration = Duration::from_secs(10);
/// Porchside's own place on the network, which isn't useful to add as a device.
const OWN_NAME: &str = "porchside";

impl Headscale {
    async fn ask(&self, method: Method, path: &str, body: Option<Value>) -> ApiResult<Value> {
        let unreachable = |error: reqwest::Error| {
            ApiError::new(
                axum::http::StatusCode::BAD_GATEWAY,
                format!("Can't use Headscale: {}.", error.without_url()),
            )
        };
        let key = self.key().map_err(ApiError::internal)?;
        let mut request = reqwest::Client::new()
            .request(method, format!("{}/api/v1/{path}", self.url))
            .timeout(TIMEOUT)
            .bearer_auth(key);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let reply = request.send().await.map_err(unreachable)?;
        reply
            .error_for_status()
            .map_err(unreachable)?
            .json()
            .await
            .map_err(unreachable)
    }

    async fn user_id(&self) -> ApiResult<Value> {
        let all = self.ask(Method::GET, "user", None).await?;
        let known = all["users"]
            .as_array()
            .and_then(|users| users.iter().find(|user| user["name"] == self.user));
        if let Some(user) = known {
            return Ok(user["id"].clone());
        }
        let form = json!({ "name": self.user });
        let made = self.ask(Method::POST, "user", Some(form)).await?;
        Ok(made["user"]["id"].clone())
    }
}

fn nodes(reply: &Value) -> Vec<Value> {
    let mut nodes: Vec<Value> = reply["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|node| node["givenName"] != OWN_NAME)
        .map(|node| {
            json!({
                "name": node["givenName"],
                "address": node["ipAddresses"][0],
                // Left out of the reply when it is false.
                "online": node["online"].as_bool().unwrap_or(false),
            })
        })
        .collect();
    nodes.sort_by_key(|node| {
        (
            node["online"] != true,
            node["name"].as_str().unwrap_or("").to_owned(),
        )
    });
    nodes
}

pub async fn show(State(app): State<App>, user: User) -> ApiResult<Json<Value>> {
    user.require_admin()?;
    let Some(headscale) = &app.config.headscale else {
        return Ok(Json(
            json!({ "enabled": false, "address": "", "nodes": [] }),
        ));
    };
    let reply = headscale.ask(Method::GET, "node", None).await?;
    Ok(Json(json!({
        "enabled": true,
        "address": headscale.login_server,
        "nodes": nodes(&reply),
    })))
}

/// Makes a key that lets one computer join the network, within an hour.
pub async fn add_key(State(app): State<App>, user: User) -> ApiResult<Json<Value>> {
    user.require_admin()?;
    let headscale = app
        .config
        .headscale
        .as_ref()
        .ok_or_else(|| ApiError::bad("This server isn't connected to Headscale."))?;
    let expiration: String = app.db.with(|db| {
        db.query_row(
            "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '+1 hour')",
            [],
            |row| row.get(0),
        )
    })?;
    let form = json!({
        "user": headscale.user_id().await?,
        "reusable": false,
        "ephemeral": false,
        "expiration": expiration,
    });
    let made = headscale
        .ask(Method::POST, "preauthkey", Some(form))
        .await?;
    app.db.log(user.id, "add network key", "")?;
    Ok(Json(json!({
        "address": headscale.login_server,
        "key": made["preAuthKey"]["key"],
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_what_is_on_first_and_leaves_out_porchside() {
        let reply = json!({ "nodes": [
            { "givenName": "attic", "ipAddresses": ["100.64.0.3", "fd7a::3"] },
            { "givenName": "porchside", "ipAddresses": ["100.64.0.1"], "online": true },
            { "givenName": "studio", "ipAddresses": ["100.64.0.2"], "online": true },
        ]});
        let found = nodes(&reply);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0]["name"], "studio");
        assert_eq!(found[1]["address"], "100.64.0.3");
        assert_eq!(found[1]["online"], false);
        assert!(nodes(&json!({})).is_empty());
    }
}
