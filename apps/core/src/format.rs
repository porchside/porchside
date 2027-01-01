//! Words and numbers that look the same in every app.

/// Such as "1.4 GB".
#[uniffi::export]
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut amount = bytes as f64;
    let mut unit = 0;
    while amount >= 1000.0 && unit < UNITS.len() - 1 {
        amount /= 1000.0;
        unit += 1;
    }
    if amount >= 100.0 || unit == 0 {
        format!("{amount:.0} {}", UNITS[unit])
    } else {
        format!("{amount:.1} {}", UNITS[unit])
    }
}

/// Such as "1:02:03".
#[uniffi::export]
pub fn format_clock(seconds: f64) -> String {
    let total = if seconds.is_finite() {
        seconds.max(0.0) as u64
    } else {
        0
    };
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FileKind {
    Folder,
    Image,
    Video,
    Audio,
    Text,
    Archive,
    Other,
}

#[uniffi::export]
pub fn file_kind(name: String, folder: bool) -> FileKind {
    if folder {
        return FileKind::Folder;
    }
    let end = name
        .rsplit_once('.')
        .map(|(_, end)| end.to_ascii_lowercase());
    match end.as_deref().unwrap_or("") {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "avif" | "bmp" | "heic" => FileKind::Image,
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "ts" | "wmv" | "mpg" | "mpeg" => {
            FileKind::Video
        }
        "mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wav" => FileKind::Audio,
        "txt" | "md" | "log" | "json" | "yaml" | "yml" | "toml" | "ini" | "conf" | "cfg"
        | "csv" | "srt" | "vtt" | "xml" | "html" | "css" | "js" | "py" | "rs" | "go" | "sh"
        | "ps1" | "c" | "h" | "cpp" | "java" | "sql" | "env" => FileKind::Text,
        "zip" | "tar" | "gz" | "tgz" | "xz" | "7z" | "rar" | "bz2" | "zst" | "dmg" | "iso" => {
            FileKind::Archive
        }
        _ => FileKind::Other,
    }
}

/// Such as "Mac" for "macos".
#[uniffi::export]
pub fn system_name(os: String) -> String {
    match os.as_str() {
        "macos" => "Mac".to_owned(),
        "windows" => "Windows".to_owned(),
        "linux" => "Linux".to_owned(),
        _ => os,
    }
}

/// How to draw a device: what someone chose, or what fits its system.
#[uniffi::export]
pub fn device_shape(icon: String, os: String) -> String {
    match (icon.is_empty(), os.as_str()) {
        (false, _) => icon,
        (true, "macos") => "laptop".to_owned(),
        (true, "windows") => "desktop".to_owned(),
        (true, _) => "server".to_owned(),
    }
}

/// The path of something in a folder.
#[uniffi::export]
pub fn join_path(folder: String, name: String) -> String {
    format!("{}/{name}", folder.trim_end_matches('/'))
}

/// The last part of a path.
#[uniffi::export]
pub fn name_of_path(path: String) -> String {
    match path.trim_end_matches('/').rsplit('/').next() {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => "/".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_sizes_and_times() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1_400_000_000), "1.4 GB");
        assert_eq!(format_size(250_000), "250 KB");
        assert_eq!(format_clock(59.9), "0:59");
        assert_eq!(format_clock(3723.0), "1:02:03");
        assert_eq!(format_clock(f64::NAN), "0:00");
    }

    #[test]
    fn knows_files_and_paths() {
        assert_eq!(file_kind("Holiday.MOV".into(), false), FileKind::Video);
        assert_eq!(file_kind("Holiday.mov".into(), true), FileKind::Folder);
        assert_eq!(file_kind("LICENSE".into(), false), FileKind::Other);
        assert_eq!(join_path("/".into(), "a".into()), "/a");
        assert_eq!(join_path("/home/".into(), "a".into()), "/home/a");
        assert_eq!(name_of_path("/home/maya/".into()), "maya");
        assert_eq!(name_of_path("/".into()), "/");
    }
}
