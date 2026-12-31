//! What fingers mean on the screen of a computer.
//!
//! Usually, a tap clicks where it is, one finger scrolls, and holding still for a
//! moment is the right button, or drags if the finger moves after that. As a
//! touchpad, one finger moves the pointer instead, two scroll, and a tap clicks
//! where the pointer is. Two fingers always zoom.

use std::sync::{Arc, Mutex};

use crate::{Point, Screen};

/// Moving less than this is still a tap.
const TAP: f64 = 10.0;

#[derive(Default)]
struct State {
    fingers: Vec<(i64, Point)>,
    first: Point,
    /// How many fingers there were at once since the first came down.
    most: usize,
    moved: bool,
    holding: bool,
    zooming: bool,
}

impl State {
    fn middle(&self) -> Point {
        let count = self.fingers.len().max(1) as f64;
        let sum = |part: fn(&Point) -> f64| {
            self.fingers
                .iter()
                .map(|(_, place)| part(place))
                .sum::<f64>()
        };
        Point {
            x: sum(|place| place.x) / count,
            y: sum(|place| place.y) / count,
        }
    }

    fn apart(&self) -> f64 {
        match self.fingers.as_slice() {
            [(_, one), (_, other), ..] => (one.x - other.x).hypot(one.y - other.y),
            _ => 0.0,
        }
    }
}

/// Follows the fingers on a screen. Everything returns messages to send.
#[derive(uniffi::Object)]
pub struct Fingers {
    screen: Arc<Screen>,
    touchpad: Mutex<bool>,
    state: Mutex<State>,
}

#[uniffi::export]
impl Fingers {
    #[uniffi::constructor]
    pub fn new(screen: Arc<Screen>) -> Arc<Self> {
        Arc::new(Self {
            screen,
            touchpad: Mutex::new(false),
            state: Mutex::default(),
        })
    }

    pub fn set_touchpad(&self, on: bool) {
        *self.touchpad.lock().expect("touchpad") = on;
    }

    /// A finger comes down. Whether to call `hold` 450 milliseconds later,
    /// unless a finger has moved, come or gone until then.
    pub fn down(&self, finger: i64, x: f64, y: f64) -> bool {
        let mut state = self.state.lock().expect("fingers");
        let place = Point { x, y };
        state.fingers.retain(|(other, _)| *other != finger);
        state.fingers.push((finger, place));
        if state.fingers.len() > 1 {
            state.most = state.most.max(state.fingers.len());
            return false;
        }
        *state = State {
            fingers: std::mem::take(&mut state.fingers),
            first: place,
            most: 1,
            ..State::default()
        };
        true
    }

    /// Someone held still. The app can answer with a short buzz if this is true.
    pub fn hold(&self) -> bool {
        let mut state = self.state.lock().expect("fingers");
        let still = state.fingers.len() == 1 && state.most == 1 && !state.moved;
        state.holding |= still;
        still
    }

    pub fn moved(&self, finger: i64, x: f64, y: f64) -> Vec<String> {
        let touchpad = self.is_touchpad();
        let mut state = self.state.lock().expect("fingers");
        let Some(place) = state.fingers.iter().position(|(other, _)| *other == finger) else {
            return Vec::new();
        };
        let (center, distance) = (state.middle(), state.apart());
        let before = state.fingers[place].1;
        state.fingers[place].1 = Point { x, y };
        let is_still = (x - state.first.x).hypot(y - state.first.y) < TAP;
        if !state.moved && state.fingers.len() == 1 && is_still {
            // So that the rest of the way isn't lost.
            state.fingers[place].1 = before;
            return Vec::new();
        }
        let now = state.middle();
        let by = Point {
            x: now.x - center.x,
            y: now.y - center.y,
        };
        let mut messages = Vec::new();
        if !state.moved && state.holding && !touchpad {
            let first = state.first;
            messages.extend(self.screen.point_at(first.x, first.y, 0));
            messages.extend(self.screen.point_at(first.x, first.y, 1));
        }
        state.moved = true;
        if state.fingers.len() >= 2 {
            let factor = if distance > 0.0 {
                state.apart() / distance
            } else {
                1.0
            };
            // Fingers that scroll never stay exactly as far apart as they were.
            state.zooming |= (factor - 1.0).abs() > 0.025;
            if state.zooming {
                self.screen.zoom(factor, now.x, now.y, by);
            } else {
                messages.extend(self.screen.scroll(-by.x, -by.y));
            }
        } else if state.most > 1 {
            // The last of several fingers that leave.
        } else if touchpad {
            messages.extend(self.screen.move_by(by.x, by.y, u8::from(state.holding)));
        } else if state.holding {
            messages.extend(self.screen.point_at(x, y, 1));
        } else {
            messages.extend(self.screen.scroll(-by.x, -by.y));
        }
        messages
    }

    pub fn up(&self, finger: i64) -> Vec<String> {
        self.lift(finger, true)
    }

    /// The system took the finger for something else.
    pub fn cancel(&self, finger: i64) -> Vec<String> {
        self.lift(finger, false)
    }
}

impl Fingers {
    fn is_touchpad(&self) -> bool {
        *self.touchpad.lock().expect("touchpad")
    }

    fn lift(&self, finger: i64, on_purpose: bool) -> Vec<String> {
        let touchpad = self.is_touchpad();
        let mut state = self.state.lock().expect("fingers");
        let before = state.fingers.len();
        state.fingers.retain(|(other, _)| *other != finger);
        if state.fingers.len() == before || !state.fingers.is_empty() {
            return Vec::new();
        }
        if state.moved && state.holding {
            return self.screen.press(0);
        }
        if state.moved || !on_purpose {
            return Vec::new();
        }
        let mut messages = Vec::new();
        if !touchpad {
            messages = self.screen.point_at(state.first.x, state.first.y, 0);
        }
        let right = state.holding || state.most == 2;
        messages.extend(self.screen.click(if right { 4 } else { 1 }));
        messages
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    /// One point of the window is one of the device.
    fn fingers() -> (Arc<Screen>, Arc<Fingers>) {
        let screen = Screen::new(1000.0, 500.0);
        screen.hear(r#"{"type":"size","width":1000,"height":500}"#.to_owned());
        (screen.clone(), Fingers::new(screen))
    }

    fn short(messages: Vec<String>) -> Vec<String> {
        let read = |message: &String| {
            let told: Value = serde_json::from_str(message).unwrap();
            if told["type"] == "wheel" {
                format!("wheel {} {}", told["x"], told["y"])
            } else {
                format!("{} {} {}", told["x"], told["y"], told["buttons"])
            }
        };
        messages.iter().map(read).collect()
    }

    #[test]
    fn taps_click() {
        let (_, fingers) = fingers();
        assert!(fingers.down(1, 100.0, 50.0));
        assert!(fingers.moved(1, 104.0, 52.0).is_empty());
        assert_eq!(short(fingers.up(1)), ["100 50 0", "100 50 1", "100 50 0"]);
        // Two fingers are the right button.
        fingers.down(1, 200.0, 50.0);
        assert!(!fingers.down(2, 260.0, 50.0));
        assert!(fingers.up(1).is_empty());
        assert_eq!(short(fingers.up(2)), ["200 50 0", "200 50 4", "200 50 0"]);
    }

    #[test]
    fn holding_is_the_right_button_or_drags() {
        let (_, fingers) = fingers();
        fingers.down(1, 100.0, 50.0);
        assert!(fingers.hold());
        assert_eq!(short(fingers.up(1))[1], "100 50 4");
        fingers.down(1, 100.0, 60.0);
        fingers.hold();
        assert_eq!(
            short(fingers.moved(1, 150.0, 60.0)),
            ["100 60 0", "100 60 1", "150 60 1"]
        );
        assert_eq!(short(fingers.up(1)), ["150 60 0"]);
    }

    #[test]
    fn one_finger_scrolls_and_two_zoom() {
        let (screen, fingers) = fingers();
        fingers.down(1, 100.0, 300.0);
        assert_eq!(short(fingers.moved(1, 100.0, 240.0)), ["wheel 0 2"]);
        assert!(!fingers.hold());
        assert!(fingers.up(1).is_empty());
        fingers.down(1, 400.0, 250.0);
        fingers.down(2, 600.0, 250.0);
        fingers.moved(2, 800.0, 250.0);
        assert!(screen.is_zoomed());
        assert!(fingers.up(1).is_empty());
        assert!(fingers.up(2).is_empty());
    }

    #[test]
    fn a_touchpad_moves_the_pointer() {
        let (screen, fingers) = fingers();
        fingers.set_touchpad(true);
        fingers.down(1, 100.0, 300.0);
        fingers.moved(1, 120.0, 300.0);
        assert!(screen.pointer().x > 520.0);
        assert!(fingers.up(1).is_empty());
        let place = screen.pointer();
        fingers.down(1, 10.0, 10.0);
        assert_eq!(fingers.up(1).len(), 2);
        assert_eq!(screen.pointer(), place);
        // Hold and move drags.
        fingers.down(1, 100.0, 300.0);
        fingers.hold();
        assert!(short(fingers.moved(1, 130.0, 300.0))[0].ends_with(" 1"));
        assert!(short(fingers.up(1))[0].ends_with(" 0"));
    }

    #[test]
    fn a_finger_that_was_taken_away_does_nothing() {
        let (_, fingers) = fingers();
        fingers.down(1, 100.0, 50.0);
        assert!(fingers.cancel(1).is_empty());
        assert!(fingers.up(1).is_empty());
    }
}
