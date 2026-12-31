//! What is copied on a Mac. Its screen sharing only passes that on to Apple's
//! own app, so this asks the Mac itself, through SSH. Both have to be the same
//! account, because each one has a clipboard of its own.

use std::{sync::Arc, time::Duration};

use tokio::{task::JoinHandle, time::sleep};

use super::{Said, picture::View};
use crate::ssh::Session;

/// How long an app may take to copy something.
const PAUSE: Duration = Duration::from_millis(400);
// Without this, they only know the letters of English.
const COPY: &str = "LC_CTYPE=UTF-8 pbcopy";
const PASTE: &str = "LC_CTYPE=UTF-8 pbpaste";

pub struct Pasteboard {
    session: Arc<Session>,
    view: Arc<View>,
    /// Whether the Command key is held.
    command: bool,
    looking: Option<JoinHandle<()>>,
}

impl Pasteboard {
    pub fn new(session: Arc<Session>, view: Arc<View>) -> Self {
        Self {
            session,
            view,
            command: false,
            looking: None,
        }
    }

    /// Follows what someone does. The result is whether nothing else has to
    /// happen for it.
    pub async fn notice(&mut self, said: &Said) -> bool {
        match said {
            Said::Copied { text } => {
                let done = self.session.run_with(COPY, text.as_bytes()).await;
                return done.is_ok_and(|done| done.code == Some(0));
            }
            Said::Key { code, down, .. } => match code.as_str() {
                "MetaLeft" | "MetaRight" => self.command = *down,
                "KeyC" | "KeyX" if self.command && *down => self.look(),
                _ => {}
            },
            _ => {}
        }
        false
    }

    /// Shows what was copied, once it is there.
    fn look(&mut self) {
        let (session, view) = (self.session.clone(), self.view.clone());
        let looking = tokio::spawn(async move {
            sleep(PAUSE).await;
            match session.run(PASTE).await {
                Ok(found) if found.code == Some(0) && !found.text.is_empty() => {
                    view.copied(found.text);
                }
                other => {
                    let code = other.map(|found| found.code);
                    tracing::debug!(?code, "nothing was copied on the Mac");
                }
            }
        });
        self.stop();
        self.looking = Some(looking);
    }

    fn stop(&mut self) {
        if let Some(looking) = self.looking.take() {
            looking.abort();
        }
    }
}

impl Drop for Pasteboard {
    fn drop(&mut self) {
        self.stop();
    }
}
