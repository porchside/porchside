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
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use qrcode::{EcLevel, QrCode, types::Color};
use rand::RngExt;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    App,
    auth::{Client, User, hash_token, new_token, session_of, start_session, user_of},
    error::{ApiError, ApiResult},
};

const ASK_FOR: Duration = Duration::from_secs(10 * 60);
const OFFER_FOR: Duration = Duration::from_secs(5 * 60);
/// So many that a crowd of strangers can't push out the TV of someone else. All
/// of them together take a few megabytes.
const MOST: usize = 20_000;
/// From one address, or for one person.
const MOST_OF_ONE: usize = 10;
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
    /// The session of whoever said yes. This has to end with it, or someone
    /// who is signed out could come back this way.
    allowed_by: Option<String>,
}

/// What someone who is signed in made for their phone.
struct Offered {
    secret: String,
    user: i64,
    /// Where it was made. It ends with that session, as above.
    session: String,
    since: Instant,
}

/// Makes room for one more, by forgetting the oldest if there are too many.
fn make_room<T>(all: &mut Vec<T>, same: impl Fn(&T) -> bool) {
    if all.iter().filter(|one| same(one)).count() >= MOST_OF_ONE {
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
            allowed_by: None,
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
            one.code == code && one.allowed_by.is_none() && one.since.elapsed() < ASK_FOR
        })?;
        Some(work(&mut asked, place))
    }

    /// None if nobody waits with this, and otherwise the session of whoever said
    /// yes and the name, if anyone did.
    fn answer(&self, secret: &str) -> Option<Option<(String, String)>> {
        let secret = hash_token(secret);
        let mut asked = self.asked.lock().expect("pairing");
        let place = asked
            .iter()
            .position(|one| one.secret == secret && one.since.elapsed() < ASK_FOR)?;
        let session = asked[place].allowed_by.take();
        Some(session.map(|session| (session, asked.remove(place).name)))
    }

    fn offer(&self, user: i64, session: String) -> String {
        let mut offered = self.offered.lock().expect("pairing");
        offered.retain(|one| one.since.elapsed() < OFFER_FOR);
        make_room(&mut offered, |one| one.user == user);
        let secret = new_token();
        offered.push(Offered {
            secret: hash_token(&secret),
            user,
            session,
            since: Instant::now(),
        });
        secret
    }

    /// The session that it was made in.
    fn accept(&self, secret: &str) -> Option<String> {
        let secret = hash_token(secret);
        let mut offered = self.offered.lock().expect("pairing");
        let place = offered
            .iter()
            .position(|one| one.secret == secret && one.since.elapsed() < OFFER_FOR)?;
        Some(offered.remove(place).session)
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
    let Some((session, name)) = app.pairing.answer(&form.secret).ok_or_else(gone)? else {
        return Ok((StatusCode::ACCEPTED, Json(json!({ "waiting": true }))).into_response());
    };
    let user = user_of(&app, &session)?.ok_or_else(gone)?;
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
        let Asked { name, from, .. } = &asked[place];
        // Someone who sits in front of their TV can expect it to be close.
        json!({ "name": name, "address": from.to_string(), "near": is_near(*from, client.0) })
    });
    let found = found.ok_or_else(gone)?;
    app.logins.succeeded(client, &key);
    Ok(Json(found))
}

/// Whether two addresses can belong to the same home. Those that only exist in
/// private networks can.
fn is_near(one: IpAddr, other: IpAddr) -> bool {
    let is_private = |address: IpAddr| match address {
        IpAddr::V4(short) => {
            let [first, second, ..] = short.octets();
            short.is_private()
                || short.is_loopback()
                || short.is_link_local()
                // What Headscale and Tailscale give out.
                || (first == 100 && (64..128).contains(&second))
        }
        IpAddr::V6(long) => {
            long.is_loopback() || long.is_unique_local() || long.is_unicast_link_local()
        }
    };
    one == other || (is_private(one) && is_private(other))
}

#[derive(Deserialize)]
pub struct Answer {
    allow: bool,
}

pub async fn answer(
    State(app): State<App>,
    user: User,
    client: Client,
    headers: HeaderMap,
    Path(code): Path<String>,
    Json(form): Json<Answer>,
) -> ApiResult<StatusCode> {
    let key = format!(" pair {}", user.id);
    app.logins.attempt(client, &key)?;
    let name = app.pairing.with_code(&code, |asked, place| {
        if form.allow {
            asked[place].allowed_by = Some(session_of(&headers));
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
    headers: HeaderMap,
    Json(form): Json<Offer>,
) -> ApiResult<Json<Value>> {
    let address = form.address.trim_end_matches('/');
    let is_ours = address.starts_with("https://") || address.starts_with("http://");
    if !is_ours || address.len() > MAX_ADDRESS {
        return Err(ApiError::bad(
            "Open Porchside with its usual address first.",
        ));
    }
    let secret = app.pairing.offer(user.id, session_of(&headers));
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
    let session = app.pairing.accept(&form.secret).ok_or_else(gone)?;
    let user = user_of(&app, &session)?.ok_or_else(gone)?;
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
        let agree = |asked: &mut Vec<Asked>, place: usize| {
            asked[place].allowed_by = Some("mine".into());
        };
        assert!(pairing.with_code(&typed, agree).is_some());
        assert!(pairing.with_code(&typed, agree).is_none(), "it is taken");
        assert_eq!(pairing.answer(&other), Some(None));
        assert_eq!(
            pairing.answer(&secret),
            Some(Some(("mine".into(), "TV".into())))
        );
        assert_eq!(pairing.answer(&secret), None);
    }

    #[test]
    fn an_offer_works_once() {
        let pairing = Pairing::default();
        let secret = pairing.offer(3, "mine".into());
        assert_eq!(pairing.accept("guess"), None);
        assert_eq!(pairing.accept(&secret), Some("mine".into()));
        assert_eq!(pairing.accept(&secret), None);
    }

    #[test]
    fn a_stranger_is_far_away() {
        let near = |one: &str, other: &str| is_near(one.parse().unwrap(), other.parse().unwrap());
        assert!(near("203.0.113.5", "203.0.113.5"), "behind the same router");
        assert!(near("192.168.1.20", "100.64.0.3"));
        assert!(near("fd7a::1", "10.0.0.2"));
        assert!(!near("203.0.113.5", "192.168.1.20"));
        assert!(!near("192.168.1.20", "100.128.0.1"));
        assert!(!near("203.0.113.5", "203.0.113.6"));
        assert!(!near("2001:db8::", "fd7a::1"));
    }

    #[test]
    fn nobody_can_fill_it_up() {
        let pairing = Pairing::default();
        let (_, first) = pairing.ask("TV".into(), address(1));
        for number in 0..200 {
            pairing.ask("Many".into(), address(2 + number % 20));
        }
        assert_eq!(pairing.asked.lock().unwrap().len(), 20 * MOST_OF_ONE + 1);
        assert_eq!(
            pairing.answer(&first),
            Some(None),
            "others aren't pushed out"
        );
    }
}
