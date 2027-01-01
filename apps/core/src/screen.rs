//! The screen of a device: what the server tells about it, what to tell the
//! server, and which part of it is shown.
//!
//! The connection is a WebSocket to `screen_address`. The first message is
//! `sign_in_message`. After that, `hear` reads text messages, `parts` reads
//! binary ones, and everything that returns messages wants them sent.

use std::sync::{Arc, Mutex, MutexGuard};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde::Deserialize;
use serde_json::{Value, json};

/// The pointer stays this far from the edge while the screen is zoomed in.
const EDGE: f64 = 40.0;
const MOST_ZOOM: f64 = 6.0;
/// Devices don't take more letters than this at once.
const MOST_COPIED: usize = 1024 * 1024;

/// Something that the server says.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ScreenNews {
    /// A new size. Everything before it is gone.
    Size { width: u32, height: u32 },
    /// A new pointer, as a PNG picture, or empty if it is hidden. The place is
    /// the point of the picture that points.
    Pointer { x: u32, y: u32, picture: Vec<u8> },
    /// Someone copied text on the device.
    Copied { text: String },
    /// `sign_in` means that another password may work.
    Ended { reason: String, sign_in: bool },
    /// Something from a newer server.
    Unknown,
}

/// Phones have no room for more. The server makes larger ones smaller.
fn can_be_shown(width: u32, height: u32) -> bool {
    const MOST: u32 = 25_000_000;
    (1..=MOST).contains(&width.saturating_mul(height))
}

/// A part of the screen that changed, as a PNG or JPEG picture.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ScreenPart {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub picture: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, uniffi::Record)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
}

/// Where to draw the screen of the device in the window of the app.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    /// How many points of the window one of the device takes.
    pub scale: f64,
}

/// A key, named as browsers do: `KeyA` for the place on the keyboard, and "a"
/// or "A" for what it means there.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Key {
    pub code: String,
    pub key: String,
}

struct State {
    width: f64,
    height: f64,
    window: Spot,
    zoom: f64,
    /// How far the middle of the screen is from the middle of the window.
    moved: Spot,
    pointer: Spot,
    buttons: u8,
    held: Vec<Key>,
    /// Turns of the wheel that weren't enough for a step yet.
    turned: Spot,
}

#[derive(uniffi::Object)]
pub struct Screen {
    state: Mutex<State>,
}

impl State {
    fn scale(&self) -> f64 {
        if self.width <= 0.0 || self.height <= 0.0 {
            return 1.0;
        }
        (self.window.x / self.width).min(self.window.y / self.height) * self.zoom
    }

    /// Never shows more than there is.
    fn keep_inside(&mut self) {
        self.zoom = self.zoom.clamp(1.0, MOST_ZOOM);
        let scale = self.scale();
        let most = Spot {
            x: ((self.width * scale - self.window.x) / 2.0).max(0.0),
            y: ((self.height * scale - self.window.y) / 2.0).max(0.0),
        };
        self.moved.x = self.moved.x.clamp(-most.x, most.x);
        self.moved.y = self.moved.y.clamp(-most.y, most.y);
    }

    fn frame(&self) -> Frame {
        let scale = self.scale();
        Frame {
            x: (self.window.x - self.width * scale) / 2.0 + self.moved.x,
            y: (self.window.y - self.height * scale) / 2.0 + self.moved.y,
            scale,
        }
    }

    fn point(&mut self, to: Spot, buttons: u8) -> Option<String> {
        let to = Spot {
            x: to.x.clamp(0.0, (self.width - 1.0).max(0.0)),
            y: to.y.clamp(0.0, (self.height - 1.0).max(0.0)),
        };
        let place = |point: Spot| (point.x.round() as u32, point.y.round() as u32);
        let is_same = place(to) == place(self.pointer) && buttons == self.buttons;
        self.pointer = to;
        self.buttons = buttons;
        let (x, y) = place(to);
        (!is_same)
            .then(|| json!({ "type": "pointer", "x": x, "y": y, "buttons": buttons }).to_string())
    }

    fn key(&mut self, mut key: Key, down: bool) -> String {
        let place = self.held.iter().position(|held| held.code == key.code);
        match (down, place) {
            (true, Some(place)) => self.held[place] = key.clone(),
            (true, None) => self.held.push(key.clone()),
            // A letter that began with Shift may end without it.
            (false, Some(place)) => key = self.held.remove(place),
            (false, None) => {}
        }
        json!({ "type": "key", "code": key.code, "key": key.key, "down": down }).to_string()
    }
}

#[uniffi::export]
impl Screen {
    /// The size of the part of the window that shows the screen.
    #[uniffi::constructor]
    pub fn new(window_width: f64, window_height: f64) -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                width: 0.0,
                height: 0.0,
                window: Spot {
                    x: window_width.max(1.0),
                    y: window_height.max(1.0),
                },
                zoom: 1.0,
                moved: Spot::default(),
                pointer: Spot::default(),
                buttons: 0,
                held: Vec::new(),
                turned: Spot::default(),
            }),
        })
    }

    /// Also asks for a screen in the shape of the window, which not every
    /// device can do. Nothing of this is kept.
    pub fn sign_in_message(&self, username: String, password: String) -> String {
        let window = self.state().window;
        let shape = (window.x / window.y).clamp(1.25, 2.3);
        let height = window.y.min(window.x / shape).clamp(720.0, 1440.0);
        json!({
            "username": username,
            "password": password,
            "width": (height * shape).round() as u32,
            "height": height.round() as u32,
        })
        .to_string()
    }

    pub fn hear(&self, message: String) -> ScreenNews {
        #[derive(Deserialize)]
        #[serde(tag = "type", rename_all = "lowercase")]
        enum Told {
            Size { width: u32, height: u32 },
            Cursor { x: u32, y: u32, picture: String },
            Copied { text: String },
            Ended { error: String, sign_in: bool },
        }
        let Ok(told) = serde_json::from_str(&message) else {
            return ScreenNews::Unknown;
        };
        match told {
            Told::Size { width, height } if !can_be_shown(width, height) => ScreenNews::Ended {
                reason: "This screen can't be shown here.".to_owned(),
                sign_in: false,
            },
            Told::Size { width, height } => {
                let mut state = self.state();
                (state.width, state.height) = (width.into(), height.into());
                (state.zoom, state.moved) = (1.0, Spot::default());
                state.pointer = Spot {
                    x: f64::from(width) / 2.0,
                    y: f64::from(height) / 2.0,
                };
                ScreenNews::Size { width, height }
            }
            Told::Cursor { x, y, picture } => ScreenNews::Pointer {
                x,
                y,
                picture: BASE64_STANDARD.decode(picture).unwrap_or_default(),
            },
            Told::Copied { text } => ScreenNews::Copied { text },
            Told::Ended { error, sign_in } => ScreenNews::Ended {
                reason: error,
                sign_in,
            },
        }
    }

    /// The pictures in a binary message. Once they are drawn, `drawn_message`
    /// asks for the next ones.
    pub fn parts(&self, data: Vec<u8>) -> Vec<ScreenPart> {
        let mut found = Vec::new();
        let mut rest = data.as_slice();
        while let Some((head, after)) = rest.split_first_chunk::<12>() {
            let short = |at: usize| u32::from(u16::from_be_bytes([head[at], head[at + 1]]));
            let length = u32::from_be_bytes([head[8], head[9], head[10], head[11]]) as usize;
            let Some((picture, after)) = after.split_at_checked(length) else {
                break;
            };
            found.push(ScreenPart {
                x: short(0),
                y: short(2),
                width: short(4),
                height: short(6),
                picture: picture.to_vec(),
            });
            rest = after;
        }
        found
    }

    pub fn drawn_message(&self) -> String {
        json!({ "type": "drawn" }).to_string()
    }

    pub fn set_window(&self, width: f64, height: f64) {
        let mut state = self.state();
        state.window = Spot {
            x: width.max(1.0),
            y: height.max(1.0),
        };
        state.keep_inside();
    }

    pub fn frame(&self) -> Frame {
        self.state().frame()
    }

    /// Where the pointer is on the device.
    pub fn pointer(&self) -> Spot {
        self.state().pointer
    }

    /// What is at a place in the window.
    pub fn find(&self, x: f64, y: f64) -> Spot {
        let frame = self.frame();
        Spot {
            x: (x - frame.x) / frame.scale,
            y: (y - frame.y) / frame.scale,
        }
    }

    /// Moves the pointer to a place in the window. The buttons are 1 for the
    /// left, 2 for the middle and 4 for the right one, added together.
    pub fn point_at(&self, x: f64, y: f64, buttons: u8) -> Vec<String> {
        let to = self.find(x, y);
        self.state().point(to, buttons).into_iter().collect()
    }

    /// Moves the pointer by a distance in the window, as on a touchpad, and
    /// keeps it in view.
    pub fn move_by(&self, x: f64, y: f64, buttons: u8) -> Vec<String> {
        let mut state = self.state();
        // Slow movements are exact, and fast ones get far.
        let faster = (1.0 + x.hypot(y) / 14.0).min(2.5) / state.scale();
        let to = Spot {
            x: state.pointer.x + x * faster,
            y: state.pointer.y + y * faster,
        };
        let message = state.point(to, buttons);
        let (frame, pointer) = (state.frame(), state.pointer);
        let off = |at: f64, most: f64| {
            if at < EDGE {
                EDGE - at
            } else if at > most - EDGE {
                most - EDGE - at
            } else {
                0.0
            }
        };
        let window = state.window;
        state.moved.x += off(frame.x + pointer.x * frame.scale, window.x);
        state.moved.y += off(frame.y + pointer.y * frame.scale, window.y);
        state.keep_inside();
        message.into_iter().collect()
    }

    /// Clicks where the pointer is.
    pub fn click(&self, button: u8) -> Vec<String> {
        let mut state = self.state();
        let place = state.pointer;
        [0, button, 0]
            .into_iter()
            .filter_map(|buttons| state.point(place, buttons))
            .collect()
    }

    /// Presses or lets go of buttons where the pointer is.
    pub fn press(&self, buttons: u8) -> Vec<String> {
        let mut state = self.state();
        let place = state.pointer;
        state.point(place, buttons).into_iter().collect()
    }

    /// Turns the wheel by a distance in the window. More than 0 goes down.
    pub fn scroll(&self, x: f64, y: f64) -> Vec<String> {
        const STEP: f64 = 28.0;
        let mut state = self.state();
        let turned = Spot {
            x: state.turned.x + x,
            y: state.turned.y + y,
        };
        let steps = Spot {
            x: (turned.x / STEP).trunc(),
            y: (turned.y / STEP).trunc(),
        };
        state.turned = Spot {
            x: turned.x - steps.x * STEP,
            y: turned.y - steps.y * STEP,
        };
        if steps == Spot::default() {
            return Vec::new();
        }
        vec![json!({ "type": "wheel", "x": steps.x as i32, "y": steps.y as i32 }).to_string()]
    }

    /// Zooms around a place in the window, which may have moved as well.
    pub fn zoom(&self, by: f64, x: f64, y: f64, moved: Spot) {
        let mut state = self.state();
        let zoom = (state.zoom * by).clamp(1.0, MOST_ZOOM);
        let by = zoom / state.zoom;
        let from = Spot {
            x: x - state.window.x / 2.0,
            y: y - state.window.y / 2.0,
        };
        state.zoom = zoom;
        state.moved = Spot {
            x: from.x - (from.x - state.moved.x) * by + moved.x,
            y: from.y - (from.y - state.moved.y) * by + moved.y,
        };
        state.keep_inside();
    }

    pub fn is_zoomed(&self) -> bool {
        self.state().zoom > 1.01
    }

    pub fn key(&self, key: Key, down: bool) -> String {
        self.state().key(key, down)
    }

    /// Presses keys together, such as Control and C, and lets go of them.
    pub fn shortcut(&self, keys: Vec<Key>) -> Vec<String> {
        let mut state = self.state();
        let mut messages: Vec<String> = Vec::with_capacity(keys.len() * 2);
        for key in &keys {
            messages.push(state.key(key.clone(), true));
        }
        for key in keys.into_iter().rev() {
            messages.push(state.key(key, false));
        }
        messages
    }

    /// Letters from a keyboard on the screen of a phone, or from a remote.
    pub fn type_message(&self, text: String) -> String {
        json!({ "type": "text", "text": text }).to_string()
    }

    /// Puts text into the clipboard of the device, if it isn't too long for it.
    pub fn copy_message(&self, text: String) -> Option<String> {
        (text.chars().count() <= MOST_COPIED)
            .then(|| json!({ "type": "copied", "text": text }).to_string())
    }

    /// For when someone leaves the app with keys or buttons held.
    pub fn let_go(&self) -> Vec<String> {
        let mut state = self.state();
        let held = state.held.clone();
        let mut messages: Vec<String> = held.into_iter().map(|key| state.key(key, false)).collect();
        if state.buttons != 0 {
            let place = state.pointer;
            messages.extend(state.point(place, 0));
        }
        messages
    }
}

impl Screen {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("screen")
    }
}

/// The key that types a letter on an American keyboard, for shortcuts.
#[uniffi::export]
pub fn key_for_letter(letter: String) -> Option<Key> {
    let mut letters = letter.chars();
    let (Some(first), None) = (letters.next(), letters.next()) else {
        return None;
    };
    let lower = first.to_ascii_lowercase();
    let code = match lower {
        'a'..='z' => format!("Key{}", lower.to_ascii_uppercase()),
        '0'..='9' => format!("Digit{lower}"),
        ' ' => "Space".to_owned(),
        '-' => "Minus".to_owned(),
        '=' | '+' => "Equal".to_owned(),
        ',' => "Comma".to_owned(),
        '.' => "Period".to_owned(),
        '/' => "Slash".to_owned(),
        _ => return None,
    };
    Some(Key {
        code,
        key: lower.to_string(),
    })
}

/// Copying is Command and C on a Mac, but Control and C everywhere else. Hands
/// know their own keyboard, so the keys change places if the device is different.
#[uniffi::export]
pub fn translate_key(key: Key, own_is_mac: bool, device_os: String) -> Key {
    let to_mac = device_os == "macos";
    if own_is_mac == to_mac {
        return key;
    }
    let (from, to) = match key.key.as_str() {
        "Meta" => ("Meta", "Control"),
        "Control" if to_mac => ("Control", "Meta"),
        _ => return key,
    };
    Key {
        code: key.code.replace(from, to),
        key: to.to_owned(),
    }
}

/// Reads messages again, for tests in the apps.
#[uniffi::export]
pub fn message_kind(message: String) -> String {
    serde_json::from_str::<Value>(&message)
        .ok()
        .and_then(|told| Some(told["type"].as_str()?.to_owned()))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Arc<Screen> {
        let screen = Screen::new(400.0, 800.0);
        let news = screen.hear(r#"{"type":"size","width":1600,"height":900}"#.to_owned());
        assert_eq!(
            news,
            ScreenNews::Size {
                width: 1600,
                height: 900
            }
        );
        screen
    }

    fn read(messages: &[String]) -> Vec<Value> {
        messages
            .iter()
            .map(|message| serde_json::from_str(message).unwrap())
            .collect()
    }

    #[test]
    fn texts_that_are_too_long_stay_here() {
        let screen = screen();
        let copied = screen.copy_message("a \"word\"".into()).unwrap();
        assert_eq!(
            read(&[copied]),
            [json!({ "type": "copied", "text": "a \"word\"" })]
        );
        // What counts is how many letters there are, not how much room they need.
        assert!(screen.copy_message("\u{e9}".repeat(MOST_COPIED)).is_some());
        assert!(screen.copy_message("a".repeat(MOST_COPIED + 1)).is_none());
    }

    #[test]
    fn hears_the_server() {
        let screen = screen();
        let news = screen.hear(r#"{"type":"cursor","x":1,"y":2,"picture":"AQI="}"#.to_owned());
        assert_eq!(
            news,
            ScreenNews::Pointer {
                x: 1,
                y: 2,
                picture: vec![1, 2]
            }
        );
        let news = screen.hear(r#"{"type":"ended","error":"No.","sign_in":true}"#.to_owned());
        assert_eq!(
            news,
            ScreenNews::Ended {
                reason: "No.".into(),
                sign_in: true
            }
        );
        assert_eq!(screen.hear("{}".into()), ScreenNews::Unknown);
        for size in [(0, 800), (32766, 32766), (u32::MAX, u32::MAX)] {
            let (width, height) = size;
            let told = format!(r#"{{"type":"size","width":{width},"height":{height}}}"#);
            assert!(
                matches!(screen.hear(told), ScreenNews::Ended { .. }),
                "{size:?}"
            );
        }
    }

    #[test]
    fn reads_parts() {
        let screen = screen();
        let mut data = vec![0, 1, 0, 2, 0, 3, 0, 4, 0, 0, 0, 2, 8, 9];
        data.extend([1, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 1, 7]);
        let parts = screen.parts(data.clone());
        assert_eq!((parts[0].x, parts[0].y), (1, 2));
        assert_eq!((parts[0].width, parts[0].height), (3, 4));
        assert_eq!(parts[0].picture, [8, 9]);
        assert_eq!((parts[1].x, parts[1].picture.as_slice()), (256, &[7][..]));
        // A message that was cut off.
        data.truncate(20);
        assert_eq!(screen.parts(data).len(), 1);
    }

    #[test]
    fn fits_and_zooms() {
        let screen = screen();
        let frame = screen.frame();
        assert_eq!((frame.x, frame.y, frame.scale), (0.0, 287.5, 0.25));
        assert_eq!(screen.find(200.0, 400.0), Spot { x: 800.0, y: 450.0 });
        // What is under the fingers stays there.
        let before = screen.find(100.0, 350.0);
        screen.zoom(2.0, 100.0, 350.0, Spot::default());
        let after = screen.find(100.0, 350.0);
        assert!((before.x - after.x).abs() < 0.01, "{before:?} {after:?}");
        assert!(screen.is_zoomed());
        // It never leaves the window.
        screen.zoom(1.0, 0.0, 0.0, Spot { x: 9e9, y: 0.0 });
        assert_eq!(screen.frame().x, 0.0);
        screen.zoom(0.01, 0.0, 0.0, Spot::default());
        assert_eq!(screen.frame(), frame);
    }

    #[test]
    fn points_and_clicks() {
        let screen = screen();
        let told = read(&screen.point_at(200.0, 300.0, 1));
        assert_eq!(
            told[0],
            json!({ "type": "pointer", "x": 800, "y": 50, "buttons": 1 })
        );
        assert!(screen.point_at(200.0, 300.0, 1).is_empty());
        // Outside of the screen is its edge.
        let told = read(&screen.point_at(0.0, 0.0, 0));
        assert_eq!((&told[0]["x"], &told[0]["y"]), (&json!(0), &json!(0)));
        let told = read(&screen.click(4));
        let buttons: Vec<_> = told.iter().map(|one| one["buttons"].clone()).collect();
        assert_eq!(buttons, [4, 0]);
    }

    #[test]
    fn follows_the_pointer_when_zoomed_in() {
        let screen = screen();
        screen.zoom(4.0, 200.0, 400.0, Spot::default());
        for _ in 0..200 {
            screen.move_by(12.0, 0.0, 0);
        }
        assert_eq!(screen.pointer().x, 1599.0);
        let frame = screen.frame();
        assert!(
            (frame.x + 1600.0 * frame.scale - 400.0).abs() < 1.0,
            "{frame:?}"
        );
    }

    #[test]
    fn turns_the_wheel_in_steps() {
        let screen = screen();
        assert!(screen.scroll(0.0, 20.0).is_empty());
        let told = read(&screen.scroll(0.0, 20.0));
        assert_eq!(told[0], json!({ "type": "wheel", "x": 0, "y": 1 }));
    }

    #[test]
    fn lets_go_of_what_is_held() {
        let screen = screen();
        let key = |code: &str, key: &str| Key {
            code: code.into(),
            key: key.into(),
        };
        screen.key(key("ShiftLeft", "Shift"), true);
        screen.key(key("KeyA", "A"), true);
        let told = read(&[screen.key(key("KeyA", "a"), false)]);
        assert_eq!(told[0]["key"], "A");
        screen.press(1);
        let told = read(&screen.let_go());
        assert_eq!(
            told[0],
            json!({ "type": "key", "code": "ShiftLeft", "key": "Shift", "down": false })
        );
        assert_eq!(told[1]["buttons"], 0);
        assert!(screen.let_go().is_empty());
        let copy = vec![
            key("ControlLeft", "Control"),
            key_for_letter("C".into()).unwrap(),
        ];
        let told = read(&screen.shortcut(copy));
        assert_eq!(told.len(), 4);
        assert_eq!(
            told[2],
            json!({ "type": "key", "code": "KeyC", "key": "c", "down": false })
        );
    }

    #[test]
    fn swaps_command_and_control() {
        let meta = Key {
            code: "MetaLeft".into(),
            key: "Meta".into(),
        };
        let control = Key {
            code: "ControlLeft".into(),
            key: "Control".into(),
        };
        assert_eq!(translate_key(meta.clone(), true, "windows".into()), control);
        assert_eq!(translate_key(meta.clone(), true, "macos".into()), meta);
        assert_eq!(translate_key(control.clone(), false, "macos".into()), meta);
        assert_eq!(
            translate_key(control.clone(), true, "linux".into()),
            control
        );
    }

    #[test]
    fn asks_for_a_useful_size() {
        let told = |width, height| -> Value {
            let message = Screen::new(width, height).sign_in_message("maya".into(), String::new());
            serde_json::from_str(&message).unwrap()
        };
        // A phone that is held upright would make everything tiny.
        assert_eq!(told(400.0, 800.0)["height"], 720);
        assert_eq!(told(400.0, 800.0)["width"], 900);
        assert_eq!(told(1920.0, 1080.0)["width"], 1920);
    }
}
