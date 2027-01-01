//! How the app makes connections for this library. It uses what the device has
//! for that, so its certificates, proxies and VPNs work as everywhere else.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HttpRequest {
    pub method: String,
    pub address: String,
    pub headers: Vec<Header>,
    pub body: Option<Vec<u8>>,
    /// How long to wait for an answer.
    pub seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<Header>,
    pub body: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum HttpError {
    #[error("nothing answered")]
    NoAnswer,
    #[error("the certificate isn't trusted")]
    Untrusted,
    #[error("{reason}")]
    Other { reason: String },
}

impl From<uniffi::UnexpectedUniFFICallbackError> for HttpError {
    fn from(error: uniffi::UnexpectedUniFFICallbackError) -> Self {
        Self::Other {
            reason: error.reason,
        }
    }
}

/// Sends a request. It must not follow redirects or keep cookies.
#[uniffi::export(rust, foreign)]
#[async_trait::async_trait]
pub trait Http: Send + Sync {
    async fn send(&self, request: HttpRequest) -> Result<HttpResponse, HttpError>;
}

/// What went wrong, in words for the person who uses the app.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, uniffi::Error)]
pub enum Problem {
    #[error("{reason}")]
    Unreachable { reason: String },
    /// Someone has to sign in again.
    #[error("{reason}")]
    SignedOut { reason: String },
    #[error("{reason}")]
    Refused { status: u16, reason: String },
}

impl From<HttpError> for Problem {
    fn from(error: HttpError) -> Self {
        let reason = match error {
            HttpError::NoAnswer => "Can't reach Porchside. Check your connection.",
            HttpError::Untrusted => {
                "The certificate of this address isn't trusted here, so nothing was sent to it."
            }
            HttpError::Other { reason } => return Self::Unreachable { reason },
        };
        Self::Unreachable {
            reason: reason.to_owned(),
        }
    }
}

/// The words to show for a problem.
#[uniffi::export]
pub fn explain(problem: Problem) -> String {
    problem.to_string()
}

impl HttpResponse {
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|header| header.name.eq_ignore_ascii_case(name))
            .map(|header| header.value.as_str())
    }

    /// The answer, or what the server says is wrong.
    pub(crate) fn check(self) -> Result<Self, Problem> {
        if (200..300).contains(&self.status) {
            return Ok(self);
        }
        let told: Option<Value> = serde_json::from_slice(&self.body).ok();
        let reason = told
            .as_ref()
            .and_then(|told| told["error"].as_str())
            .unwrap_or("Something went wrong.")
            .to_owned();
        Err(match self.status {
            401 => Problem::SignedOut { reason },
            status => Problem::Refused { status, reason },
        })
    }
}
