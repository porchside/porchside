//! What a device's screen looks like right now, and which parts of it changed.
//!
//! Devices say what changed in their own way and as fast as they like. All of it
//! ends up here, and people get the newest state whenever they are ready for
//! more, so a slow connection skips pictures instead of falling behind.

use std::{collections::HashMap, sync::Mutex};

use jpeg_encoder::{ColorType, SamplingFactor};
use tokio::sync::Notify;

/// Large enough for an 8K screen. More would only use up all memory.
const MAX_PIXELS: usize = 8192 * 4320;
const MAX_SIDE: usize = 16384;
const TILE: usize = 64;
/// Screens wider than this are halved until they fit, so that a very sharp one
/// still arrives quickly.
const MAX_SENT_WIDTH: usize = 2560;
/// The same for screens that are higher than wide.
const MAX_SENT_PIXELS: usize = 12_000_000;
const MAX_CURSOR: usize = 256;
const QUALITY: u8 = 82;
/// Text and windows have few colours and stay exact. Photos have many.
const MAX_COLOURS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

/// The pointer's picture. An empty one means that it is hidden.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cursor {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

#[derive(Default)]
struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    changed: Vec<bool>,
    resized: bool,
    cursor: Option<Cursor>,
    copied: Option<String>,
}

/// Everything new since the last time someone looked.
#[derive(Debug, Default)]
pub struct News {
    /// The new size, if it changed.
    pub size: Option<(usize, usize)>,
    pub parts: Vec<Part>,
    pub cursor: Option<Cursor>,
    pub copied: Option<String>,
}

/// A piece of the screen, already in the size that is sent.
#[derive(Debug)]
pub struct Part {
    pub area: Area,
    rgb: Vec<u8>,
}

#[derive(Default)]
pub struct View {
    canvas: Mutex<Canvas>,
    changed: Notify,
}

impl Canvas {
    fn columns(&self) -> usize {
        self.width.div_ceil(TILE)
    }

    /// How many of the device's pixels become one that is sent, in each direction.
    fn factor(&self) -> usize {
        let mut factor = 1;
        let is_large = |factor: usize| {
            self.width / factor > MAX_SENT_WIDTH
                || self.width * self.height / (factor * factor) > MAX_SENT_PIXELS
        };
        while is_large(factor) && factor < 8 {
            factor *= 2;
        }
        factor
    }

    fn holds(&self, area: Area) -> bool {
        let fits = |start: usize, length: usize, all: usize| {
            start.checked_add(length).is_some_and(|end| end <= all)
        };
        fits(area.x, area.width, self.width) && fits(area.y, area.height, self.height)
    }

    fn mark(&mut self, area: Area) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let columns = self.columns();
        for row in area.y / TILE..=(area.y + area.height - 1) / TILE {
            let start = row * columns;
            self.changed[start + area.x / TILE..=start + (area.x + area.width - 1) / TILE]
                .fill(true);
        }
    }

    /// Joins changed tiles into as few rectangles as is easy.
    fn take_areas(&mut self) -> Vec<Area> {
        let columns = self.columns();
        let mut areas: Vec<Area> = Vec::new();
        for (row, tiles) in self.changed.chunks_mut(columns.max(1)).enumerate() {
            let mut column = 0;
            while column < columns {
                let length = tiles[column..].iter().take_while(|&&new| new).count();
                if length == 0 {
                    column += 1;
                    continue;
                }
                tiles[column..column + length].fill(false);
                let above = areas.iter_mut().find(|area| {
                    (area.x, area.width) == (column, length) && area.y + area.height == row
                });
                match above {
                    Some(above) => above.height += 1,
                    None => areas.push(Area {
                        x: column,
                        y: row,
                        width: length,
                        height: 1,
                    }),
                }
                column += length;
            }
        }
        for area in &mut areas {
            (area.x, area.y) = (area.x * TILE, area.y * TILE);
            area.width = (area.width * TILE).min(self.width - area.x);
            area.height = (area.height * TILE).min(self.height - area.y);
        }
        areas
    }

    fn cut_out(&self, area: Area) -> Part {
        let factor = self.factor();
        let sent = Area {
            x: area.x / factor,
            y: area.y / factor,
            width: area.width.div_ceil(factor),
            height: area.height.div_ceil(factor),
        };
        let mut rgb = Vec::with_capacity(sent.width * sent.height * 3);
        if factor == 1 {
            for y in area.y..area.y + area.height {
                let start = (y * self.width + area.x) * 4;
                let row = &self.pixels[start..start + area.width * 4];
                let (pixels, _) = row.as_chunks::<4>();
                rgb.extend(pixels.iter().flat_map(|[r, g, b, _]| [*r, *g, *b]));
            }
            return Part { area: sent, rgb };
        }
        for y in 0..sent.height {
            for x in 0..sent.width {
                let (left, top) = (area.x + x * factor, area.y + y * factor);
                let (mut sum, mut count) = ([0usize; 3], 0);
                for y in top..(top + factor).min(self.height) {
                    for x in left..(left + factor).min(self.width) {
                        let start = (y * self.width + x) * 4;
                        for (sum, value) in sum.iter_mut().zip(&self.pixels[start..start + 3]) {
                            *sum += usize::from(*value);
                        }
                        count += 1;
                    }
                }
                rgb.extend(sum.map(|sum| (sum / count.max(1)) as u8));
            }
        }
        Part { area: sent, rgb }
    }
}

/// Devices say how large they are, which has to be looked at before making room
/// for it. No size at all isn't a screen either.
pub fn is_possible(width: usize, height: usize) -> bool {
    let pixels = width.saturating_mul(height);
    pixels > 0 && pixels <= MAX_PIXELS && width.max(height) <= MAX_SIDE
}

impl View {
    fn change(&self, work: impl FnOnce(&mut Canvas)) {
        work(&mut self.canvas.lock().expect("screen"));
        self.changed.notify_one();
    }

    /// Returns false if no screen can be this large, or it has no size.
    pub fn resize(&self, width: usize, height: usize) -> bool {
        if !is_possible(width, height) {
            return false;
        }
        self.change(|canvas| {
            (canvas.width, canvas.height) = (width, height);
            canvas.pixels = vec![0; width * height * 4];
            canvas.changed = vec![true; width.div_ceil(TILE) * height.div_ceil(TILE)];
            canvas.resized = true;
        });
        true
    }

    /// Puts new pixels on the screen, four bytes each, with rows that begin
    /// `stride` bytes apart. Returns false if they don't fit.
    #[must_use]
    pub fn draw(&self, area: Area, pixels: &[u8], stride: usize) -> bool {
        let mut fits = false;
        self.change(|canvas| {
            let needed = match area.height {
                0 => 0,
                height => stride
                    .saturating_mul(height - 1)
                    .saturating_add(area.width * 4),
            };
            fits = canvas.holds(area) && stride >= area.width * 4 && pixels.len() >= needed;
            if !fits {
                return;
            }
            for row in 0..area.height {
                let from = row * stride;
                let to = ((area.y + row) * canvas.width + area.x) * 4;
                canvas.pixels[to..to + area.width * 4]
                    .copy_from_slice(&pixels[from..from + area.width * 4]);
            }
            canvas.mark(area);
        });
        fits
    }

    /// Moves a part of the screen, as when a window is dragged.
    #[must_use]
    pub fn copy(&self, area: Area, from_x: usize, from_y: usize) -> bool {
        let from = Area {
            x: from_x,
            y: from_y,
            ..area
        };
        let mut fits = false;
        self.change(|canvas| {
            fits = canvas.holds(area) && canvas.holds(from);
            if !fits {
                return;
            }
            let length = area.width * 4;
            let mut move_row = |row: usize| {
                let start = ((from.y + row) * canvas.width + from.x) * 4;
                let to = ((area.y + row) * canvas.width + area.x) * 4;
                canvas.pixels.copy_within(start..start + length, to);
            };
            // Begins at the end that isn't written over before it is read.
            if from.y < area.y {
                (0..area.height).rev().for_each(&mut move_row);
            } else {
                (0..area.height).for_each(&mut move_row);
            }
            canvas.mark(area);
        });
        fits
    }

    pub fn point(&self, cursor: Cursor) {
        let complete = cursor.pixels.len() == cursor.width * cursor.height * 4;
        if complete && cursor.width <= MAX_CURSOR && cursor.height <= MAX_CURSOR {
            self.change(|canvas| canvas.cursor = Some(cursor));
        }
    }

    pub fn copied(&self, text: String) {
        self.change(|canvas| canvas.copied = Some(text));
    }

    /// Where on the device something is that was pointed at in what was sent.
    pub fn locate(&self, x: u16, y: u16) -> (u16, u16) {
        let canvas = self.canvas.lock().expect("screen");
        let factor = canvas.factor();
        let place = |sent: u16, all: usize| {
            let place = usize::from(sent) * factor + factor / 2;
            u16::try_from(place.min(all.saturating_sub(1))).unwrap_or(u16::MAX)
        };
        (place(x, canvas.width), place(y, canvas.height))
    }

    /// Waits until there is something new.
    pub async fn news(&self) -> News {
        loop {
            let changed = self.changed.notified();
            if let Some(news) = self.take() {
                return news;
            }
            changed.await;
        }
    }

    fn take(&self) -> Option<News> {
        let mut canvas = self.canvas.lock().expect("screen");
        let areas = canvas.take_areas();
        let factor = canvas.factor();
        let sent = (
            canvas.width.div_ceil(factor),
            canvas.height.div_ceil(factor),
        );
        let news = News {
            size: std::mem::take(&mut canvas.resized).then_some(sent),
            parts: areas.into_iter().map(|area| canvas.cut_out(area)).collect(),
            cursor: canvas.cursor.take(),
            copied: canvas.copied.take(),
        };
        let nothing = news.size.is_none()
            && news.parts.is_empty()
            && news.cursor.is_none()
            && news.copied.is_none();
        (!nothing).then_some(news)
    }
}

impl Part {
    /// As a PNG if it has few colours, or else as a JPEG.
    pub fn encode(&self) -> anyhow::Result<Vec<u8>> {
        match self.palette() {
            Some((palette, places)) => self.png(palette, &places),
            None => self.jpeg(),
        }
    }

    fn palette(&self) -> Option<(Vec<u8>, Vec<u8>)> {
        let mut known: HashMap<[u8; 3], u8> = HashMap::new();
        let mut palette = Vec::new();
        let mut places = Vec::with_capacity(self.rgb.len() / 3);
        let mut last = ([0; 3], None);
        for &colour in self.rgb.as_chunks::<3>().0 {
            // Most pixels look like the one before.
            let place = match last {
                (before, Some(place)) if before == colour => place,
                _ => match known.get(&colour) {
                    Some(place) => *place,
                    None => {
                        if known.len() == MAX_COLOURS {
                            return None;
                        }
                        let place = known.len() as u8;
                        known.insert(colour, place);
                        palette.extend(colour);
                        place
                    }
                },
            };
            last = (colour, Some(place));
            places.push(place);
        }
        Some((palette, places))
    }

    fn png(&self, palette: Vec<u8>, places: &[u8]) -> anyhow::Result<Vec<u8>> {
        let mut out = Vec::new();
        let (width, height) = (self.area.width as u32, self.area.height as u32);
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_palette(palette);
        encoder.set_compression(png::Compression::Fast);
        encoder.set_filter(png::Filter::NoFilter);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(places)?;
        writer.finish()?;
        Ok(out)
    }

    fn jpeg(&self) -> anyhow::Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut encoder = jpeg_encoder::Encoder::new(&mut out, QUALITY);
        // Colours at half the size would make coloured text hard to read.
        encoder.set_sampling_factor(SamplingFactor::F_1_1);
        let (width, height) = (self.area.width as u16, self.area.height as u16);
        encoder.encode(&self.rgb, width, height, ColorType::Rgb)?;
        Ok(out)
    }
}

/// A pointer keeps its transparent parts.
impl Cursor {
    pub fn encode(&self) -> anyhow::Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header()?;
        writer.write_image_data(&self.pixels)?;
        writer.finish()?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: usize, y: usize, width: usize, height: usize) -> Area {
        Area {
            x,
            y,
            width,
            height,
        }
    }

    fn view(width: usize, height: usize) -> View {
        let view = View::default();
        assert!(view.resize(width, height));
        let first = view.take().unwrap();
        assert_eq!(first.parts.len(), 1);
        view
    }

    #[test]
    fn only_what_changed_is_sent() {
        let view = view(200, 150);
        assert!(view.take().is_none());

        let red = [255, 0, 0, 255].repeat(10 * 10);
        assert!(view.draw(area(60, 60, 10, 10), &red, 40));
        let news = view.take().unwrap();
        assert_eq!(news.size, None);
        let areas: Vec<_> = news.parts.iter().map(|part| part.area).collect();
        assert_eq!(areas, [area(0, 0, 128, 128)]);
        let place = (60 * 128 + 60) * 3;
        assert_eq!(news.parts[0].rgb[place..place + 3], [255, 0, 0]);
        assert_eq!(news.parts[0].rgb[place - 3..place], [0, 0, 0]);

        // The last tiles are smaller, because the screen ends there.
        assert!(view.draw(area(199, 149, 1, 1), &[1, 2, 3, 255], 4));
        assert_eq!(view.take().unwrap().parts[0].area, area(192, 128, 8, 22));
    }

    #[test]
    fn nothing_is_drawn_outside() {
        let view = view(100, 100);
        let pixels = vec![9; 4 * 50 * 50];
        assert!(!view.draw(area(60, 0, 50, 50), &pixels, 200));
        assert!(!view.draw(area(0, usize::MAX, 50, 50), &pixels, 200));
        assert!(!view.draw(area(0, 0, 50, 51), &pixels, 200));
        assert!(!view.draw(area(0, 0, 50, 50), &pixels, 100));
        assert!(!view.copy(area(0, 0, 50, 50), 60, 0));
        assert!(view.take().is_none());
        assert!(!view.resize(0, 100));
        assert!(!view.resize(100_000, 100_000));
        assert!(!view.resize(usize::MAX, 2));
        assert!(!view.resize(1, 70_000));
    }

    #[test]
    fn a_part_can_move_over_itself() {
        let view = view(4, 4);
        let rows: Vec<u8> = (0..4u8)
            .flat_map(|row| [row, 0, 0, 255].repeat(4))
            .collect();
        assert!(view.draw(area(0, 0, 4, 4), &rows, 16));
        assert!(view.copy(area(0, 1, 4, 3), 0, 0));
        let news = view.take().unwrap();
        let firsts: Vec<u8> = news.parts[0].rgb.chunks(12).map(|row| row[0]).collect();
        assert_eq!(firsts, [0, 0, 1, 2]);
    }

    #[test]
    fn very_wide_screens_are_made_smaller() {
        let view = View::default();
        assert!(view.resize(5120, 2880));
        let news = view.take().unwrap();
        assert_eq!(news.size, Some((2560, 1440)));
        assert_eq!(news.parts[0].area, area(0, 0, 2560, 1440));
        assert_eq!(view.locate(100, 200), (201, 401));
        assert_eq!(view.locate(9999, 9999), (5119, 2879));
    }

    #[test]
    fn few_colours_stay_exact() {
        let part = |rgb: Vec<u8>| Part {
            area: area(0, 0, 64, 64),
            rgb,
        };
        let text = part([[0, 0, 0], [250, 250, 250]].concat().repeat(64 * 32));
        assert!(text.encode().unwrap().starts_with(b"\x89PNG"));
        let photo = (0..64 * 64u32).flat_map(|at| [at as u8, (at >> 4) as u8, (at >> 8) as u8]);
        assert!(
            part(photo.collect())
                .encode()
                .unwrap()
                .starts_with(&[0xff, 0xd8])
        );
    }
}
