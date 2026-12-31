//! The drawings of devices and the posters of films without a picture, so that
//! they are the same in every app and on the website.

use crate::Spot;

/// What something is painted with. The apps know the colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Paint {
    Body,
    /// A darker part of the body.
    Bay,
    /// These two shine if the device is on.
    Screen,
    Light,
    /// A thin line.
    Detail,
}

#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum Outline {
    Box {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        round: f64,
    },
    Circle {
        x: f64,
        y: f64,
        radius: f64,
    },
    /// Closed, and filled.
    Corners {
        spots: Vec<Spot>,
    },
    Line {
        from: Spot,
        to: Spot,
    },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Stroke {
    pub paint: Paint,
    pub outline: Outline,
}

fn rect(paint: Paint, [x, y, width, height]: [i32; 4], round: i32) -> Stroke {
    let outline = Outline::Box {
        x: x.into(),
        y: y.into(),
        width: width.into(),
        height: height.into(),
        round: round.into(),
    };
    Stroke { paint, outline }
}

fn light(x: i32, y: i32, radius: f64) -> Stroke {
    let (x, y) = (x.into(), y.into());
    Stroke {
        paint: Paint::Light,
        outline: Outline::Circle { x, y, radius },
    }
}

fn spot([x, y]: [i32; 2]) -> Spot {
    Spot {
        x: x.into(),
        y: y.into(),
    }
}

fn line(x: i32, y: i32, length: i32) -> Stroke {
    let (from, to) = (spot([x, y]), spot([x + length, y]));
    Stroke {
        paint: Paint::Detail,
        outline: Outline::Line { from, to },
    }
}

fn corners(spots: &[[i32; 2]]) -> Stroke {
    let spots = spots.iter().copied().map(spot).collect();
    Stroke {
        paint: Paint::Body,
        outline: Outline::Corners { spots },
    }
}

/// How to draw a device, on a sheet that is 200 wide and 130 high. It stands on
/// a line at 116, from 14 to 186.
#[uniffi::export]
pub fn draw_device(shape: String) -> Vec<Stroke> {
    use Paint::{Bay, Body, Screen};
    match shape.as_str() {
        "laptop" => vec![
            rect(Body, [52, 34, 96, 66], 7),
            rect(Screen, [58, 40, 84, 54], 3),
            corners(&[
                [38, 102],
                [162, 102],
                [170, 111],
                [168, 116],
                [32, 116],
                [30, 111],
            ]),
            line(88, 107, 24),
        ],
        "desktop" => vec![
            rect(Body, [34, 28, 94, 64], 6),
            rect(Screen, [40, 34, 82, 52], 3),
            corners(&[
                [74, 92],
                [88, 92],
                [91, 112],
                [101, 112],
                [101, 116],
                [61, 116],
                [61, 112],
                [71, 112],
            ]),
            rect(Body, [138, 44, 32, 72], 5),
            light(154, 56, 3.5),
            line(146, 70, 16),
            line(146, 78, 16),
        ],
        "mini" => vec![
            rect(Body, [62, 74, 76, 38], 9),
            rect(Body, [72, 111, 56, 5], 0),
            light(78, 93, 4.5),
            line(94, 93, 12),
            line(112, 93, 12),
        ],
        "phone" => vec![
            rect(Body, [76, 26, 48, 90], 10),
            rect(Screen, [81, 31, 38, 80], 6),
        ],
        _ => {
            let mut strokes = vec![
                rect(Body, [58, 30, 84, 82], 8),
                rect(Body, [66, 111, 12, 5], 0),
                rect(Body, [122, 111, 12, 5], 0),
            ];
            for y in [38, 56, 74] {
                strokes.push(rect(Bay, [66, y, 68, 14], 3));
                strokes.push(light(126, y + 7, 2.8));
                strokes.push(line(73, y + 7, 26));
            }
            strokes.push(line(66, 100, 68));
            strokes
        }
    }
}

/// The shapes to choose from.
#[uniffi::export]
pub fn device_shapes() -> Vec<String> {
    ["laptop", "desktop", "server", "mini", "phone"]
        .map(str::to_owned)
        .to_vec()
}

/// What a shape is called.
#[uniffi::export]
pub fn shape_name(shape: String) -> String {
    match shape.as_str() {
        "laptop" => "Laptop",
        "desktop" => "Desktop",
        "mini" => "Small box",
        "phone" => "Phone",
        _ => "Server",
    }
    .to_owned()
}

/// The colours of a poster, from the top to the bottom, such as 0x3f8066.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PosterColours {
    pub top: u32,
    pub bottom: u32,
}

/// Films without a picture get a poster of their own, always the same one.
#[uniffi::export]
pub fn poster_colours(title: String) -> PosterColours {
    // Counts like JavaScript does, so that the website has the same colours.
    let hue = title.chars().fold(7, |sum, letter| {
        let unit = letter.encode_utf16(&mut [0; 2])[0];
        (sum * 31 + u32::from(unit)) % 360
    });
    PosterColours {
        top: colour(f64::from(hue), 0.32, 0.38),
        bottom: colour(f64::from(hue + 35), 0.42, 0.16),
    }
}

/// From hue, saturation and lightness.
fn colour(hue: f64, saturation: f64, lightness: f64) -> u32 {
    let spread = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].into_iter().fold(0, |sum, part| {
        let place = (part + hue / 30.0) % 12.0;
        let part = lightness - spread * (place - 3.0).min(9.0 - place).clamp(-1.0, 1.0);
        sum << 8 | (part * 255.0).round() as u32
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_device_has_a_drawing() {
        for shape in device_shapes() {
            let strokes = draw_device(shape.clone());
            assert!(strokes.len() >= 2, "{shape}");
            let shines = |stroke: &Stroke| matches!(stroke.paint, Paint::Screen | Paint::Light);
            assert!(strokes.iter().any(shines), "{shape}");
        }
        assert_eq!(draw_device("toaster".into()), draw_device("server".into()));
        assert_eq!(shape_name("mini".into()), "Small box");
    }

    #[test]
    fn posters_have_the_colours_of_the_website() {
        assert_eq!(colour(0.0, 1.0, 0.5), 0xff_0000);
        assert_eq!(colour(120.0, 1.0, 0.25), 0x00_8000);
        assert_eq!(colour(240.0, 0.0, 1.0), 0xff_ffff);
        let same = poster_colours("Sintel".into());
        assert_eq!(same, poster_colours("Sintel".into()));
        assert_ne!(same, poster_colours("Tidewater".into()));
    }
}
