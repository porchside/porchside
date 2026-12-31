//! How to play a film on a device, and what its subtitles are called.

use std::collections::HashMap;

use crate::{
    Info, InsideText, Media, Picture, Problem, Server, Sound, TextFile, finished, next_episode,
};

/// Everything to know before a film starts.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Film {
    pub item: Media,
    /// The next episode, if there is one.
    pub next: Option<Media>,
    /// Nothing if nobody could find out. It may still play as it is.
    pub info: Option<Info>,
    pub files: Vec<TextFile>,
    /// Where someone stopped, and how long it is, in seconds.
    pub start: f64,
    pub length: f64,
}

#[uniffi::export]
impl Server {
    pub async fn film(&self, id: i64) -> Result<Film, Problem> {
        let items = self.media().await?;
        let found = items.iter().find(|item| item.id == id).cloned();
        let item = found.ok_or_else(|| Problem::Refused {
            status: 404,
            reason: "This isn't in your library any more.".to_owned(),
        })?;
        let files = self.text_files(id).await?;
        let info = self.info(id).await.ok();
        let length = info.as_ref().and_then(|info| info.duration);
        Ok(Film {
            next: next_episode(items, id),
            start: if finished(item.clone()) {
                0.0
            } else {
                item.position.unwrap_or(0.0)
            },
            length: length.or(item.duration).unwrap_or(0.0),
            item,
            info,
            files,
        })
    }
}

/// How a film is played: as it is, with only the sound converted, or all of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Way {
    Direct,
    Copy,
    Convert,
}

/// What to try after a way didn't work, because some files claim to be playable
/// and then aren't.
#[uniffi::export]
pub fn next_way(way: Way) -> Option<Way> {
    match way {
        Way::Direct => Some(Way::Copy),
        Way::Copy => Some(Way::Convert),
        Way::Convert => None,
    }
}

/// Hardware only plays the usual 8 bits of H.264, although it claims more.
fn is_odd(picture: &Picture) -> bool {
    picture.codec == "h264"
        && picture
            .pixels
            .as_deref()
            .is_some_and(|pixels| !["yuv420p", "yuvj420p"].contains(&pixels))
}

/// What the players of iPhones, iPads and Apple TVs can do.
#[uniffi::export]
pub fn apple_way(info: Info, track: u32) -> Way {
    let Some(picture) = &info.video else {
        return Way::Direct;
    };
    if !["h264", "hevc"].contains(&picture.codec.as_str()) || is_odd(picture) {
        return Way::Convert;
    }
    let format = info.format.as_deref().unwrap_or("");
    let heard = info
        .audio
        .get(track as usize)
        .is_none_or(|sound| ["aac", "mp3", "ac3", "eac3", "alac"].contains(&sound.codec.as_str()));
    if format.contains("mp4") && heard && track == 0 {
        Way::Direct
    } else {
        Way::Copy
    }
}

/// What an Android device can do, with the kinds that it has decoders for, such
/// as "video/hevc".
#[uniffi::export]
pub fn android_way(info: Info, track: u32, decoders: Vec<String>) -> Way {
    let Some(picture) = &info.video else {
        return Way::Direct;
    };
    let can = |kind: &str| {
        decoders
            .iter()
            .any(|decoder| decoder.eq_ignore_ascii_case(kind))
    };
    let seen = match picture.codec.as_str() {
        "h264" => "video/avc",
        "hevc" => "video/hevc",
        "av1" => "video/av01",
        "vp9" => "video/x-vnd.on2.vp9",
        "vp8" => "video/x-vnd.on2.vp8",
        "mpeg4" => "video/mp4v-es",
        "mpeg2video" => "video/mpeg2",
        _ => return Way::Convert,
    };
    if !can(seen) || is_odd(picture) {
        return Way::Convert;
    }
    let heard = |sound: &Sound| match sound.codec.as_str() {
        "aac" => can("audio/mp4a-latm"),
        "mp3" => can("audio/mpeg"),
        "ac3" => can("audio/ac3"),
        "eac3" => can("audio/eac3") || can("audio/eac3-joc"),
        "dts" => can("audio/vnd.dts"),
        "truehd" => can("audio/true-hd"),
        "opus" => can("audio/opus"),
        "vorbis" => can("audio/vorbis"),
        "flac" => can("audio/flac"),
        codec => codec.starts_with("pcm_"),
    };
    let format = info.format.as_deref().unwrap_or("");
    let opened = ["mp4", "matroska", "webm", "mpegts", "avi", "mpeg", "flv"]
        .iter()
        .any(|kind| format.contains(kind));
    if opened && info.audio.get(track as usize).is_none_or(heard) {
        Way::Direct
    } else if ["mpeg4", "mpeg2video", "vp8"].contains(&picture.codec.as_str()) {
        Way::Convert
    } else {
        Way::Copy
    }
}

/// Something to choose in the menu for subtitles or sound.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Choice {
    /// Subtitles inside the file count down from -1.
    pub id: i64,
    pub label: String,
}

/// Files have the older codes with three letters, such as "ger" for "de".
fn short(code: &str) -> String {
    const CODES: &str = "ara ar ben bn bul bg cat ca ces cs cze cs dan da deu de dut nl ell el eng en \
        est et fas fa fin fi fra fr fre fr ger de gre el guj gu heb he hin hi hrv hr hun hu ind id \
        isl is ice is ita it jpn ja kan kn kor ko lav lv lit lt mal ml mar mr may ms msa ms nld nl \
        nob nb nor no pan pa per fa pol pl por pt ron ro rum ro rus ru slk sk slo sk slv sl spa es \
        srp sr swe sv tam ta tel te tha th tur tr ukr uk urd ur vie vi zho zh chi zh";
    let code = code
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let mut words = CODES.split_whitespace();
    while let (Some(long), Some(short)) = (words.next(), words.next()) {
        if long == code {
            return short.to_owned();
        }
    }
    code
}

/// The languages in a film. The app knows what they are called.
#[uniffi::export]
pub fn languages_in(info: Info) -> Vec<String> {
    let sounds = info.audio.iter().map(|sound| &sound.language);
    let texts = info.texts.iter().map(|text| &text.language);
    let mut found: Vec<String> = sounds
        .chain(texts)
        .flatten()
        .filter(|code| *code != "und")
        .map(|code| short(code))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// `names` has what the languages are called.
fn label(
    language: Option<&str>,
    title: Option<&str>,
    names: &HashMap<String, String>,
    other: String,
) -> String {
    let name = language.and_then(|code| names.get(&short(code)));
    match (name, title.filter(|title| !title.trim().is_empty())) {
        (None, None) => other,
        (Some(name), None) => name.clone(),
        (None, Some(title)) => title.to_owned(),
        (Some(name), Some(title)) => {
            if title.to_lowercase().contains(&name.to_lowercase()) {
                title.to_owned()
            } else {
                format!("{name} ({title})")
            }
        }
    }
}

#[uniffi::export]
pub fn sound_choices(info: Info, names: HashMap<String, String>) -> Vec<Choice> {
    info.audio
        .iter()
        .enumerate()
        .map(|(place, sound)| Choice {
            id: place as i64,
            label: label(
                sound.language.as_deref(),
                sound.title.as_deref(),
                &names,
                format!("Sound {}", place + 1),
            ),
        })
        .collect()
}

/// All subtitles of a film: files next to it first, then those inside.
#[uniffi::export]
pub fn text_choices(
    files: Vec<TextFile>,
    info: Option<Info>,
    names: HashMap<String, String>,
) -> Vec<Choice> {
    let mut all: Vec<Choice> = files
        .iter()
        .map(|file| Choice {
            id: file.id,
            label: file.label.clone(),
        })
        .collect();
    let texts = info.map_or_default(|info| info.texts);
    for (place, text) in texts.iter().enumerate() {
        let other = if text.forced {
            "Foreign parts only".to_owned()
        } else {
            format!("Subtitles {}", place + 1)
        };
        let name = label(
            text.language.as_deref(),
            text.title.as_deref(),
            &names,
            other,
        );
        let mut label = if files.iter().any(|file| file.label == name) {
            format!("{name}, inside the film")
        } else {
            name.clone()
        };
        for copy in 2.. {
            if all.iter().all(|other| other.label != label) {
                break;
            }
            label = format!("{name} {copy}");
        }
        all.push(Choice {
            id: -1 - i64::from(text.index),
            label,
        });
    }
    all
}

/// The subtitles that someone most likely wants, or 0 for none. `languages` are
/// theirs, the first one before the others.
#[uniffi::export]
pub fn usual_text(files: Vec<TextFile>, info: Option<Info>, languages: Vec<String>) -> i64 {
    // Files next to the film were put there on purpose.
    if let Some(file) = files.first() {
        return file.id;
    }
    let texts = info.map_or_default(|info| info.texts);
    let full: Vec<&InsideText> = texts.iter().filter(|text| !text.forced).collect();
    let own = languages.iter().find_map(|own| {
        let is_own = |code: &String| short(code) == short(own);
        full.iter()
            .find(|text| text.language.as_ref().is_some_and(is_own))
    });
    own.or_else(|| full.iter().find(|text| text.usual))
        .or_else(|| full.first().filter(|_| full.len() == 1))
        .map_or(0, |text| -1 - i64::from(text.index))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(format: &str, video: &str, audio: &str) -> Info {
        let picture = Picture {
            codec: video.to_owned(),
            pixels: Some("yuv420p".to_owned()),
            height: Some(1080),
        };
        let sound = Sound {
            codec: audio.to_owned(),
            channels: Some(6),
            language: Some("eng".to_owned()),
            title: None,
        };
        Info {
            duration: Some(5400.0),
            format: Some(format.to_owned()),
            video: Some(picture),
            audio: vec![sound],
            texts: Vec::new(),
            pictures: 0,
        }
    }

    fn text(index: u32, language: &str) -> InsideText {
        InsideText {
            index,
            language: Some(language.to_owned()),
            title: None,
            usual: false,
            forced: false,
        }
    }

    #[test]
    fn chooses_for_apple() {
        let mp4 = "mov,mp4,m4a,3gp,3g2,mj2";
        let way = |format, video, audio| apple_way(info(format, video, audio), 0);
        assert_eq!(way(mp4, "h264", "aac"), Way::Direct);
        assert_eq!(way(mp4, "hevc", "eac3"), Way::Direct);
        assert_eq!(way(mp4, "h264", "dts"), Way::Copy);
        assert_eq!(way("matroska,webm", "h264", "aac"), Way::Copy);
        assert_eq!(way("matroska,webm", "vp9", "opus"), Way::Convert);
        assert_eq!(apple_way(info(mp4, "h264", "aac"), 1), Way::Copy);
        let mut odd = info(mp4, "h264", "aac");
        odd.video.as_mut().unwrap().pixels = Some("yuv420p10le".to_owned());
        assert_eq!(apple_way(odd, 0), Way::Convert);
    }

    #[test]
    fn chooses_for_android() {
        let decoders = ["video/avc", "video/x-vnd.on2.vp9", "audio/mp4a-latm"];
        let decoders: Vec<String> = decoders.map(str::to_owned).to_vec();
        let way =
            |format, video, audio| android_way(info(format, video, audio), 0, decoders.clone());
        assert_eq!(way("matroska,webm", "h264", "aac"), Way::Direct);
        assert_eq!(way("matroska,webm", "h264", "dts"), Way::Copy);
        assert_eq!(way("matroska,webm", "hevc", "aac"), Way::Convert);
        assert_eq!(way("asf", "wmv3", "wmav2"), Way::Convert);
        assert_eq!(way("asf", "h264", "aac"), Way::Copy);
        assert_eq!(next_way(Way::Direct), Some(Way::Copy));
        assert_eq!(next_way(Way::Convert), None);
    }

    #[test]
    fn names_what_there_is() {
        let mut film = info("matroska,webm", "h264", "aac");
        film.texts = vec![text(0, "ger"), text(1, "deu"), text(2, "und")];
        film.texts[2].forced = true;
        assert_eq!(languages_in(film.clone()), ["de", "en"]);
        let names = HashMap::from([
            ("de".to_owned(), "German".to_owned()),
            ("en".to_owned(), "English".to_owned()),
        ]);
        let files = vec![TextFile {
            id: 7,
            label: "German".to_owned(),
        }];
        let labels: Vec<_> = text_choices(files.clone(), Some(film.clone()), names.clone())
            .into_iter()
            .map(|choice| (choice.id, choice.label))
            .collect();
        assert_eq!(
            labels,
            [
                (7, "German".to_owned()),
                (-1, "German, inside the film".to_owned()),
                (-2, "German 2".to_owned()),
                (-3, "Foreign parts only".to_owned()),
            ]
        );
        assert_eq!(sound_choices(film.clone(), names)[0].label, "English");
        assert_eq!(usual_text(files, Some(film.clone()), vec![]), 7);
        let own = vec!["ta-IN".to_owned(), "de-DE".to_owned()];
        assert_eq!(usual_text(vec![], Some(film.clone()), own), -1);
        assert_eq!(usual_text(vec![], Some(film), vec!["fr".to_owned()]), 0);
        assert_eq!(usual_text(vec![], None, vec![]), 0);
    }
}
