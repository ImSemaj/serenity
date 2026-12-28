//! What's in a file, in words.
use crate::tracks::{Track, TrackKind};
use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MediaFile {
    /// Such as "1080p, H.264, 3.8 GB".
    pub quality: String,
    pub tracks: Vec<Track>,
}

const VIDEO: &[(&str, &str)] = &[("h264", "H.264"), ("hevc", "HEVC"), ("av1", "AV1"), ("vp9", "VP9"), ("mpeg2video", "MPEG-2"), ("mpeg4", "MPEG-4"), ("vc1", "VC-1")];
const AUDIO: &[(&str, &str)] = &[("eac3", "Dolby Digital Plus"), ("ac3", "Dolby Digital"), ("truehd", "Dolby TrueHD"), ("dts", "DTS"), ("aac", "AAC"), ("flac", "FLAC"), ("opus", "Opus"), ("mp3", "MP3"), ("vorbis", "Vorbis")];
const SUBTITLES: &[(&str, &str)] = &[
    ("ass", "ASS"), ("ssa", "ASS"), ("subrip", "SRT"), ("srt", "SRT"), ("mov_text", "text"), ("webvtt", "VTT"), ("vtt", "VTT"),
    ("pgssub", "PGS"), ("hdmv_pgs_subtitle", "PGS"), ("dvdsub", "DVD"), ("dvd_subtitle", "DVD"),
];
/// Files name the same language in different ways, so every code maps to one name.
const LANGUAGES: &[(&[&str], &str)] = &[
    (&["eng", "en"], "English"), (&["fre", "fra", "fr"], "French"), (&["jpn", "ja"], "Japanese"), (&["kor", "ko"], "Korean"),
    (&["ger", "deu", "de"], "German"), (&["spa", "es"], "Spanish"), (&["ita", "it"], "Italian"), (&["por", "pt"], "Portuguese"),
    (&["chi", "zho", "zh"], "Chinese"), (&["rus", "ru"], "Russian"), (&["ara", "ar"], "Arabic"), (&["dut", "nld", "nl"], "Dutch"),
    (&["pol", "pl"], "Polish"), (&["swe", "sv"], "Swedish"), (&["nor", "nob", "no", "nb"], "Norwegian"), (&["dan", "da"], "Danish"),
    (&["fin", "fi"], "Finnish"), (&["tur", "tr"], "Turkish"), (&["heb", "he"], "Hebrew"), (&["hin", "hi"], "Hindi"),
    (&["tha", "th"], "Thai"), (&["vie", "vi"], "Vietnamese"), (&["ind", "id"], "Indonesian"), (&["may", "msa", "ms"], "Malay"),
    (&["cze", "ces", "cs"], "Czech"), (&["slo", "slk", "sk"], "Slovak"), (&["hun", "hu"], "Hungarian"), (&["rum", "ron", "ro"], "Romanian"),
    (&["gre", "ell", "el"], "Greek"), (&["ukr", "uk"], "Ukrainian"), (&["bul", "bg"], "Bulgarian"), (&["hrv", "hr"], "Croatian"),
    (&["cat", "ca"], "Catalan"), (&["fil", "tgl", "tl"], "Filipino"), (&["ice", "isl", "is"], "Icelandic"), (&["per", "fas", "fa"], "Persian"),
];

pub fn language_name(code: &str) -> String {
    if code.is_empty() {
        return "Unknown language".into();
    }
    let (base, region) = code.split_once('-').map_or((code, None), |(base, region)| (base, Some(region)));
    let name = LANGUAGES.iter().find(|(codes, _)| codes.contains(&base)).map_or_else(|| base.to_uppercase(), |(_, name)| name.to_string());
    region.map_or(name.clone(), |region| format!("{name} ({})", region.to_uppercase()))
}

fn named(names: &[(&str, &str)], codec: &str) -> String {
    let codec = codec.to_lowercase();
    names.iter().find(|(key, _)| *key == codec).map_or_else(|| codec.to_uppercase(), |(_, name)| name.to_string())
}

pub fn video_name(codec: &str) -> String {
    named(VIDEO, codec)
}
pub fn audio_name(codec: &str) -> String {
    named(AUDIO, codec)
}
pub fn subtitle_name(codec: &str) -> String {
    named(SUBTITLES, codec)
}

pub fn file_from(source: &Value) -> MediaFile {
    let none = Vec::new();
    let streams = source["MediaStreams"].as_array().unwrap_or(&none);
    let video = streams.iter().find(|stream| stream["Type"] == "Video");
    let quality = [
        video.map(resolution).filter(|text| !text.is_empty()),
        video.and_then(|video| video["Codec"].as_str()).map(|codec| named(VIDEO, codec)),
        source["Size"].as_u64().filter(|size| *size > 0).map(size),
    ];
    let mut tracks: Vec<Track> = streams.iter().filter_map(track_from).collect();
    // Tracks inside the file first, in the file's own order.
    tracks.sort_by_key(|track| (track.external, track.index));
    MediaFile { quality: quality.into_iter().flatten().collect::<Vec<_>>().join(", "), tracks }
}

fn track_from(stream: &Value) -> Option<Track> {
    let text = |key: &str| stream[key].as_str().unwrap_or_default();
    let flag = |key: &str| stream[key].as_bool().unwrap_or(false);
    let title = text("Title").trim().to_string();
    let words = words_of(&title);
    let has = |list: &[&str]| list.iter().any(|word| words.iter().any(|each| each == word));
    let code = text("Language").to_lowercase();
    let language = if ["und", "mul", "zxx", "mis"].contains(&code.as_str()) { String::new() } else { code };
    let language_text = language_name(&language);
    let base = Track { index: stream["Index"].as_i64()?, language, external: flag("IsExternal"), is_default: flag("IsDefault"), title: title.clone(), ..Track::default() };
    match text("Type") {
        "Audio" if !base.external => {
            let lower = title.to_lowercase();
            let extra = lower.contains("comment") || lower.contains("descri");
            let codec = if text("Profile").to_lowercase().contains("dts-hd ma") { "DTS-HD MA".into() } else { named(AUDIO, text("Codec")) };
            let channels = match stream["Channels"].as_i64() {
                Some(1) => Some("mono".to_string()),
                Some(2) => Some("stereo".into()),
                Some(6) => Some("5.1".into()),
                Some(8) => Some("7.1".into()),
                Some(count) if count > 0 => Some(format!("{count} channels")),
                _ => None,
            };
            let atmos = format!("{} {title}", text("Profile")).to_lowercase().contains("atmos").then(|| "Atmos".to_string());
            let sound = [Some(codec), channels, atmos].into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
            let label = [Some(language_text), extra.then_some(title), Some(sound)].into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
            Some(Track { kind: TrackKind::Audio, partial: extra, label, ..base })
        }
        "Subtitle" => {
            let forced = flag("IsForced");
            let partial = forced || has(&["sign", "signs", "song", "songs", "forced", "commentary"]);
            // Most titles just repeat the language or the format.
            let plain = words.iter().all(|word| language_text.to_lowercase().contains(word.as_str()) || ["ass", "srt", "subrip", "pgs", "subtitle", "subtitles", "full"].contains(&word.as_str()));
            let note = if !plain { title } else if forced { "forced".into() } else if flag("IsHearingImpaired") { "SDH".into() } else { String::new() };
            let codec = text("Codec").to_lowercase();
            let label = [format!("{language_text} subtitles"), note, named(SUBTITLES, &codec)].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
            Some(Track { kind: TrackKind::Subtitles, partial, styled: codec == "ass" || codec == "ssa", label, ..base })
        }
        _ => None,
    }
}

pub fn words_of(text: &str) -> Vec<String> {
    text.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(String::from).collect()
}

/// Wide films have fewer lines than their name suggests, so either side can decide.
fn resolution(stream: &Value) -> String {
    let (width, height) = (stream["Width"].as_i64().unwrap_or(0), stream["Height"].as_i64().unwrap_or(0));
    match (width, height) {
        _ if width >= 3200 || height >= 1800 => "4K".into(),
        _ if width >= 2400 || height >= 1300 => "1440p".into(),
        _ if width >= 1800 || height >= 1000 => "1080p".into(),
        _ if width >= 1200 || height >= 700 => "720p".into(),
        _ if height > 0 => format!("{height}p"),
        _ => String::new(),
    }
}

fn size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 { format!("{:.1} GB", bytes as f64 / 1e9) } else { format!("{} MB", (bytes as f64 / 1e6).round().max(1.0)) }
}
