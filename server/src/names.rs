//! Works out titles and subtitle languages from file names.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

const VIDEO: &[&str] = &[
    "mkv", "mp4", "m4v", "webm", "avi", "mov", "ts", "m2ts", "wmv", "mpg", "mpeg", "flv", "ogv",
];

/// Words that come after the title in release names.
const AFTER_TITLE: &[&str] = &[
    "2160p",
    "1080p",
    "1080i",
    "720p",
    "576p",
    "480p",
    "4k",
    "uhd",
    "hdr",
    "hdr10",
    "bluray",
    "blu-ray",
    "bdrip",
    "brrip",
    "dvdrip",
    "dvd",
    "webrip",
    "web-dl",
    "web",
    "hdtv",
    "remux",
    "x264",
    "x265",
    "h264",
    "h265",
    "hevc",
    "avc",
    "av1",
    "xvid",
    "divx",
    "aac",
    "ac3",
    "dts",
    "proper",
    "repack",
    "extended",
    "unrated",
    "remastered",
    "multi",
];

const LANGUAGES: &[(&str, &[&str])] = &[
    ("Arabic", &["ar", "ara", "arabic"]),
    ("Chinese", &["zh", "chi", "zho", "chinese"]),
    ("Dutch", &["nl", "dut", "nld", "dutch"]),
    ("English", &["en", "eng", "english"]),
    ("French", &["fr", "fre", "fra", "french"]),
    ("German", &["de", "ger", "deu", "german"]),
    ("Hindi", &["hi", "hin", "hindi"]),
    ("Italian", &["it", "ita", "italian"]),
    ("Japanese", &["ja", "jpn", "japanese"]),
    ("Korean", &["ko", "kor", "korean"]),
    ("Malayalam", &["ml", "mal", "malayalam"]),
    ("Polish", &["pl", "pol", "polish"]),
    ("Portuguese", &["pt", "por", "portuguese"]),
    ("Russian", &["ru", "rus", "russian"]),
    ("Spanish", &["es", "spa", "spanish"]),
    ("Swedish", &["sv", "swe", "swedish"]),
    ("Tamil", &["ta", "tam", "tamil"]),
    ("Telugu", &["te", "tel", "telugu"]),
    ("Turkish", &["tr", "tur", "turkish"]),
];

pub fn split_extension(name: &str) -> (&str, String) {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, extension.to_lowercase()),
        _ => (name, String::new()),
    }
}

pub fn is_video(name: &str) -> bool {
    let (stem, extension) = split_extension(name);
    let sample = stem
        .to_lowercase()
        .split(['.', '-', '_', ' '])
        .any(|word| word == "sample");
    !name.starts_with('.') && !sample && VIDEO.contains(&extension.as_str())
}

pub fn is_subtitle(name: &str) -> bool {
    !name.starts_with('.') && matches!(split_extension(name).1.as_str(), "srt" | "vtt")
}

fn number(text: &str) -> Option<u32> {
    (!text.is_empty() && text.len() <= 4 && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())?
}

/// Reads "S01E02" or "1x02".
fn season_and_episode(word: &str) -> Option<(u32, u32)> {
    let word = word.to_lowercase();
    if let Some((season, episode)) = word.strip_prefix('s').and_then(|rest| rest.split_once('e')) {
        let digits = episode.bytes().take_while(u8::is_ascii_digit).count();
        return Some((number(season)?, number(&episode[..digits])?));
    }
    let (season, episode) = word.split_once('x')?;
    (season.len() <= 2 && episode.len() >= 2).then_some(())?;
    Some((number(season)?, number(episode)?))
}

pub fn parse(file_name: &str) -> Title {
    let (stem, _) = split_extension(file_name);
    let words: Vec<&str> = stem
        .split(['.', '_', ' ', '(', ')', '[', ']', '{', '}'])
        .filter(|word| !word.is_empty() && *word != "-")
        .collect();

    let mut end = words.len();
    let (mut season, mut episode, mut year) = (None, None, None);
    if let Some((index, found)) = words
        .iter()
        .enumerate()
        .find_map(|(index, word)| Some((index, season_and_episode(word)?)))
    {
        (season, episode) = (Some(found.0), Some(found.1));
        end = index;
    }
    if let Some(index) = words[..end]
        .iter()
        .skip(1)
        .position(|word| AFTER_TITLE.contains(&word.to_lowercase().as_str()))
    {
        end = index + 1;
    }
    // The last year wins, so "2012 (2009)" and "Blade Runner 2049 2017" work.
    // A year that is the first word is part of the title.
    if let Some((index, found)) =
        words[..end]
            .iter()
            .enumerate()
            .skip(1)
            .rev()
            .find_map(|(index, word)| {
                let found = number(word)?;
                (1900..=2099).contains(&found).then_some((index, found))
            })
    {
        year = Some(found);
        end = index;
    }

    let title = words[..end].join(" ");
    Title {
        title: if title.is_empty() {
            stem.to_owned()
        } else {
            title
        },
        year,
        season,
        episode,
    }
}

/// A label for a subtitle file, such as "English (forced)".
pub fn subtitle_label(name: &str, video_stem: &str) -> String {
    let (stem, _) = split_extension(name);
    let rest = stem.strip_prefix(video_stem).unwrap_or(stem);
    let words: Vec<String> = rest
        .split(['.', '-', '_', ' ', '(', ')', '[', ']'])
        .map(str::to_lowercase)
        .collect();
    let language = LANGUAGES
        .iter()
        .find(|(_, codes)| words.iter().any(|word| codes.contains(&word.as_str())))
        .map_or("Subtitles", |(language, _)| language);
    let has = |wanted: &[&str]| words.iter().any(|word| wanted.contains(&word.as_str()));
    if has(&["forced"]) {
        format!("{language} (forced)")
    } else if has(&["sdh", "cc"]) {
        format!("{language} (with sounds)")
    } else {
        language.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(title: &str, year: Option<u32>) -> Title {
        Title {
            title: title.into(),
            year,
            season: None,
            episode: None,
        }
    }

    #[test]
    fn films() {
        for (name, title, year) in [
            (
                "Quiet.Harbour.2019.1080p.BluRay.x264.mkv",
                "Quiet Harbour",
                Some(2019),
            ),
            ("Quiet Harbour (2019).mp4", "Quiet Harbour", Some(2019)),
            ("Quiet_Harbour.mkv", "Quiet Harbour", None),
            ("Station 2049 2017 2160p.mkv", "Station 2049", Some(2017)),
            ("2012 (2009).mkv", "2012", Some(2009)),
            ("1917.mkv", "1917", None),
            ("The Last Ferry 1080p WEB-DL.mkv", "The Last Ferry", None),
            ("Web.mkv", "Web", None),
        ] {
            assert_eq!(parse(name), film(title, year), "{name}");
        }
    }

    #[test]
    fn episodes() {
        for name in [
            "Harbour.Street.S02E05.720p.mkv",
            "Harbour Street - 2x05 - The Tide.mkv",
            "harbour street s02e05e06.mkv",
        ] {
            let found = parse(name);
            assert_eq!(found.title.to_lowercase(), "harbour street", "{name}");
            assert_eq!((found.season, found.episode), (Some(2), Some(5)), "{name}");
        }
        assert_eq!(
            parse("Harbour Street 2015 S01E01.mkv").year,
            Some(2015),
            "the year of a show"
        );
    }

    #[test]
    fn kinds_of_file() {
        assert!(is_video("Film.MKV"));
        assert!(!is_video("film-sample.mkv"));
        assert!(!is_video("._Film.mkv"));
        assert!(!is_video("Film.srt"));
        assert!(is_subtitle("Film.en.SRT"));
    }

    #[test]
    fn subtitle_labels() {
        for (name, label) in [
            ("Film.srt", "Subtitles"),
            ("Film.en.srt", "English"),
            ("Film.eng.forced.srt", "English (forced)"),
            ("Film.ta.sdh.srt", "Tamil (with sounds)"),
            ("2_French.srt", "French"),
        ] {
            assert_eq!(subtitle_label(name, "Film"), label, "{name}");
        }
        // "It" and "Hi" in a title are not Italian and Hindi.
        assert_eq!(subtitle_label("Hi It Me.srt", "Hi It Me"), "Subtitles");
    }
}
