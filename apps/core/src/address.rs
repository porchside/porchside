//! Finding the server from what someone types.

use std::{net::IpAddr, sync::Arc};

use qrcode::{EcLevel, QrCode, types::Color};

use crate::{Http, HttpRequest, Problem, Status};

/// Where Porchside answers if nobody has changed it.
const USUAL_PORT: &str = "8080";

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Found {
    /// Such as "<https://home.example.com>", without anything after it.
    pub address: String,
    pub status: Status,
}

/// Looks for Porchside at what someone typed, which can leave out most of it.
#[uniffi::export]
pub async fn find_server(typed: String, http: Arc<dyn Http>) -> Result<Found, Problem> {
    let mut problem = None;
    for address in candidates(&typed) {
        let request = HttpRequest {
            method: "GET".to_owned(),
            address: format!("{address}/api/status"),
            headers: Vec::new(),
            body: None,
            // Nothing may be there, and there are more to try.
            seconds: 6,
        };
        let answer = match http.send(request).await {
            Ok(answer) => answer,
            Err(error) => {
                // The first one is what they most likely meant.
                problem.get_or_insert(Problem::from(error));
                continue;
            }
        };
        if let Ok(status) = serde_json::from_slice::<Status>(&answer.body) {
            return Ok(Found { address, status });
        }
        problem = Some(Problem::Refused {
            status: answer.status,
            reason: "Something is at this address, but it isn't Porchside.".to_owned(),
        });
    }
    Err(problem.unwrap_or_else(|| Problem::Refused {
        status: 0,
        reason: "Type the address of your Porchside, such as home.example.com.".to_owned(),
    }))
}

/// What to try for an address, in this order.
fn candidates(typed: &str) -> Vec<String> {
    let typed = typed.trim();
    let (scheme, rest) = match typed.split_once("://") {
        Some((scheme, rest)) => (Some(scheme.to_ascii_lowercase()), rest),
        None => (None, typed),
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    // Programs don't agree about what anything else means in an address, so it
    // could lead somewhere else than what is checked and shown here.
    let is_known = |letter: char| letter.is_alphanumeric() || ".-_:[]".contains(letter);
    if host.is_empty() || !host.chars().all(is_known) {
        return Vec::new();
    }
    match scheme.as_deref() {
        Some(scheme @ ("http" | "https")) => return vec![format!("{scheme}://{host}")],
        Some(_) => return Vec::new(),
        None => {}
    }
    let (secure, open) = (format!("https://{host}"), format!("http://{host}"));
    if has_port(&host) {
        return if is_at_home(&host) {
            vec![open, secure]
        } else {
            vec![secure, open]
        };
    }
    let usual = format!("http://{host}:{USUAL_PORT}");
    if is_at_home(&host) {
        vec![usual, secure, open]
    } else {
        vec![secure, usual, open]
    }
}

fn has_port(host: &str) -> bool {
    host.rsplit_once(':').is_some_and(|(before, port)| {
        port.parse::<u16>().is_ok() && (!before.contains(':') || before.ends_with(']'))
    })
}

/// Whether only this home's or the private network's own devices can be there.
fn is_at_home(host: &str) -> bool {
    let name = if has_port(host) {
        host.rsplit_once(':').map_or(host, |(name, _)| name)
    } else {
        host
    };
    let name = name.trim_start_matches('[').trim_end_matches(']');
    match name.parse::<IpAddr>() {
        Ok(IpAddr::V4(address)) => {
            let [first, second, ..] = address.octets();
            address.is_loopback()
                || address.is_private()
                || address.is_link_local()
                // What Headscale and Tailscale give their devices.
                || (first == 100 && (64..128).contains(&second))
        }
        Ok(IpAddr::V6(address)) => {
            address.is_loopback() || address.is_unique_local() || address.is_unicast_link_local()
        }
        // These can lead anywhere.
        Err(_) if is_number(name) || !name.is_ascii() => false,
        Err(_) => {
            !name.contains('.')
                || [
                    ".local",
                    ".lan",
                    ".home",
                    ".internal",
                    ".home.arpa",
                    ".test",
                ]
                .iter()
                .any(|end| name.ends_with(end))
        }
    }
}

/// Old ways to write an address, such as 3232235777, 0x7f.1 or 010.1.2.3.
fn is_number(name: &str) -> bool {
    name.split('.').all(|part| {
        let digits = part.strip_prefix("0x").unwrap_or(part);
        digits.chars().all(|digit| digit.is_ascii_hexdigit())
            && part.starts_with(|first: char| first.is_ascii_digit())
    })
}

/// Whether others on the way could read what is sent to this address, passwords
/// too. The app has to ask before it signs in there.
#[uniffi::export]
pub fn is_exposed(address: String) -> bool {
    address
        .strip_prefix("http://")
        .is_some_and(|host| !is_at_home(host))
}

/// What a picture says that someone has scanned with the camera.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Invitation {
    pub address: String,
    pub secret: String,
}

/// Reads `porchside://pair?server=…&secret=…`, and the address of the page that
/// has such a link.
#[uniffi::export]
pub fn read_invitation(link: String) -> Option<Invitation> {
    let (address, secret) = if let Some(query) = link.strip_prefix("porchside://pair?") {
        let find = |name: &str| {
            query
                .split('&')
                .find_map(|part| part.strip_prefix(name)?.strip_prefix('='))
                .map(decode)
        };
        (find("server")?, find("secret")?)
    } else {
        let (address, secret) = link.split_once("/app#")?;
        (address.to_owned(), secret.to_owned())
    };
    let is_ours = address.starts_with("https://") || address.starts_with("http://");
    let mut found = candidates(&address);
    let is_secret = !secret.is_empty()
        && secret.len() <= 200
        && secret
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "-_".contains(letter));
    (is_ours && is_secret && found.len() == 1).then(|| Invitation {
        address: found.remove(0),
        secret,
    })
}

/// A picture for the camera of a phone, as rows of zeros and ones.
#[uniffi::export]
pub fn squares(text: String) -> Vec<String> {
    let Ok(code) = QrCode::with_error_correction_level(text, EcLevel::M) else {
        return Vec::new();
    };
    code.to_colors()
        .chunks(code.width())
        .map(|row| {
            row.iter()
                .map(|square: &Color| square.select('1', '0'))
                .collect()
        })
        .collect()
}

/// Makes text safe to use as a part of an address.
pub(crate) fn encode(text: &str) -> String {
    use std::fmt::Write;
    text.bytes().fold(String::new(), |mut done, byte| {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            done.push(char::from(byte));
        } else {
            let _ = write!(done, "%{byte:02X}");
        }
        done
    })
}

fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut done = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let code = (bytes[at] == b'%')
            .then(|| text.get(at + 1..at + 3))
            .flatten()
            .and_then(|code| u8::from_str_radix(code, 16).ok());
        done.push(match (code, bytes[at]) {
            (None, b'+') => b' ',
            (Some(byte), _) | (None, byte) => byte,
        });
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&done).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tries_what_people_mean() {
        assert_eq!(
            candidates(" Home.Example.com/ "),
            [
                "https://home.example.com",
                "http://home.example.com:8080",
                "http://home.example.com"
            ]
        );
        assert_eq!(candidates("192.168.1.5")[0], "http://192.168.1.5:8080");
        assert_eq!(candidates("nas:9000")[0], "http://nas:9000");
        assert_eq!(
            candidates("https://home.example.com/settings?x#y"),
            ["https://home.example.com"]
        );
        assert_eq!(candidates("müller.example")[0], "https://müller.example");
        for bad in [
            "",
            "ftp://home",
            "me@home.example.com",
            "two words",
            "http://evil.example\\.local",
            "http://evil.example%2f.local",
        ] {
            assert!(candidates(bad).is_empty(), "{bad}");
        }
    }

    #[test]
    fn knows_when_others_could_listen() {
        for (address, exposed) in [
            ("https://home.example.com", false),
            ("http://home.example.com", true),
            ("http://203.0.113.9:8080", true),
            ("http://192.168.1.5:8080", false),
            ("http://100.64.0.7", false),
            ("http://100.200.0.7", true),
            ("http://[fd7a::1]:8080", false),
            ("http://nas.local:8080", false),
            ("http://localhost:8080", false),
            ("http://server2", false),
            ("http://3405803785", true),
            ("http://0xcb00710a", true),
            ("http://３４０５８０３７８５", true),
            ("http://0313.0.0x71.9", true),
        ] {
            assert_eq!(is_exposed(address.to_owned()), exposed, "{address}");
        }
    }

    #[test]
    fn reads_invitations() {
        let wanted = Invitation {
            address: "https://home.example.com:8443".to_owned(),
            secret: "a-B_9".to_owned(),
        };
        let link = "porchside://pair?server=https%3A%2F%2Fhome.example.com%3A8443&secret=a-B_9";
        assert_eq!(read_invitation(link.to_owned()), Some(wanted.clone()));
        let page = "https://home.example.com:8443/app#a-B_9";
        assert_eq!(read_invitation(page.to_owned()), Some(wanted));
        for bad in [
            "https://home.example.com/",
            "https://home.example.com/app#",
            "porchside://pair?server=javascript%3Aalert&secret=a",
            "porchside://pair?server=https%3A%2F%2Fx&secret=a%0Ab",
            "porchside://pair?secret=a",
        ] {
            assert_eq!(read_invitation(bad.to_owned()), None, "{bad}");
        }
    }

    #[test]
    fn writes_addresses_that_survive() {
        let odd = "Fotos & Söhne/50% #1+2.jpg";
        assert_eq!(decode(&encode(odd)), odd);
        assert!(!encode(odd).contains(['&', '#', '+', ' ', '/']));
    }

    #[test]
    fn draws_squares() {
        let rows = squares("https://home.example.com/link#ABC-234".to_owned());
        assert!(rows.len() > 20);
        assert!(rows.iter().all(|row| row.len() == rows.len()));
        assert!(rows[0].starts_with("1111111"));
    }
}
