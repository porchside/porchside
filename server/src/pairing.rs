//! Signing in on a device where typing a password is no fun.
//!
//! A TV shows a short code, and someone who is signed in elsewhere types it
//! there and says yes. For a phone it goes the other way around: the website
//! shows a picture that the phone's camera reads.

use std::{
    net::IpAddr,
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use qrcode::{EcLevel, QrCode, types::Color};
use rand::RngExt;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    App,
    auth::{Client, User, hash_token, new_token, start_session},
    error::{ApiError, ApiResult},
};

const ASK_FOR: Duration = Duration::from_secs(10 * 60);
const OFFER_FOR: Duration = Duration::from_secs(5 * 60);
const MOST: usize = 200;
const MOST_PER_ADDRESS: usize = 10;
/// Without letters and numbers that look alike, or that could make a word.
const LETTERS: &[u8] = b"BCDFGHJKLMNPQRSTVWXZ23456789";
const LENGTH: usize = 6;
const MAX_ADDRESS: usize = 200;

#[derive(Default)]
pub struct Pairing {
    asked: Mutex<Vec<Asked>>,
    offered: Mutex<Vec<Offered>>,
}

/// A TV that waits for someone to say yes.
struct Asked {
    code: String,
    secret: String,
    name: String,
    from: IpAddr,
    since: Instant,
    user: Option<i64>,
}

/// What someone who is signed in made for their phone.
struct Offered {
    secret: String,
    user: i64,
    since: Instant,
}

/// Makes room for one more, by forgetting the oldest if there are too many.
fn make_room<T>(all: &mut Vec<T>, same: impl Fn(&T) -> bool) {
    if all.iter().filter(|one| same(one)).count() >= MOST_PER_ADDRESS {
        let oldest = all.iter().position(&same).expect("there are some");
        all.remove(oldest);
    } else if all.len() >= MOST {
        all.remove(0);
    }
}

impl Pairing {
    fn ask(&self, name: String, from: IpAddr) -> (String, String) {
        let mut asked = self.asked.lock().expect("pairing");
        asked.retain(|one| one.since.elapsed() < ASK_FOR);
        make_room(&mut asked, |one| one.from == from);
        let code = loop {
            let mut random = rand::rng();
            let letters = (0..LENGTH).map(|_| LETTERS[random.random_range(0..LETTERS.len())]);
            let code: String = letters.map(char::from).collect();
            if asked.iter().all(|one| one.code != code) {
                break code;
            }
        };
        let secret = new_token();
        asked.push(Asked {
            code: code.clone(),
            secret: hash_token(&secret),
            name,
            from,
            since: Instant::now(),
            user: None,
        });
        (code, secret)
    }

    fn with_code<T>(
        &self,
        code: &str,
        work: impl FnOnce(&mut Vec<Asked>, usize) -> T,
    ) -> Option<T> {
        let code: String = code
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|letter| letter.to_ascii_uppercase())
            .collect();
        let mut asked = self.asked.lock().expect("pairing");
        let place = asked.iter().position(|one| {
            one.code == code && one.user.is_none() && one.since.elapsed() < ASK_FOR
        })?;
        Some(work(&mut asked, place))
    }

    /// None if nobody waits with this, and otherwise who said yes, if anyone.
    fn answer(&self, secret: &str) -> Option<Option<(i64, String)>> {
        let secret = hash_token(secret);
        let mut asked = self.asked.lock().expect("pairing");
        let place = asked
            .iter()
            .position(|one| one.secret == secret && one.since.elapsed() < ASK_FOR)?;
        Some(
            asked[place]
                .user
                .map(|user| (user, asked.remove(place).name)),
        )
    }

    fn offer(&self, user: i64) -> String {
        let mut offered = self.offered.lock().expect("pairing");
        offered.retain(|one| one.since.elapsed() < OFFER_FOR);
        make_room(&mut offered, |one| one.user == user);
        let secret = new_token();
        offered.push(Offered {
            secret: hash_token(&secret),
            user,
            since: Instant::now(),
        });
        secret
    }

    fn accept(&self, secret: &str) -> Option<i64> {
        let secret = hash_token(secret);
        let mut offered = self.offered.lock().expect("pairing");
        let place = offered
            .iter()
            .position(|one| one.secret == secret && one.since.elapsed() < OFFER_FOR)?;
        Some(offered.remove(place).user)
    }

    /// For when someone changes their password or is removed.
    pub fn forget(&self, user: i64) {
        self.asked
            .lock()
            .expect("pairing")
            .retain(|one| one.user != Some(user));
        self.offered
            .lock()
            .expect("pairing")
            .retain(|one| one.user != user);
    }
}

fn gone() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "This code isn't right, or too much time has passed. Get a new one.",
    )
}

#[derive(Deserialize)]
pub struct Named {
    name: String,
}

/// A TV asks for a code to show.
pub async fn ask(
    State(app): State<App>,
    client: Client,
    Json(form): Json<Named>,
) -> ApiResult<Json<Value>> {
    let name = crate::auth::name_of_device(&form.name);
    let (code, secret) = app.pairing.ask(name, client.0);
    Ok(Json(json!({
        "code": format!("{}-{}", &code[..LENGTH / 2], &code[LENGTH / 2..]),
        "secret": secret,
        "seconds": ASK_FOR.as_secs(),
    })))
}

#[derive(Deserialize)]
pub struct Secret {
    secret: String,
}

/// The TV looks whether someone said yes.
pub async fn finish(State(app): State<App>, Json(form): Json<Secret>) -> ApiResult<Response> {
    let Some((user, name)) = app.pairing.answer(&form.secret).ok_or_else(gone)? else {
        return Ok((StatusCode::ACCEPTED, Json(json!({ "waiting": true }))).into_response());
    };
    let user = User::load(&app, user)?.ok_or_else(gone)?;
    start_session(&app, user, &name)
}

/// Shows someone what they are about to say yes to.
pub async fn look(
    State(app): State<App>,
    user: User,
    client: Client,
    Path(code): Path<String>,
) -> ApiResult<Json<Value>> {
    // Someone who tries many codes has to wait longer and longer.
    let key = format!(" pair {}", user.id);
    app.logins.attempt(client, &key)?;
    let found = app.pairing.with_code(&code, |asked, place| {
        json!({ "name": asked[place].name, "address": asked[place].from.to_string() })
    });
    let found = found.ok_or_else(gone)?;
    app.logins.succeeded(client, &key);
    Ok(Json(found))
}

#[derive(Deserialize)]
pub struct Answer {
    allow: bool,
}

pub async fn answer(
    State(app): State<App>,
    user: User,
    client: Client,
    Path(code): Path<String>,
    Json(form): Json<Answer>,
) -> ApiResult<StatusCode> {
    let key = format!(" pair {}", user.id);
    app.logins.attempt(client, &key)?;
    let name = app.pairing.with_code(&code, |asked, place| {
        if form.allow {
            asked[place].user = Some(user.id);
            asked[place].name.clone()
        } else {
            asked.remove(place).name
        }
    });
    let name = name.ok_or_else(gone)?;
    app.logins.succeeded(client, &key);
    if form.allow {
        app.db.log(user.id, "sign in a device", &name)?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Offer {
    /// How the website was opened, because the phone has to find it as well.
    address: String,
}

/// Someone who is signed in wants to sign in on their phone too.
pub async fn offer(
    State(app): State<App>,
    user: User,
    Json(form): Json<Offer>,
) -> ApiResult<Json<Value>> {
    let address = form.address.trim_end_matches('/');
    let is_ours = address.starts_with("https://") || address.starts_with("http://");
    if !is_ours || address.len() > MAX_ADDRESS {
        return Err(ApiError::bad(
            "Open Porchside with its usual address first.",
        ));
    }
    let secret = app.pairing.offer(user.id);
    // Browsers don't send the part after the # anywhere.
    let squares = squares(&format!("{address}/app#{secret}")).map_err(ApiError::internal)?;
    Ok(Json(json!({
        "secret": secret,
        "seconds": OFFER_FOR.as_secs(),
        "squares": squares,
    })))
}

/// A picture that cameras can read, as rows of zeros and ones.
fn squares(text: &str) -> Result<Vec<String>, qrcode::types::QrError> {
    let code = QrCode::with_error_correction_level(text, EcLevel::M)?;
    let row = |row: &[Color]| row.iter().map(|square| square.select('1', '0')).collect();
    Ok(code.to_colors().chunks(code.width()).map(row).collect())
}

#[derive(Deserialize)]
pub struct Accept {
    secret: String,
    name: String,
}

/// The phone has read the picture.
pub async fn accept(State(app): State<App>, Json(form): Json<Accept>) -> ApiResult<Response> {
    let user = app.pairing.accept(&form.secret).ok_or_else(gone)?;
    let user = User::load(&app, user)?.ok_or_else(gone)?;
    let name = crate::auth::name_of_device(&form.name);
    app.db.log(user.id, "sign in a device", &name)?;
    start_session(&app, user, &name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(last: u8) -> IpAddr {
        [10, 0, 0, last].into()
    }

    #[test]
    fn a_code_works_once_and_only_for_who_asked() {
        let pairing = Pairing::default();
        let (code, secret) = pairing.ask("TV".into(), address(1));
        let (_, other) = pairing.ask("Other".into(), address(2));
        assert_eq!(pairing.answer("guess"), None);
        assert_eq!(pairing.answer(&secret), Some(None));

        let typed = format!(" {}-{}", code[..3].to_lowercase(), &code[3..]);
        let agree = |asked: &mut Vec<Asked>, place: usize| asked[place].user = Some(7);
        assert!(pairing.with_code(&typed, agree).is_some());
        assert!(pairing.with_code(&typed, agree).is_none(), "it is taken");
        assert_eq!(pairing.answer(&other), Some(None));
        assert_eq!(pairing.answer(&secret), Some(Some((7, "TV".into()))));
        assert_eq!(pairing.answer(&secret), None);
    }

    #[test]
    fn an_offer_works_once() {
        let pairing = Pairing::default();
        let secret = pairing.offer(3);
        assert_eq!(pairing.accept("guess"), None);
        assert_eq!(pairing.accept(&secret), Some(3));
        assert_eq!(pairing.accept(&secret), None);
        let secret = pairing.offer(3);
        pairing.forget(3);
        assert_eq!(pairing.accept(&secret), None);
    }

    #[test]
    fn nobody_can_fill_it_up() {
        let pairing = Pairing::default();
        let (_, first) = pairing.ask("TV".into(), address(1));
        for _ in 0..MOST {
            pairing.ask("Many".into(), address(2));
        }
        assert_eq!(pairing.asked.lock().unwrap().len(), MOST_PER_ADDRESS + 1);
        assert_eq!(
            pairing.answer(&first),
            Some(None),
            "others aren't pushed out"
        );
    }
}
