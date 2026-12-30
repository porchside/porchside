//! Reads SRT and WebVTT, and writes WebVTT, the only subtitles browsers play.

use std::fmt::Write;

/// Reads text in the encodings subtitle files are found in.
pub fn decode(bytes: &[u8]) -> String {
    if let Some((encoding, length)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding
            .decode_without_bom_handling(&bytes[length..])
            .0
            .into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

/// Reads "01:02:03,456", and the looser forms people write by hand.
fn parse_time(text: &str) -> Option<i64> {
    let text = text.trim().replace(',', ".");
    let (clock, fraction) = text.split_once('.').unwrap_or((&text, "0"));
    let mut seconds = 0;
    for part in clock.split(':') {
        seconds = seconds * 60 + part.trim().parse::<i64>().ok()?;
    }
    let digits: String = fraction.chars().take(3).collect();
    Some(seconds * 1000 + format!("{digits:0<3}").parse::<i64>().ok()?)
}

fn write_time(out: &mut String, ms: i64) {
    let _ = write!(
        out,
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    );
}

/// Something that is said, with its times in milliseconds.
#[derive(Debug, PartialEq)]
pub struct Line {
    pub start: i64,
    pub end: i64,
    pub text: String,
}

/// Reads SRT or WebVTT text.
pub fn read(text: &str) -> Vec<Line> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut found = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((start, end)) = line.split_once("-->") else {
            continue;
        };
        // WebVTT can have settings after the end time.
        let end = end.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (parse_time(start), parse_time(end)) else {
            continue;
        };
        let mut words = Vec::new();
        while let Some(line) = lines.peek() {
            if line.contains("-->") {
                // A missing blank line: the last line was the next number.
                if words
                    .last()
                    .is_some_and(|word: &&str| word.trim().parse::<u32>().is_ok())
                {
                    words.pop();
                }
                break;
            }
            let line = lines.next().unwrap_or("");
            if line.trim().is_empty() {
                break;
            }
            words.push(line);
        }
        if end > start && !words.is_empty() {
            found.push(Line {
                start,
                end,
                text: words.join("\n"),
            });
        }
    }
    found
}

/// Converts SRT or WebVTT text, moving every line by `shift` milliseconds.
/// Lines that would end before the start are left out.
pub fn to_vtt(text: &str, shift: i64) -> String {
    let mut out = String::from("WEBVTT\n");
    for Line { start, end, text } in read(text) {
        let (start, end) = ((start + shift).max(0), end + shift);
        if end <= start {
            continue;
        }
        out.push('\n');
        write_time(&mut out, start);
        out.push_str(" --> ");
        write_time(&mut out, end);
        out.push('\n');
        out.push_str(&text);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRT: &str = "1\r\n00:00:01,000 --> 00:00:03,500\r\nHello <i>there</i>\r\nsecond line\r\n\r\n2\r\n01:00:00,5 --> 01:00:02,000\r\nLater\r\n";

    #[test]
    fn converts() {
        assert_eq!(
            to_vtt(SRT, 0),
            "WEBVTT\n\n00:00:01.000 --> 00:00:03.500\nHello <i>there</i>\nsecond line\n\
             \n01:00:00.500 --> 01:00:02.000\nLater\n"
        );
    }

    #[test]
    fn shifts_and_drops_what_has_passed() {
        assert_eq!(
            to_vtt(SRT, -3_600_000),
            "WEBVTT\n\n00:00:00.500 --> 00:00:02.000\nLater\n"
        );
        assert!(to_vtt(SRT, -2000).contains("00:00:00.000 --> 00:00:01.500\nHello"));
    }

    #[test]
    fn copes_with_a_missing_blank_line() {
        let text = "1\n00:00:01,000 --> 00:00:02,000\nOne\n2\n00:00:03,000 --> 00:00:04,000\nTwo\n";
        assert_eq!(
            to_vtt(text, 0),
            "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nOne\n\n00:00:03.000 --> 00:00:04.000\nTwo\n"
        );
    }

    #[test]
    fn reads_common_encodings() {
        assert_eq!(decode("caf\u{e9}".as_bytes()), "café");
        assert_eq!(decode(b"\xEF\xBB\xBFcaf\xC3\xA9"), "café");
        assert_eq!(decode(b"caf\xE9"), "café");
        assert_eq!(decode(b"\xFF\xFEc\0a\0f\0\xE9\0"), "café");
    }
}
