//! Subtitles while a film plays. The app asks which words belong to a moment and
//! draws them itself, so they look the same whatever plays the film.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde::Deserialize;

use crate::Server;

/// How many seconds to ask for when nothing is there yet, so that something shows soon.
const FIRST: f64 = 30.0;
/// And after that.
const MORE: f64 = 120.0;
/// How long before the end of what is there to ask for more.
const AHEAD: f64 = 45.0;
/// How long to wait after something went wrong.
const PAUSE: Duration = Duration::from_secs(5);

/// Something that is said.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Said {
    pub text: String,
    pub italic: bool,
}

/// When it starts and ends in milliseconds, and what is said.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
struct Line(i64, i64, String);

#[derive(Default)]
struct State {
    /// In the order that they are said.
    lines: Vec<Line>,
    known: HashSet<Line>,
    /// The parts of the film that are there, in seconds.
    ready: Vec<(f64, f64)>,
    loading: Option<(f64, f64)>,
    paused_until: Option<Instant>,
    shift: f64,
}

impl State {
    fn is_paused(&self) -> bool {
        self.paused_until
            .is_some_and(|until| Instant::now() < until)
    }

    /// How far everything is there from a moment on.
    fn ready_until(&self, at: f64) -> f64 {
        self.ready.iter().fold(at, |end, &(from, until)| {
            if from <= end && until > end {
                until
            } else {
                end
            }
        })
    }

    fn add(&mut self, from: f64, until: f64, lines: Vec<Line>) {
        self.ready.push((from, until));
        self.ready.sort_by(|a, b| a.0.total_cmp(&b.0));
        // What is said across the border of two parts comes with both.
        for line in lines {
            if self.known.insert(line.clone()) {
                self.lines.push(line);
            }
        }
        self.lines.sort_by_key(|line| (line.0, line.1));
    }
}

/// One of the subtitles of a film.
#[derive(uniffi::Object)]
pub struct Texts {
    server: Arc<Server>,
    media: i64,
    choice: i64,
    /// How long the film is, or 0 if nobody knows.
    length: f64,
    state: Mutex<State>,
}

#[uniffi::export]
impl Texts {
    /// The choice is the number from `text_choices`.
    #[uniffi::constructor]
    pub fn new(server: Arc<Server>, media: i64, choice: i64, length: f64) -> Arc<Self> {
        Arc::new(Self {
            server,
            media,
            choice,
            length,
            state: Mutex::default(),
        })
    }

    /// To call every second or so while the film plays, also before the last
    /// call has returned. It gets what will be needed soon, and says whether
    /// that is there.
    pub async fn follow(&self, time: f64) -> bool {
        let Some((from, seconds)) = self.wanted(time) else {
            // It goes on being missing until the next try.
            return !self.state().is_paused();
        };
        let found = self.load(from, seconds).await;
        let mut state = self.state();
        if state
            .loading
            .is_some_and(|loading| loading.0.total_cmp(&from).is_eq())
        {
            state.loading = None;
        }
        if let Some((until, lines)) = found {
            state.add(from, until, lines);
            return true;
        }
        state.paused_until = Some(Instant::now() + PAUSE);
        false
    }

    /// What is said at a moment.
    pub fn at(&self, time: f64) -> Vec<Said> {
        let state = self.state();
        let at = ((time - state.shift) * 1000.0) as i64;
        state
            .lines
            .iter()
            .take_while(|line| line.0 <= at)
            .filter(|line| line.1 > at)
            .map(|line| plain(&line.2))
            .filter(|said| !said.text.is_empty())
            .collect()
    }

    /// Moves them, in seconds. Negative is earlier.
    pub fn set_shift(&self, seconds: f64) {
        self.state().shift = seconds;
    }
}

impl Texts {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("subtitles")
    }

    fn wanted(&self, time: f64) -> Option<(f64, f64)> {
        let mut state = self.state();
        let at = (time - state.shift).max(0.0);
        let end = state.ready_until(at);
        if end - at > AHEAD || (self.length > 0.0 && end >= self.length - 1.0) {
            return None;
        }
        if let Some((from, until)) = state.loading
            && (from..until).contains(&end)
        {
            return None;
        }
        if state.is_paused() {
            return None;
        }
        let seconds = if end > at { MORE } else { FIRST };
        state.loading = Some((end, end + seconds));
        Some((end, seconds))
    }

    async fn load(&self, from: f64, seconds: f64) -> Option<(f64, Vec<Line>)> {
        #[derive(Deserialize)]
        struct Part {
            until: f64,
            lines: Vec<Line>,
        }
        let media = self.media;
        if self.choice > 0 {
            // A file next to the film is small enough to come as a whole.
            let path = format!("media/{media}/subtitles/{}", self.choice);
            let text = self.server.text(&path).await.ok()?;
            return Some((f64::INFINITY, read(&text)));
        }
        let index = -1 - self.choice;
        let path = format!("media/{media}/inside/{index}?from={from}&seconds={seconds}");
        let part: Part = self.server.get(&path).await.ok()?;
        Some((part.until, part.lines))
    }
}

/// Reads "01:02:03.456" or "02:03.456".
fn milliseconds(text: &str) -> Option<i64> {
    let (clock, fraction) = text.trim().split_once('.')?;
    let seconds = clock.split(':').try_fold(0, |sum, part| {
        part.parse::<i64>().ok().map(|part| sum * 60 + part)
    })?;
    Some(seconds * 1000 + fraction.parse::<i64>().ok()?)
}

/// Reads the `WebVTT` that the server makes of every file.
fn read(text: &str) -> Vec<Line> {
    text.replace("\r\n", "\n")
        .split("\n\n")
        .filter_map(|block| {
            let (before, words) = block.trim_matches('\n').split_once("-->")?;
            let start = milliseconds(before.lines().last()?)?;
            let (end, words) = words.split_once('\n').unwrap_or((words, ""));
            let end = milliseconds(end.split_whitespace().next()?)?;
            Some(Line(start, end, words.to_owned()))
        })
        .collect()
}

/// Takes the marks for bold, colours and the like out of a text.
fn plain(text: &str) -> Said {
    let italic = text.trim_start().starts_with("<i>") && text.trim_end().ends_with("</i>");
    let mut words = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        words.push_str(&rest[..at]);
        // A "<" that is only a sign has no end.
        let Some(end) = rest[at..].find('>') else {
            words.push_str(&rest[at..]);
            rest = "";
            break;
        };
        rest = &rest[at + end + 1..];
    }
    words.push_str(rest);
    let words = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&nbsp;", " "),
        ("&lrm;", ""),
        ("&rlm;", ""),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(words, |words, (code, sign)| words.replace(code, sign));
    Said {
        text: words.trim().to_owned(),
        italic,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Http, HttpError, HttpRequest, HttpResponse};

    /// Answers with a line for every ten seconds that are asked for.
    struct Film(Mutex<Vec<String>>);

    #[async_trait::async_trait]
    impl Http for Film {
        async fn send(&self, request: HttpRequest) -> Result<HttpResponse, HttpError> {
            let mut asked = self.0.lock().unwrap();
            asked.push(request.address.clone());
            if request.address.contains("subtitles") {
                return Ok(HttpResponse {
                    status: 200,
                    headers: Vec::new(),
                    body: b"WEBVTT\n\n1\n00:00:01.000 --> 00:00:02.500 line:80%\n<i>Hello</i>\n\n00:01:00.000 --> 00:01:02.000\nTwo &amp; two\nlines\n".to_vec(),
                });
            }
            if asked.len() == 2 {
                return Err(HttpError::NoAnswer);
            }
            let number = |name: &str| -> f64 {
                let (_, rest) = request.address.split_once(name).unwrap();
                rest.split('&').next().unwrap().parse().unwrap()
            };
            let (from, seconds) = (number("from="), number("seconds="));
            let lines: Vec<_> = (0..(seconds / 10.0) as i64)
                .map(|step| {
                    let start = (from * 1000.0) as i64 + step * 10_000;
                    serde_json::json!([start, start + 5000, format!("at {start}")])
                })
                .collect();
            let body = serde_json::json!({ "until": from + seconds, "lines": lines });
            Ok(HttpResponse {
                status: 200,
                headers: Vec::new(),
                body: body.to_string().into_bytes(),
            })
        }
    }

    fn texts(choice: i64) -> (Arc<Film>, Arc<Texts>) {
        let film = Arc::new(Film(Mutex::default()));
        let server = Server::new("http://nas".into(), None, film.clone());
        (film, Texts::new(server, 1, choice, 600.0))
    }

    fn said(texts: &Texts, time: f64) -> String {
        let all = texts.at(time);
        all.into_iter().map(|said| said.text).collect::<String>()
    }

    #[tokio::test]
    async fn reads_a_file_once() {
        let (film, texts) = texts(5);
        assert!(texts.follow(0.0).await);
        assert!(texts.follow(300.0).await);
        assert_eq!(film.0.lock().unwrap().len(), 1);
        assert_eq!(
            texts.at(1.5),
            [Said {
                text: "Hello".into(),
                italic: true
            }]
        );
        assert_eq!(said(&texts, 2.6), "");
        assert_eq!(said(&texts, 61.0), "Two & two\nlines");
        texts.set_shift(10.0);
        assert_eq!(said(&texts, 1.5), "");
        assert_eq!(said(&texts, 11.5), "Hello");
    }

    #[tokio::test]
    async fn stays_ahead_of_the_film() {
        let (film, texts) = texts(-1);
        assert!(texts.follow(0.0).await);
        assert_eq!(said(&texts, 21.0), "at 20000");
        assert_eq!(said(&texts, 26.0), "");
        // The second time fails, and then it waits before it tries again.
        assert!(!texts.follow(1.0).await);
        assert!(!texts.follow(2.0).await);
        assert_eq!(film.0.lock().unwrap().len(), 2);
        texts.state().paused_until = None;
        assert!(texts.follow(2.0).await);
        assert_eq!(said(&texts, 141.0), "at 140000");
        assert!(texts.follow(100.0).await);
        assert_eq!(film.0.lock().unwrap().len(), 3);
        // Somewhere else in the film.
        assert!(texts.follow(400.0).await);
        assert_eq!(said(&texts, 401.0), "at 400000");
        assert!(film.0.lock().unwrap()[3].ends_with("inside/0?from=400&seconds=30"));
    }

    #[test]
    fn takes_marks_out() {
        let text = |marked: &str| plain(marked).text;
        assert_eq!(
            text("<b>Hi</b> <font color=\"red\">there</font>"),
            "Hi there"
        );
        assert_eq!(text("1 < 2"), "1 < 2");
        assert_eq!(text("a &lt;b&gt; c"), "a <b> c");
        assert!(!plain("<i>One</i> two").italic);
    }
}
