//! VNC, which macOS and most screen sharing on Linux use. It is described in
//! RFC 6143, apart from the way that Macs ask for an account.

use std::{collections::HashMap, time::Duration};

use aes::Aes128;
use des::{
    Des,
    cipher::{Block, BlockCipherEncrypt, KeyInit},
};
use flate2::{Decompress, FlushDecompress};
use num_bigint::BigUint;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader, split},
    sync::mpsc,
    task::yield_now,
    time::{Instant, sleep_until, timeout},
};

use super::{
    Line, Needs, SIGN_IN_TIMEOUT, Said, ScreenError, SignIn,
    keys::{begins_shortcut, character, keysym, keysym_of, latin},
    pasteboard::Pasteboard,
    picture::{Area, Cursor, View},
    strange,
};

/// How a device lets people in.
const NOTHING: u8 = 1;
const PASSWORD: u8 = 2;
const APPLE_ACCOUNT: u8 = 30;

const RAW: i32 = 0;
const COPY: i32 = 1;
const ZRLE: i32 = 16;
const CURSOR: i32 = -239;
const NEW_SIZE: i32 = -223;
/// The best first.
const ENCODINGS: [i32; 5] = [ZRLE, COPY, RAW, CURSOR, NEW_SIZE];

const MAX_REASON: usize = 1000;
const MAX_NAME: usize = 4096;
const MAX_COPIED: usize = 1024 * 1024;
const MAX_CURSOR: usize = 512;
/// Nobody has more fingers than this.
const MOST_KEYS: usize = 32;
const ZRLE_TILE: usize = 64;
/// Asking for the next picture sooner would only make the device busy.
const PAUSE: Duration = Duration::from_millis(25);
/// How often one update may draw the whole screen, and change its size. A few
/// bytes are enough to ask for a lot of work.
const MOST_DRAWN: usize = 16;
const MOST_SIZES: usize = 4;

type Result<T> = std::result::Result<T, ScreenError>;

/// What the device wants to know, found out without signing in.
pub async fn needs(mut line: impl Line) -> Result<Needs> {
    let (_, kinds) = greet(&mut line).await?;
    Ok(match choose(&kinds)? {
        NOTHING => Needs::Nothing,
        PASSWORD => Needs::Password,
        _ => Needs::Account,
    })
}

pub async fn run(
    line: impl Line,
    sign_in: SignIn,
    view: &View,
    said: mpsc::Receiver<Said>,
    pasteboard: Option<Pasteboard>,
) -> Result<()> {
    let mut line = BufReader::new(line);
    let (kind, size) = timeout(SIGN_IN_TIMEOUT, start(&mut line, &sign_in))
        .await
        .map_err(|_| ScreenError::Timeout)??;
    drop(sign_in);
    if !view.resize(size.0.into(), size.1.into()) {
        return Err(strange("its size"));
    }
    // Otherwise nobody has shown that the account is theirs.
    let pasteboard = pasteboard.filter(|_| kind == APPLE_ACCOUNT);
    let hands = Hands {
        pointer: (size.0 / 2, size.1 / 2),
        ..Hands::default()
    };
    let (from, to) = split(line);
    let (ask, asked) = mpsc::unbounded_channel();
    let screen = Screen {
        from,
        ask,
        size,
        zlib: Decompress::new(true),
    };
    tokio::select! {
        result = screen.follow(view) => result,
        result = answer(to, asked, said, view, pasteboard, hands) => result,
    }
}

/// The version of the protocol, and the ways to sign in that the device offers.
async fn greet(line: &mut (impl AsyncRead + AsyncWrite + Unpin)) -> Result<(u8, Vec<u8>)> {
    let mut hello = [0; 12];
    line.read_exact(&mut hello).await?;
    let number = |part: &[u8]| std::str::from_utf8(part).ok()?.parse::<u32>().ok();
    let (Some(b"RFB "), Some(major), Some(minor)) =
        (hello.get(..4), number(&hello[4..7]), number(&hello[8..11]))
    else {
        return Err(strange("it doesn't speak VNC"));
    };
    let version = match (major, minor) {
        (0..=3, 0..=6) => 3,
        (0..=3, 7) => 7,
        // Macs say 3.889.
        _ => 8,
    };
    line.write_all(format!("RFB 003.{version:03}\n").as_bytes())
        .await?;
    line.flush().await?;

    let mut kinds = Vec::new();
    if version == 3 {
        kinds.extend(u8::try_from(line.read_u32().await?));
    } else {
        let count = line.read_u8().await?;
        kinds.resize(count.into(), 0);
        line.read_exact(&mut kinds).await?;
    }
    if matches!(kinds[..], [] | [0]) {
        return Err(match reason(line).await? {
            reason if reason.is_empty() => ScreenError::Closed,
            reason => ScreenError::ClosedBecause(reason),
        });
    }
    Ok((version, kinds))
}

async fn reason(line: &mut (impl AsyncRead + Unpin)) -> Result<String> {
    let length = line.read_u32().await? as usize;
    let mut text = vec![0; length.min(MAX_REASON)];
    line.read_exact(&mut text).await?;
    let text: String = String::from_utf8_lossy(&text)
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    Ok(text.trim().trim_end_matches('.').to_owned())
}

fn choose(kinds: &[u8]) -> Result<u8> {
    [NOTHING, APPLE_ACCOUNT, PASSWORD]
        .into_iter()
        .find(|kind| kinds.contains(kind))
        .ok_or(ScreenError::Unsupported(
            "This device only offers ways to sign in to its screen that Porchside doesn't know. \
             Turn on signing in with a VNC password there.",
        ))
}

/// Signs in, and returns how it did that and how large the screen is.
async fn start(
    line: &mut (impl AsyncRead + AsyncWrite + Unpin),
    sign_in: &SignIn,
) -> Result<(u8, (u16, u16))> {
    let (version, kinds) = greet(line).await?;
    let kind = choose(&kinds)?;
    tracing::debug!(version, ?kinds, kind, "signing in to a screen");
    if version > 3 {
        line.write_all(&[kind]).await?;
        line.flush().await?;
    }
    match kind {
        PASSWORD => {
            let mut question = [0; 16];
            line.read_exact(&mut question).await?;
            line.write_all(&prove_password(&sign_in.password, question))
                .await?;
        }
        APPLE_ACCOUNT => {
            let generator = line.read_u16().await?;
            let length = usize::from(line.read_u16().await?);
            if !(16..=1024).contains(&length) {
                return Err(strange("how it asks for the account"));
            }
            let (mut prime, mut theirs) = (vec![0; length], vec![0; length]);
            line.read_exact(&mut prime).await?;
            line.read_exact(&mut theirs).await?;
            let answer = prove_account(sign_in, generator, &prime, &theirs)?;
            line.write_all(&answer).await?;
        }
        _ => {}
    }
    line.flush().await?;
    if (version == 8 || kind != NOTHING) && line.read_u32().await? != 0 {
        let reason = if version == 8 {
            // Some devices hang up without giving a reason.
            reason(line).await.unwrap_or_default()
        } else {
            String::new()
        };
        return Err(if reason.is_empty() {
            ScreenError::Refused
        } else {
            ScreenError::RefusedBecause(reason)
        });
    }

    tracing::debug!("signed in to a screen");
    // Others may look at the same screen, such as the person in front of it.
    line.write_all(&[1]).await?;
    line.flush().await?;
    let size = (line.read_u16().await?, line.read_u16().await?);
    let mut format = [0; 16];
    line.read_exact(&mut format).await?;
    let name = line.read_u32().await? as usize;
    if name > MAX_NAME {
        return Err(strange("its name"));
    }
    line.read_exact(&mut vec![0; name]).await?;
    tracing::debug!(?size, "found a screen");

    // Four bytes for each pixel: red, green, blue and one that isn't used.
    let mut wishes = vec![
        0, 0, 0, 0, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0,
    ];
    wishes.extend([2, 0, 0, ENCODINGS.len() as u8]);
    wishes.extend(ENCODINGS.iter().flat_map(|encoding| encoding.to_be_bytes()));
    wishes.extend(ask_for_picture(size, false));
    line.write_all(&wishes).await?;
    line.flush().await?;
    Ok((kind, size))
}

/// Old and weak, but it never leaves the SSH connection.
fn prove_password(password: &str, mut question: [u8; 16]) -> [u8; 16] {
    let mut letters = password.bytes().map(u8::reverse_bits);
    let key: [u8; 8] = std::array::from_fn(|_| letters.next().unwrap_or_default());
    let des = Des::new(&key.into());
    for half in question.as_chunks_mut::<8>().0 {
        let mut block = Block::<Des>::default();
        block.copy_from_slice(half);
        des.encrypt_block(&mut block);
        half.copy_from_slice(&block);
    }
    question
}

/// Agrees on a secret with the Mac, and sends the name and password with it.
fn prove_account(sign_in: &SignIn, generator: u16, prime: &[u8], theirs: &[u8]) -> Result<Vec<u8>> {
    let mut account: [u8; 128] = rand::random();
    for (place, text) in account
        .as_chunks_mut::<64>()
        .0
        .iter_mut()
        .zip([&sign_in.username, &sign_in.password])
    {
        let bytes = text.as_bytes();
        // It ends with a zero, so nothing longer fits.
        if bytes.len() >= place.len() || bytes.contains(&0) {
            return Err(ScreenError::Refused);
        }
        place[..bytes.len()].copy_from_slice(bytes);
        place[bytes.len()] = 0;
    }

    let number = BigUint::from_bytes_be;
    let modulus = number(prime);
    if modulus <= BigUint::from(2u8) {
        return Err(strange("how it asks for the account"));
    }
    let mut own = vec![0; prime.len()];
    for part in own.chunks_mut(32) {
        part.copy_from_slice(&rand::random::<[u8; 32]>()[..part.len()]);
    }
    let own = number(&own);
    let filled = |number: BigUint| {
        let bytes = number.to_bytes_be();
        let mut filled = vec![0; prime.len() - bytes.len()];
        filled.extend(bytes);
        filled
    };
    let secret = filled(number(theirs).modpow(&own, &modulus));
    let public = filled(BigUint::from(generator).modpow(&own, &modulus));

    let aes = Aes128::new(&md5::compute(secret).0.into());
    for part in account.as_chunks_mut::<16>().0 {
        let mut block = Block::<Aes128>::default();
        block.copy_from_slice(part);
        aes.encrypt_block(&mut block);
        part.copy_from_slice(&block);
    }
    Ok([&account[..], &public].concat())
}

fn ask_for_picture((width, height): (u16, u16), only_changes: bool) -> Vec<u8> {
    let mut message = vec![3, only_changes.into(), 0, 0, 0, 0];
    message.extend(width.to_be_bytes());
    message.extend(height.to_be_bytes());
    message
}

struct Screen<R> {
    from: R,
    ask: mpsc::UnboundedSender<Vec<u8>>,
    size: (u16, u16),
    /// Everything in ZRLE is one long stream.
    zlib: Decompress,
}

impl<R: AsyncRead + Unpin> Screen<R> {
    async fn follow(mut self, view: &View) -> Result<()> {
        let mut next = Instant::now();
        loop {
            match self.from.read_u8().await? {
                0 => {
                    let before = self.size;
                    self.picture(view).await?;
                    sleep_until(next).await;
                    next = Instant::now() + PAUSE;
                    let _ = self
                        .ask
                        .send(ask_for_picture(self.size, self.size == before));
                }
                1 => {
                    // Colours by number, which were never asked for.
                    self.bytes(3).await?;
                    let count = self.from.read_u16().await?;
                    self.bytes(usize::from(count) * 6).await?;
                }
                2 => {} // A bell.
                3 => {
                    self.bytes(3).await?;
                    let length = self.from.read_u32().await? as usize;
                    if length > MAX_COPIED {
                        return Err(strange("what was copied there"));
                    }
                    let bytes = self.bytes(length).await?;
                    view.copied(match String::from_utf8(bytes) {
                        Ok(text) => text,
                        Err(other) => other.as_bytes().iter().copied().map(char::from).collect(),
                    });
                }
                other => return Err(strange(format!("message {other}"))),
            }
        }
    }

    async fn bytes(&mut self, count: usize) -> Result<Vec<u8>> {
        let mut bytes = vec![0; count];
        self.from.read_exact(&mut bytes).await?;
        Ok(bytes)
    }

    async fn picture(&mut self, view: &View) -> Result<()> {
        let all = |(width, height): (u16, u16)| {
            let pixels = usize::from(width).saturating_mul(height.into());
            pixels.saturating_mul(MOST_DRAWN)
        };
        let (mut left, mut sizes) = (all(self.size), 0);
        self.from.read_u8().await?;
        for _ in 0..self.from.read_u16().await? {
            // So that this ends when nobody watches any more.
            yield_now().await;
            let [x, y, width, height] = [
                self.from.read_u16().await?,
                self.from.read_u16().await?,
                self.from.read_u16().await?,
                self.from.read_u16().await?,
            ];
            let encoding = self.from.read_i32().await?;
            let area = Area {
                x: x.into(),
                y: y.into(),
                width: width.into(),
                height: height.into(),
            };
            let inside = area.x + area.width <= self.size.0.into()
                && area.y + area.height <= self.size.1.into();
            if !inside && !matches!(encoding, CURSOR | NEW_SIZE) {
                return Err(strange("a picture outside of the screen"));
            }
            if inside {
                left = left
                    .checked_sub(area.width * area.height)
                    .ok_or_else(|| strange("more pictures than anyone can see"))?;
            }
            let stride = area.width * 4;
            let fits = match encoding {
                RAW => {
                    let pixels = self.bytes(stride * area.height).await?;
                    view.draw(area, &pixels, stride)
                }
                COPY => {
                    let from = (self.from.read_u16().await?, self.from.read_u16().await?);
                    view.copy(area, from.0.into(), from.1.into())
                }
                ZRLE => {
                    let length = self.from.read_u32().await? as usize;
                    let most = most_bytes(area);
                    if length > most + 1024 {
                        return Err(strange("a picture that is too long"));
                    }
                    let packed = self.bytes(length).await?;
                    let unpacked = self.unpack(&packed, most)?;
                    view.draw(area, &tiles(&unpacked, area)?, stride)
                }
                CURSOR => {
                    if area.width.max(area.height) > MAX_CURSOR {
                        return Err(strange("its pointer"));
                    }
                    let mut pixels = self.bytes(stride * area.height).await?;
                    let row = area.width.div_ceil(8);
                    let seen = self.bytes(row * area.height).await?;
                    for (at, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let (x, y) = (at % area.width, at / area.width);
                        let bit = seen[y * row + x / 8] >> (7 - x % 8) & 1;
                        pixel[3] = bit * 255;
                    }
                    view.point(Cursor {
                        x: area.x,
                        y: area.y,
                        width: area.width,
                        height: area.height,
                        pixels,
                    });
                    true
                }
                NEW_SIZE => {
                    self.size = (width, height);
                    left = all(self.size);
                    sizes += 1;
                    if sizes > MOST_SIZES {
                        return Err(strange("its size"));
                    }
                    view.resize(area.width, area.height)
                }
                other => return Err(strange(format!("encoding {other}"))),
            };
            if !fits {
                return Err(strange("a picture outside of the screen"));
            }
        }
        Ok(())
    }

    /// Something small can become very large, so it stops where it has to end.
    fn unpack(&mut self, mut packed: &[u8], most: usize) -> Result<Vec<u8>> {
        let mut out = Vec::with_capacity(most.min(packed.len() * 4 + 64));
        loop {
            let before = (self.zlib.total_in(), self.zlib.total_out());
            self.zlib
                .decompress_vec(packed, &mut out, FlushDecompress::Sync)
                .map_err(|_| strange("a picture that can't be unpacked"))?;
            let read = (self.zlib.total_in() - before.0) as usize;
            packed = &packed[read..];
            if out.len() < out.capacity() {
                if packed.is_empty() {
                    return Ok(out);
                }
                if read == 0 && self.zlib.total_out() == before.1 {
                    return Err(strange("a picture that can't be unpacked"));
                }
            } else if out.len() > most {
                return Err(strange("a picture that is too long"));
            } else {
                out.reserve(out.len().max(64));
            }
        }
    }
}

/// The most that a picture can take in ZRLE: every pixel as a run of its own,
/// and a full palette for every tile.
fn most_bytes(area: Area) -> usize {
    let tiles = area.width.div_ceil(ZRLE_TILE) * area.height.div_ceil(ZRLE_TILE);
    area.width * area.height * 4 + tiles * 400
}

/// Reads what a part of the screen looks like from its tiles.
fn tiles(data: &[u8], area: Area) -> Result<Vec<u8>> {
    let mut data = Tiles(data);
    let mut pixels = vec![255; area.width * area.height * 4];
    for top in (0..area.height).step_by(ZRLE_TILE) {
        for left in (0..area.width).step_by(ZRLE_TILE) {
            let width = ZRLE_TILE.min(area.width - left);
            let height = ZRLE_TILE.min(area.height - top);
            let mut place = 0;
            let mut paint = |colour: [u8; 3], count: usize| {
                if place + count > width * height {
                    return Err(strange("a tile that is too long"));
                }
                for at in place..place + count {
                    let start = ((top + at / width) * area.width + left + at % width) * 4;
                    pixels[start..start + 3].copy_from_slice(&colour);
                }
                place += count;
                Ok(())
            };
            match data.byte()? {
                0 => {
                    for _ in 0..width * height {
                        paint(data.colour()?, 1)?;
                    }
                }
                1 => paint(data.colour()?, width * height)?,
                size @ 2..=16 => {
                    let palette = data.palette(size)?;
                    let bits = match size {
                        2 => 1,
                        3..=4 => 2,
                        _ => 4,
                    };
                    for _ in 0..height {
                        let mut byte = 0;
                        for x in 0..width {
                            if x * bits % 8 == 0 {
                                byte = data.byte()?;
                            }
                            let index = byte >> (8 - bits);
                            byte <<= bits;
                            paint(*palette.get(usize::from(index)).ok_or_else(colour)?, 1)?;
                        }
                    }
                }
                128 => {
                    let mut left = width * height;
                    while left > 0 {
                        let colour = data.colour()?;
                        let count = data.run()?;
                        paint(colour, count)?;
                        left -= count;
                    }
                }
                size @ 130..=255 => {
                    let palette = data.palette(size - 128)?;
                    let mut left = width * height;
                    while left > 0 {
                        let index = data.byte()?;
                        let found = palette.get(usize::from(index & 127)).ok_or_else(colour)?;
                        let count = if index & 128 == 0 { 1 } else { data.run()? };
                        paint(*found, count)?;
                        left -= count;
                    }
                }
                other => return Err(strange(format!("tile {other}"))),
            }
        }
    }
    Ok(pixels)
}

fn colour() -> ScreenError {
    strange("a colour that isn't there")
}

struct Tiles<'a>(&'a [u8]);

impl Tiles<'_> {
    fn byte(&mut self) -> Result<u8> {
        let (first, rest) = self
            .0
            .split_first()
            .ok_or_else(|| strange("a short tile"))?;
        self.0 = rest;
        Ok(*first)
    }

    fn colour(&mut self) -> Result<[u8; 3]> {
        Ok([self.byte()?, self.byte()?, self.byte()?])
    }

    fn palette(&mut self, size: u8) -> Result<Vec<[u8; 3]>> {
        (0..size).map(|_| self.colour()).collect()
    }

    fn run(&mut self) -> Result<usize> {
        let mut length = 1;
        loop {
            let more = self.byte()?;
            length += usize::from(more);
            if length > ZRLE_TILE * ZRLE_TILE {
                return Err(strange("a tile that is too long"));
            }
            if more != 255 {
                return Ok(length);
            }
        }
    }
}

/// Sends what the person does. Ends when they leave.
async fn answer(
    mut to: impl AsyncWrite + Unpin,
    mut asked: mpsc::UnboundedReceiver<Vec<u8>>,
    mut said: mpsc::Receiver<Said>,
    view: &View,
    mut pasteboard: Option<Pasteboard>,
    mut hands: Hands,
) -> Result<()> {
    // A screen that is asleep only wakes up if someone is there.
    to.write_all(&hands.point(0)).await?;
    to.flush().await?;
    loop {
        let message = tokio::select! {
            Some(message) = asked.recv() => message,
            said = said.recv() => {
                let Some(said) = said else {
                    return Ok(());
                };
                if let Some(pasteboard) = &mut pasteboard
                    && pasteboard.notice(&said).await
                {
                    continue;
                }
                hands.messages(said, view)
            }
        };
        to.write_all(&message).await?;
        to.flush().await?;
    }
}

/// Where the pointer is and what is held down.
#[derive(Default)]
struct Hands {
    pointer: (u16, u16),
    buttons: u8,
    keys: HashMap<String, u32>,
}

impl Hands {
    fn messages(&mut self, said: Said, view: &View) -> Vec<u8> {
        let press = |number: u32, down: bool| {
            let mut message = vec![4, down.into(), 0, 0];
            message.extend(number.to_be_bytes());
            message
        };
        match said {
            Said::Drawn => Vec::new(),
            Said::Pointer { x, y, buttons } => {
                self.pointer = view.locate(x, y);
                self.buttons = buttons & 7;
                self.point(0)
            }
            // Each step of the wheel is a button that is pressed for a moment.
            Said::Wheel { x, y } => [(y, 8, 16), (x, 32, 64)]
                .into_iter()
                .flat_map(|(steps, back, forward)| {
                    let button = if steps < 0 { back } else { forward };
                    let step = [self.point(button), self.point(0)].concat();
                    step.repeat(steps.unsigned_abs().min(10).into())
                })
                .collect(),
            Said::Key { code, key, down } => match self.key(code, &key, down) {
                Some(number) => press(number, down),
                None => Vec::new(),
            },
            Said::Text { text } => text
                .chars()
                .map(keysym_of)
                .flat_map(|number| [press(number, true), press(number, false)].concat())
                .collect(),
            Said::Copied { text } => {
                // Only the letters of Western Europe can be sent.
                let text: Vec<u8> = text
                    .chars()
                    .take(MAX_COPIED)
                    .map(|character| u8::try_from(character).unwrap_or(b'?'))
                    .collect();
                let mut message = vec![6, 0, 0, 0];
                message.extend((text.len() as u32).to_be_bytes());
                message.extend(text);
                message
            }
        }
    }

    /// The pointer with what is held, and one button more.
    fn point(&self, button: u8) -> Vec<u8> {
        let (x, y) = self.pointer;
        let mut message = vec![5, self.buttons | button];
        message.extend(x.to_be_bytes());
        message.extend(y.to_be_bytes());
        message
    }

    /// A key ends as what it began, even if Shift or Control changed meanwhile.
    fn key(&mut self, code: String, key: &str, down: bool) -> Option<u32> {
        let name = if code.is_empty() { key } else { &code };
        if !down {
            return self.keys.remove(name).or_else(|| keysym(&code, key));
        }
        if let Some(number) = self.keys.get(name) {
            return Some(*number);
        }
        let shortcut = self.keys.keys().any(|code| begins_shortcut(code));
        let is_foreign = key == "Dead" || character(key).is_some_and(|letter| !letter.is_ascii());
        let letter = latin(&code).filter(|_| shortcut && is_foreign);
        let number = letter.map(keysym_of).or_else(|| keysym(&code, key))?;
        if self.keys.len() < MOST_KEYS {
            self.keys.insert(name.to_owned(), number);
        }
        Some(number)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: usize, height: usize) -> Area {
        Area {
            x: 0,
            y: 0,
            width,
            height,
        }
    }

    fn reds(pixels: &[u8]) -> Vec<u8> {
        pixels.chunks(4).map(|pixel| pixel[0]).collect()
    }

    #[test]
    fn a_password_is_proven_as_others_do_it() {
        // A password, a question, and the answer that another program gave.
        let known = std::fs::read_to_string("tests/vnc-password.txt").unwrap();
        let known: Vec<&str> = known.lines().collect();
        let question = known[1].as_bytes().try_into().unwrap();
        let answer = prove_password(known[0], question);
        let hex: String = answer.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(hex, known[2]);
        // Only the first eight letters count.
        assert_eq!(known[0].len(), 8);
        assert_eq!(answer, prove_password(&known[0].repeat(2), question));
    }

    #[test]
    fn a_mac_can_read_the_account() {
        use des::cipher::BlockCipherDecrypt;
        let sign_in = SignIn {
            username: "maya".into(),
            password: "caf\u{e9}".into(),
            width: 1,
            height: 1,
            only_with_proof: false,
        };
        let prime = BigUint::parse_bytes(b"FFFFFFFFFFFFFFC5FFFFFFFFFFFFFF43", 16).unwrap();
        let (prime_bytes, secret) = (prime.to_bytes_be(), BigUint::from(123_456_789u32));
        let theirs = BigUint::from(5u8).modpow(&secret, &prime).to_bytes_be();
        let mut padded = vec![0; prime_bytes.len() - theirs.len()];
        padded.extend(theirs);
        let answer = prove_account(&sign_in, 5, &prime_bytes, &padded).unwrap();
        assert_eq!(answer.len(), 128 + prime_bytes.len());

        let shared = BigUint::from_bytes_be(&answer[128..]).modpow(&secret, &prime);
        let shared = shared.to_bytes_be();
        let mut padded = vec![0; prime_bytes.len() - shared.len()];
        padded.extend(shared);
        let aes = Aes128::new(&md5::compute(padded).0.into());
        let mut plain = Vec::new();
        for part in answer[..128].as_chunks::<16>().0 {
            let mut block = Block::<Aes128>::default();
            block.copy_from_slice(part);
            aes.decrypt_block(&mut block);
            plain.extend_from_slice(&block);
        }
        assert!(plain.starts_with(b"maya\0"));
        assert!(plain[64..].starts_with("caf\u{e9}\0".as_bytes()));

        let long = SignIn {
            username: "x".repeat(64),
            ..sign_in
        };
        assert!(prove_account(&long, 5, &prime_bytes, &prime_bytes).is_err());
        assert!(prove_account(&long, 5, &[0; 16], &[0; 16]).is_err());
    }

    #[test]
    fn every_kind_of_tile_is_read() {
        let read = |data: &[u8], width, height| tiles(data, area(width, height));
        assert_eq!(reds(&read(&[0, 1, 0, 0, 2, 0, 0], 2, 1).unwrap()), [1, 2]);
        assert_eq!(reds(&read(&[1, 9, 0, 0], 2, 2).unwrap()), [9; 4]);
        // Two colours, one bit for each pixel, and every row begins a new byte.
        let two = [2, 5, 0, 0, 6, 0, 0, 0b0100_0000, 0b1000_0000];
        assert_eq!(reds(&read(&two, 2, 2).unwrap()), [5, 6, 6, 5]);
        assert_eq!(
            reds(&read(&[128, 7, 0, 0, 2, 8, 0, 0, 0], 2, 2).unwrap()),
            [7, 7, 7, 8]
        );
        let palette = [130, 5, 0, 0, 6, 0, 0, 1, 0x80, 2];
        assert_eq!(reds(&read(&palette, 2, 2).unwrap()), [6, 5, 5, 5]);
        // The second tile begins where the first one ends.
        let wide = read(&[1, 3, 0, 0, 1, 4, 0, 0], 65, 1).unwrap();
        assert_eq!(reds(&wide)[63..], [3, 4]);
    }

    #[test]
    fn broken_tiles_are_refused() {
        for data in [
            &[][..],
            &[0, 1, 0],
            &[17],
            &[129],
            &[3, 1, 0, 0, 2, 0, 0, 3, 0, 0, 0xff],
            &[128, 7, 0, 0, 4],
            &[128, 7, 0, 0, 255, 255, 255],
            &[130, 5, 0, 0, 6, 0, 0, 2],
        ] {
            assert!(tiles(data, area(2, 2)).is_err(), "{data:?}");
        }
    }

    #[tokio::test]
    async fn a_few_bytes_cant_ask_for_endless_work() {
        let update = async |count: u16, rectangle: &[u8]| {
            let mut data = vec![0];
            data.extend(count.to_be_bytes());
            data.extend(rectangle.repeat(count.into()));
            let mut screen = Screen {
                from: &data[..],
                ask: mpsc::unbounded_channel().0,
                size: (64, 64),
                zlib: Decompress::new(true),
            };
            let view = View::default();
            assert!(view.resize(64, 64));
            screen.picture(&view).await
        };
        let copy = [0, 0, 0, 0, 0, 64, 0, 64, 0, 0, 0, 1, 0, 0, 0, 0];
        assert!(update(16, &copy).await.is_ok());
        assert!(update(17, &copy).await.is_err());
        let size = [&[0, 0, 0, 0, 1, 0, 1, 0][..], &NEW_SIZE.to_be_bytes()].concat();
        assert!(update(4, &size).await.is_ok());
        assert!(update(5, &size).await.is_err());
    }

    #[test]
    fn pictures_that_grow_without_end_are_refused() {
        use flate2::{Compression, write::ZlibEncoder};
        use std::io::Write;
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(&vec![0; 4 * 1024 * 1024]).unwrap();
        let packed = encoder.finish().unwrap();
        let screen = || Screen {
            from: tokio::io::empty(),
            ask: mpsc::unbounded_channel().0,
            size: (1, 1),
            zlib: Decompress::new(true),
        };
        assert!(screen().unpack(&packed, 1000).is_err());
        assert_eq!(screen().unpack(&packed, 5 << 20).unwrap().len(), 4 << 20);
        assert!(screen().unpack(b"not packed at all", 1000).is_err());
    }

    #[test]
    fn the_wheel_and_the_keys_are_sent() {
        let view = View::default();
        assert!(view.resize(100, 100));
        let mut hands = Hands::default();
        let mut send = |said| hands.messages(said, &view);
        let moved = Said::Pointer {
            x: 3,
            y: 4,
            buttons: 1,
        };
        assert_eq!(send(moved), [5, 1, 0, 3, 0, 4]);
        // What is held stays so while the wheel turns.
        let up = [5, 9, 0, 3, 0, 4, 5, 1, 0, 3, 0, 4];
        assert_eq!(send(Said::Wheel { x: 0, y: -2 }), up.repeat(2));
        let text = Said::Text {
            text: "\u{e9}".into(),
        };
        assert_eq!(
            send(text),
            [4, 1, 0, 0, 0, 0, 0, 0xe9, 4, 0, 0, 0, 0, 0, 0, 0xe9]
        );
        let copied = Said::Copied {
            text: "a\u{20ac}".into(),
        };
        assert_eq!(send(copied), [6, 0, 0, 0, 0, 0, 0, 2, b'a', b'?']);
    }
    #[test]
    fn shortcuts_work_in_every_alphabet() {
        let view = View::default();
        let mut hands = Hands::default();
        let mut key = |code: &str, key: &str, down| {
            let (code, key) = (code.to_owned(), key.to_owned());
            let message = hands.messages(Said::Key { code, key, down }, &view);
            message
                .last_chunk()
                .map(|number| u32::from_be_bytes(*number))
        };
        // Someone writes in Russian, and copies something.
        assert_eq!(key("KeyC", "\u{441}", true), Some(0x0100_0441));
        assert_eq!(key("KeyC", "\u{441}", false), Some(0x0100_0441));
        assert_eq!(key("ControlLeft", "Control", true), Some(0xffe3));
        assert_eq!(key("KeyC", "\u{441}", true), Some(0x63));
        assert_eq!(key("ControlLeft", "Control", false), Some(0xffe3));
        assert_eq!(key("KeyC", "\u{441}", false), Some(0x63));
        // On a French keyboard, A is where Americans have Q.
        assert_eq!(key("MetaLeft", "Meta", true), Some(0xffeb));
        assert_eq!(key("KeyQ", "a", true), Some(0x61));
        assert_eq!(key("KeyQ", "a", false), Some(0x61));
        assert_eq!(key("MetaLeft", "Meta", false), Some(0xffeb));
        assert_eq!(key("KeyE", "Dead", true), None);
    }
}
