//! A terminal without a window: it takes what a device sends, and says what
//! every row looks like. The app draws the rows and passes on what is pressed.
//!
//! The connection is a WebSocket to `terminal_address`. Binary messages have
//! what is typed and shown, and `size_message` tells the device a new size.

use std::{
    num::NonZeroU16,
    sync::{Arc, Mutex, MutexGuard},
};

use vt100::{Callbacks, Color, MouseProtocolEncoding, MouseProtocolMode, Parser};

/// How many rows to remember.
const REMEMBERED: usize = 10_000;
const MOST: u16 = 500;

/// The same colours as on the website: black, red, green, yellow, blue, magenta,
/// cyan and white, then the bright ones.
const COLOURS: [u32; 16] = [
    0x1f_2b27, 0xff_8f7d, 0x8f_d6a8, 0xff_c04d, 0x86_b9f0, 0xd7_a6ea, 0x7f_d1b5, 0xd5_ddd8,
    0x6b_7d75, 0xff_b3a5, 0xb3_e8c5, 0xff_d98c, 0xb0_d2f7, 0xe8_c8f4, 0xae_e5d1, 0xff_ffff,
];
const INK: u32 = 0xe8_eeea;
const PAPER: u32 = 0x0f_1715;

/// Letters next to each other that look the same.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Run {
    pub text: String,
    /// Where it begins, and how many columns it takes.
    pub column: u16,
    pub columns: u16,
    /// Red, green and blue, such as 0xff8f7d.
    pub ink: u32,
    /// Nothing is the colour of the window.
    pub paper: Option<u32>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Row {
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Cursor {
    pub row: u16,
    pub column: u16,
}

/// What the window shows now.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Sheet {
    pub rows: Vec<Row>,
    /// Nothing while it is hidden, or further down than what is shown.
    pub cursor: Option<Cursor>,
    /// How many rows someone has gone back.
    pub back: u32,
    pub title: String,
}

/// Keys that aren't letters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum TerminalKey {
    Enter,
    Tab,
    Escape,
    Backspace,
    Delete,
    Insert,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

/// What is held while a key is pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, uniffi::Record)]
pub struct Held {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
}

/// Answers what programs ask a terminal.
#[derive(Default)]
struct Heard {
    replies: Vec<u8>,
    title: String,
}

impl Callbacks for Heard {
    fn set_window_title(&mut self, _: &mut vt100::Screen, title: &[u8]) {
        self.title = String::from_utf8_lossy(title)
            .chars()
            .filter(|letter| !letter.is_control())
            .take(200)
            .collect();
    }

    fn unhandled_csi(
        &mut self,
        screen: &mut vt100::Screen,
        first: Option<u8>,
        _: Option<u8>,
        params: &[&[u16]],
        kind: char,
    ) {
        let number = params.first().and_then(|param| param.first()).copied();
        let reply = match (first, kind, number.unwrap_or(0)) {
            // What kind of terminal is this?
            (None, 'c', 0) => "\x1b[?62;22c".to_owned(),
            (Some(b'>'), 'c', 0) => "\x1b[>1;10;0c".to_owned(),
            // Is it working, and where is the cursor?
            (None, 'n', 5) => "\x1b[0n".to_owned(),
            (None, 'n', 6) => {
                let (row, column) = screen.cursor_position();
                format!("\x1b[{};{}R", row + 1, column + 1)
            }
            _ => return,
        };
        self.replies.extend(reply.into_bytes());
    }

    fn unhandled_osc(&mut self, _: &mut vt100::Screen, params: &[&[u8]]) {
        // Which colours does it have? Programs choose theirs by that.
        let colour = match params {
            [b"10", b"?"] => INK,
            [b"11", b"?"] => PAPER,
            _ => return,
        };
        let [_, red, green, blue] = colour.to_be_bytes();
        let name = String::from_utf8_lossy(params[0]);
        self.replies.extend(
            format!("\x1b]{name};rgb:{red:02x}{red:02x}/{green:02x}{green:02x}/{blue:02x}{blue:02x}\x1b\\")
                .into_bytes(),
        );
    }
}

#[derive(uniffi::Object)]
pub struct Terminal {
    inner: Mutex<Parser<Heard>>,
}

impl Terminal {
    fn inner(&self) -> MutexGuard<'_, Parser<Heard>> {
        self.inner.lock().expect("terminal")
    }
}

fn size(number: u16) -> NonZeroU16 {
    NonZeroU16::new(number.clamp(2, MOST)).expect("at least 2")
}

fn colour(colour: Color) -> Option<u32> {
    match colour {
        Color::Default => None,
        Color::Idx(place @ 0..16) => Some(COLOURS[usize::from(place)]),
        // A cube with six steps for each colour, and then 24 greys.
        Color::Idx(place @ 16..232) => {
            let step = |part: u8| match part % 6 {
                0 => 0,
                part => 55 + u32::from(part) * 40,
            };
            let place = place - 16;
            Some(step(place / 36) << 16 | step(place / 6) << 8 | step(place))
        }
        Color::Idx(place) => Some((8 + u32::from(place - 232) * 10) * 0x01_0101),
        Color::Rgb(red, green, blue) => Some(u32::from_be_bytes([0, red, green, blue])),
    }
}

/// Halfway to the colour behind it.
fn faint(ink: u32) -> u32 {
    let (ink, paper) = (ink.to_be_bytes(), PAPER.to_be_bytes());
    let mix = |place: usize| ((u16::from(ink[place]) * 3 + u16::from(paper[place]) * 2) / 5) as u8;
    u32::from_be_bytes([0, mix(1), mix(2), mix(3)])
}

fn look(cell: &vt100::Cell, column: u16) -> Run {
    let (mut ink, mut paper) = (colour(cell.fgcolor()), colour(cell.bgcolor()));
    if cell.bold()
        && let Color::Idx(place @ 0..8) = cell.fgcolor()
    {
        ink = Some(COLOURS[usize::from(place) + 8]);
    }
    if cell.inverse() {
        (ink, paper) = (Some(paper.unwrap_or(PAPER)), Some(ink.unwrap_or(INK)));
    }
    let ink = ink.unwrap_or(INK);
    Run {
        text: if cell.has_contents() {
            cell.contents().to_owned()
        } else {
            " ".to_owned()
        },
        column,
        columns: if cell.is_wide() { 2 } else { 1 },
        ink: if cell.dim() { faint(ink) } else { ink },
        paper,
        bold: cell.bold(),
        italic: cell.italic(),
        underline: cell.underline(),
    }
}

fn row(screen: &vt100::Screen, row: u16, columns: u16) -> Row {
    let mut runs: Vec<Run> = Vec::new();
    for column in 0..columns {
        let Some(cell) = screen.cell(row, column) else {
            break;
        };
        if cell.is_wide_continuation() {
            continue;
        }
        let run = look(cell, column);
        // Letters that take two columns, or that phones have no narrow form of,
        // are drawn one by one so that the ones after them stay in place.
        let is_plain = |run: &Run| run.columns == 1 && run.text.is_ascii();
        match runs.last_mut() {
            Some(last)
                if last.text.is_ascii()
                    && is_plain(&run)
                    && (last.ink, last.paper) == (run.ink, run.paper)
                    && (last.bold, last.italic, last.underline)
                        == (run.bold, run.italic, run.underline) =>
            {
                last.text.push_str(&run.text);
                last.columns += 1;
            }
            _ => runs.push(run),
        }
    }
    // Nobody sees the empty space at the end.
    while let Some(last) = runs.last_mut()
        && last.paper.is_none()
        && !last.underline
        && last.text.ends_with(' ')
    {
        last.text.pop();
        last.columns -= 1;
        if last.text.is_empty() {
            runs.pop();
        }
    }
    Row { runs }
}

#[uniffi::export]
impl Terminal {
    #[uniffi::constructor]
    pub fn new(columns: u16, rows: u16) -> Arc<Self> {
        Arc::new(Self {
            inner: Mutex::new(Parser::new_with_callbacks(
                size(rows),
                size(columns),
                REMEMBERED,
                Heard::default(),
            )),
        })
    }

    /// Takes what the device sent. What this returns has to go back to it,
    /// unless it is empty.
    pub fn feed(&self, bytes: Vec<u8>) -> Vec<u8> {
        let mut inner = self.inner();
        inner.process(&bytes);
        std::mem::take(&mut inner.callbacks_mut().replies)
    }

    /// Changes the size, and gives the message that tells the device.
    pub fn resize(&self, columns: u16, rows: u16) -> String {
        let (rows, columns) = (size(rows), size(columns));
        self.inner().set_size(rows, columns);
        format!("{{\"cols\":{columns},\"rows\":{rows}}}")
    }

    pub fn sheet(&self) -> Sheet {
        let inner = self.inner();
        let screen = inner.screen();
        let (rows, columns) = screen.size();
        let back = screen.scrollback();
        let (cursor_row, column) = screen.cursor_position();
        let cursor_row = usize::from(cursor_row) + back;
        let is_seen = !screen.hide_cursor() && cursor_row < usize::from(rows.get());
        Sheet {
            rows: (0..rows.get())
                .map(|number| row(screen, number, columns.get()))
                .collect(),
            cursor: is_seen.then(|| Cursor {
                row: cursor_row as u16,
                column: column.min(columns.get() - 1),
            }),
            back: back as u32,
            title: inner.callbacks().title.clone(),
        }
    }

    /// What to send for a turn of a wheel or a finger that moves. Rows above 0
    /// go back. Without a program that wants to know, this only moves what is
    /// shown here, and returns nothing.
    pub fn scroll(&self, rows: i32, column: u16, row: u16) -> Vec<u8> {
        let mut inner = self.inner();
        let screen = inner.screen_mut();
        let times = rows.unsigned_abs() as usize;
        if screen.mouse_protocol_mode() != MouseProtocolMode::None {
            let button = if rows > 0 { 64 } else { 65 };
            let one = if screen.mouse_protocol_encoding() == MouseProtocolEncoding::Sgr {
                format!("\x1b[<{button};{};{}M", column + 1, row + 1).into_bytes()
            } else {
                let place = |number: u16| 33 + number.min(222) as u8;
                vec![0x1b, b'[', b'M', 32 + button, place(column), place(row)]
            };
            return one.repeat(times.min(20));
        }
        if screen.alternate_screen() {
            let key = if rows > 0 {
                TerminalKey::Up
            } else {
                TerminalKey::Down
            };
            return press(key, Held::default(), screen.application_cursor()).repeat(times.min(60));
        }
        let back = screen.scrollback();
        let back = if rows > 0 {
            back + times
        } else {
            back.saturating_sub(times)
        };
        screen.set_scrollback(back);
        Vec::new()
    }

    /// What to send for a key. This also goes back to where the cursor is.
    pub fn key(&self, key: TerminalKey, held: Held) -> Vec<u8> {
        let mut inner = self.inner();
        inner.screen_mut().set_scrollback(0);
        press(key, held, inner.screen().application_cursor())
    }

    /// What to send for typed letters.
    pub fn typed(&self, text: String, held: Held) -> Vec<u8> {
        self.inner().screen_mut().set_scrollback(0);
        let mut done = Vec::new();
        for letter in text.chars() {
            if held.alt {
                done.push(0x1b);
            }
            let control = match letter.to_ascii_lowercase() {
                letter @ 'a'..='z' => Some(letter as u8 & 31),
                ' ' | '@' | '2' => Some(0),
                '[' | '3' => Some(27),
                '\\' | '4' => Some(28),
                ']' | '5' => Some(29),
                '^' | '6' => Some(30),
                '_' | '-' | '/' | '7' => Some(31),
                '?' | '8' => Some(127),
                _ => None,
            };
            match control.filter(|_| held.control) {
                Some(code) => done.push(code),
                None if letter == '\n' => done.push(b'\r'),
                None => done.extend(letter.to_string().into_bytes()),
            }
        }
        done
    }

    /// What to send for text from the clipboard.
    pub fn pasted(&self, text: String) -> Vec<u8> {
        let mut inner = self.inner();
        inner.screen_mut().set_scrollback(0);
        // Hidden signs could end the paste early and run what comes after them.
        let text: String = text
            .replace("\r\n", "\r")
            .replace('\n', "\r")
            .chars()
            .filter(|letter| !letter.is_control() || matches!(letter, '\r' | '\t'))
            .collect();
        if inner.screen().bracketed_paste() {
            format!("\x1b[200~{text}\x1b[201~").into_bytes()
        } else {
            text.into_bytes()
        }
    }

    /// The text from one place to another, both of which are part of it.
    pub fn text_between(&self, from: Cursor, to: Cursor) -> String {
        let inner = self.inner();
        let (from, to) = if (from.row, from.column) <= (to.row, to.column) {
            (from, to)
        } else {
            (to, from)
        };
        let text = inner.screen().contents_between(
            from.row,
            from.column,
            to.row,
            to.column.saturating_add(1),
        );
        text.trim_end().to_owned()
    }

    /// Where the word at a place begins and ends.
    pub fn word_at(&self, place: Cursor) -> Vec<Cursor> {
        let inner = self.inner();
        let screen = inner.screen();
        let has_letter = |column: u16| {
            screen.cell(place.row, column).is_some_and(|cell| {
                !cell.contents().trim().is_empty() || cell.is_wide_continuation()
            })
        };
        if !has_letter(place.column) {
            return Vec::new();
        }
        let from = (0..place.column)
            .rev()
            .take_while(|&column| has_letter(column))
            .last();
        let to = (place.column..screen.size().1.get())
            .take_while(|&column| has_letter(column))
            .last();
        [from, to]
            .map(|column| Cursor {
                row: place.row,
                column: column.unwrap_or(place.column),
            })
            .to_vec()
    }
}

fn press(key: TerminalKey, held: Held, application: bool) -> Vec<u8> {
    use TerminalKey as Key;
    let modifier = 1 + u8::from(held.shift) + 2 * u8::from(held.alt) + 4 * u8::from(held.control);
    let letter = |letter: char| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{letter}")
        } else if application {
            format!("\x1bO{letter}")
        } else {
            format!("\x1b[{letter}")
        }
    };
    let number = |number: u8| {
        if modifier > 1 {
            format!("\x1b[{number};{modifier}~")
        } else {
            format!("\x1b[{number}~")
        }
    };
    let function = |letter: char| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{letter}")
        } else {
            format!("\x1bO{letter}")
        }
    };
    let alt = if held.alt { "\x1b" } else { "" };
    match key {
        Key::Enter => format!("{alt}\r"),
        Key::Tab if held.shift => "\x1b[Z".to_owned(),
        Key::Tab => format!("{alt}\t"),
        Key::Escape => format!("{alt}\x1b"),
        Key::Backspace if held.control => format!("{alt}\x08"),
        Key::Backspace => format!("{alt}\x7f"),
        Key::Up => letter('A'),
        Key::Down => letter('B'),
        Key::Right => letter('C'),
        Key::Left => letter('D'),
        Key::Home => letter('H'),
        Key::End => letter('F'),
        Key::Insert => number(2),
        Key::Delete => number(3),
        Key::PageUp => number(5),
        Key::PageDown => number(6),
        Key::F1 => function('P'),
        Key::F2 => function('Q'),
        Key::F3 => function('R'),
        Key::F4 => function('S'),
        Key::F5 => number(15),
        Key::F6 => number(17),
        Key::F7 => number(18),
        Key::F8 => number(19),
        Key::F9 => number(20),
        Key::F10 => number(21),
        Key::F11 => number(23),
        Key::F12 => number(24),
    }
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Held = Held {
        shift: false,
        alt: false,
        control: false,
    };
    const CONTROL: Held = Held {
        control: true,
        ..NONE
    };

    fn feed(terminal: &Terminal, text: &str) -> String {
        String::from_utf8(terminal.feed(text.as_bytes().to_vec())).unwrap()
    }

    fn text(row: &Row) -> String {
        row.runs.iter().map(|run| run.text.as_str()).collect()
    }

    #[test]
    fn shows_colours_and_places() {
        let terminal = Terminal::new(20, 4);
        feed(
            &terminal,
            "ab\x1b[1;31mred\x1b[0m \x1b[7mx\x1b[0m\r\n日本é!",
        );
        let sheet = terminal.sheet();
        assert_eq!(text(&sheet.rows[0]), "abred x");
        let runs = &sheet.rows[0].runs;
        assert_eq!((runs[1].column, runs[1].columns), (2, 3));
        assert!(runs[1].bold);
        assert_eq!(runs[1].ink, COLOURS[9]);
        assert_eq!(runs[3].paper, Some(INK));
        let runs = &sheet.rows[1].runs;
        assert_eq!((runs[0].column, runs[0].columns), (0, 2));
        assert_eq!(runs[2].column, 4);
        assert_eq!(runs.last().unwrap().text, "!");
        assert_eq!(sheet.cursor, Some(Cursor { row: 1, column: 6 }));
        assert!(sheet.rows[3].runs.is_empty());
    }

    #[test]
    fn answers_programs() {
        let terminal = Terminal::new(20, 4);
        assert_eq!(feed(&terminal, "abc\x1b[6n"), "\x1b[1;4R");
        assert_eq!(feed(&terminal, "\x1b[c"), "\x1b[?62;22c");
        assert_eq!(
            feed(&terminal, "\x1b]11;?\x07"),
            "\x1b]11;rgb:0f0f/1717/1515\x1b\\"
        );
        feed(&terminal, "\x1b]0;maya@attic\x07");
        assert_eq!(terminal.sheet().title, "maya@attic");
        assert_eq!(terminal.resize(40, 10), "{\"cols\":40,\"rows\":10}");
        assert_eq!(terminal.sheet().rows.len(), 10);
        terminal.resize(0, 0);
    }

    #[test]
    fn goes_back_and_forth() {
        let terminal = Terminal::new(20, 3);
        for number in 0..10 {
            feed(&terminal, &format!("line {number}\r\n"));
        }
        assert!(terminal.scroll(4, 0, 0).is_empty());
        let sheet = terminal.sheet();
        assert_eq!((text(&sheet.rows[0]).as_str(), sheet.back), ("line 4", 4));
        assert_eq!(sheet.cursor, None);
        terminal.scroll(-1, 0, 0);
        assert_eq!(terminal.sheet().back, 3);
        terminal.key(TerminalKey::Enter, NONE);
        assert_eq!(terminal.sheet().back, 0);
        // Programs that fill the window do that themselves.
        feed(&terminal, "\x1b[?1049h");
        assert_eq!(terminal.scroll(2, 0, 0), b"\x1b[A\x1b[A");
        feed(&terminal, "\x1b[?1000h\x1b[?1006h");
        assert_eq!(terminal.scroll(-1, 4, 2), b"\x1b[<65;5;3M");
    }

    #[test]
    fn sends_keys() {
        let terminal = Terminal::new(20, 3);
        assert_eq!(terminal.typed("Cé\n".into(), NONE), "Cé\r".as_bytes());
        assert_eq!(terminal.typed("c".into(), CONTROL), [3]);
        assert_eq!(terminal.key(TerminalKey::Up, NONE), b"\x1b[A");
        assert_eq!(terminal.key(TerminalKey::Right, CONTROL), b"\x1b[1;5C");
        assert_eq!(terminal.key(TerminalKey::F5, NONE), b"\x1b[15~");
        feed(&terminal, "\x1b[?1h");
        assert_eq!(terminal.key(TerminalKey::Up, NONE), b"\x1bOA");
    }

    #[test]
    fn pastes_without_running_anything() {
        let terminal = Terminal::new(20, 3);
        assert_eq!(terminal.pasted("a\r\nb".into()), b"a\rb");
        feed(&terminal, "\x1b[?2004h");
        assert_eq!(
            terminal.pasted("a\x1b[201~\nrm".into()),
            b"\x1b[200~a[201~\rrm\x1b[201~"
        );
    }

    #[test]
    fn copies_text() {
        let terminal = Terminal::new(20, 3);
        feed(&terminal, "one two-three four\r\nfive");
        let word = terminal.word_at(Cursor { row: 0, column: 6 });
        assert_eq!(word[0].column, 4);
        assert_eq!(
            terminal.text_between(word[0].clone(), word[1].clone()),
            "two-three"
        );
        assert!(terminal.word_at(Cursor { row: 0, column: 3 }).is_empty());
        let all =
            terminal.text_between(Cursor { row: 1, column: 3 }, Cursor { row: 0, column: 14 });
        assert_eq!(all, "four\nfive");
    }
}
