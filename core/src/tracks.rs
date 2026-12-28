//! Decides which audio and subtitles play.
use crate::types::Languages;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TrackKind {
    #[default]
    Audio,
    Subtitles,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Track {
    /// Jellyfin's number for it.
    pub index: i64,
    pub kind: TrackKind,
    /// Language code, or empty when the file doesn't say.
    pub language: String,
    pub label: String,
    /// The name its maker gave it, such as "Signs & Songs" or a group's name.
    pub title: String,
    /// A subtitle file stored next to the video.
    pub external: bool,
    pub is_default: bool,
    /// Subtitles with their own fonts, colors and places on screen (ASS).
    pub styled: bool,
    /// Commentary, or subtitles that only cover signs, songs or a few lines. Only picked when asked for.
    pub partial: bool,
}

/// Tracks chosen by hand on the details page. `subtitles: Some(-1)` means none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picks {
    pub audio: Option<i64>,
    pub subtitles: Option<i64>,
}

/// What a track was like, so the same one can be found in the next episode even when the numbers move.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Like {
    pub language: String,
    pub partial: bool,
    pub title: String,
    pub styled: bool,
}

impl Like {
    pub fn of(track: &Track) -> Self {
        Self { language: base(&track.language).into(), partial: track.partial, title: track.title.clone(), styled: track.styled }
    }

    fn score(&self, track: &Track) -> Option<i32> {
        if !speaks(track, &self.language) || track.partial != self.partial {
            return None;
        }
        Some(4 * i32::from(!self.title.is_empty() && self.title.eq_ignore_ascii_case(&track.title)) + 2 * i32::from(track.styled == self.styled) + i32::from(track.is_default))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wanted {
    Off,
    Track(Like),
}

/// What someone picked for a show. Anything missing follows the library's settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Remembered {
    pub audio: Option<Like>,
    pub subtitles: Option<Wanted>,
}

impl Remembered {
    pub fn is_empty(&self) -> bool {
        self.audio.is_none() && self.subtitles.is_none()
    }
}

const CODES: &[&[&str]] = &[&["eng", "en"], &["fre", "fra", "fr"], &["jpn", "ja"], &["kor", "ko"], &["ger", "deu", "de"], &["chi", "zho", "zh"], &["spa", "es"], &["ita", "it"]];

fn base(code: &str) -> &str {
    code.split('-').next().unwrap_or_default()
}

pub fn speaks(track: &Track, language: &str) -> bool {
    let (own, wanted) = (base(&track.language), base(language));
    own == wanted || CODES.iter().any(|codes| codes.contains(&own) && codes.contains(&wanted))
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chosen {
    pub audio: Option<Track>,
    /// None when they're off, or when the file has none that fit.
    pub subtitles: Option<Track>,
}

/// The tracks to play: picked by hand, then remembered for the show, then the library's settings.
pub fn choose(tracks: &[Track], languages: &Languages, remembered: Option<&Remembered>, picks: &Picks) -> Chosen {
    let audio: Vec<&Track> = tracks.iter().filter(|track| track.kind == TrackKind::Audio).collect();
    let subtitles: Vec<&Track> = tracks.iter().filter(|track| track.kind == TrackKind::Subtitles).collect();
    // Styled subtitles win over the file's default, because plain ones are often the default next to them.
    fn best<'a>(list: impl Iterator<Item = &'a Track>) -> Option<&'a Track> {
        list.min_by_key(|track| (track.partial, !track.styled, !track.is_default))
    }
    fn picked<'a>(list: &[&'a Track], index: Option<i64>) -> Option<&'a Track> {
        list.iter().copied().find(|track| Some(track.index) == index)
    }
    fn liked<'a>(list: &[&'a Track], like: &Like) -> Option<&'a Track> {
        let mut found: Option<(i32, &Track)> = None;
        for track in list {
            if let Some(score) = like.score(track)
                && found.is_none_or(|(before, _)| score > before)
            {
                found = Some((score, track));
            }
        }
        found.map(|(_, track)| track)
    }
    let matching = |list: &[&'_ Track], language: &str| -> Option<Track> {
        if language.is_empty() { None } else { best(list.iter().copied().filter(|track| speaks(track, language))).cloned() }
    };
    let remembered_audio = remembered.and_then(|remembered| remembered.audio.as_ref()).and_then(|like| liked(&audio, like));
    let audio = picked(&audio, picks.audio).or(remembered_audio).cloned().or_else(|| matching(&audio, &languages.audio)).or_else(|| best(audio.iter().copied()).cloned());

    let usual = || {
        if languages.subtitles == "off" {
            return None;
        }
        // A default track with no language is probably the one the file's maker meant.
        matching(&subtitles, &languages.subtitles).or_else(|| best(subtitles.iter().copied().filter(|track| track.language.is_empty() && track.is_default)).cloned())
    };
    let subtitles = match (picks.subtitles, remembered.and_then(|remembered| remembered.subtitles.as_ref())) {
        (Some(-1), _) => None,
        (Some(index), _) if picked(&subtitles, Some(index)).is_some() => picked(&subtitles, Some(index)).cloned(),
        (_, Some(Wanted::Off)) => None,
        // An episode without that track plays the usual one. What's remembered stays for the next episode.
        (_, Some(Wanted::Track(like))) => liked(&subtitles, like).cloned().or_else(usual),
        _ => usual(),
    };
    Chosen { audio, subtitles }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media_file::file_from;
    use serde_json::{Value, json};

    fn stream(kind: &str, index: i64, language: &str, more: Value) -> Value {
        let mut stream = json!({ "Type": kind, "Index": index, "Language": language, "Codec": if kind == "Audio" { "eac3" } else { "ass" }, "Channels": 6 });
        stream.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        stream
    }
    fn audio(index: i64, language: &str, more: Value) -> Value {
        stream("Audio", index, language, more)
    }
    fn sub(index: i64, language: &str, more: Value) -> Value {
        stream("Subtitle", index, language, more)
    }
    fn read(streams: Vec<Value>) -> Vec<Track> {
        file_from(&json!({ "Id": "s", "MediaStreams": streams })).tracks
    }
    fn chosen(tracks: &[Track], languages: (&str, &str), remembered: Option<&Remembered>, picks: Picks) -> (Option<i64>, Option<i64>) {
        let chosen = choose(tracks, &Languages::new(languages.0, languages.1), remembered, &picks);
        (chosen.audio.map(|t| t.index), chosen.subtitles.map(|t| t.index))
    }
    fn usual(streams: Vec<Value>, audio: &str, subtitles: &str) -> (Option<i64>, Option<i64>) {
        chosen(&read(streams), (audio, subtitles), None, Picks::default())
    }

    #[test]
    fn prefers_full_subtitles_over_signs_even_when_those_are_the_default() {
        let file = vec![audio(1, "eng", json!({"IsDefault": true})), audio(2, "jpn", json!({})), sub(3, "eng", json!({"Title": "Signs & Songs", "IsDefault": true})), sub(4, "eng", json!({"Title": "Dialogue"}))];
        assert_eq!(usual(file, "jpn", "eng"), (Some(2), Some(4)));
    }
    #[test]
    fn prefers_styled_subtitles() {
        let plain = || sub(2, "eng", json!({"Codec": "subrip", "IsDefault": true}));
        assert_eq!(usual(vec![audio(1, "jpn", json!({})), plain(), sub(3, "eng", json!({"IsExternal": true}))], "jpn", "eng"), (Some(1), Some(3)));
        assert_eq!(usual(vec![audio(1, "jpn", json!({})), plain(), sub(3, "eng", json!({"Title": "Signs & Songs"}))], "jpn", "eng"), (Some(1), Some(2)));
        assert_eq!(usual(vec![audio(1, "jpn", json!({})), sub(2, "eng", json!({"IsExternal": true})), sub(3, "eng", json!({}))], "jpn", "eng"), (Some(1), Some(3)));
    }
    #[test]
    fn handles_the_odd_cases() {
        assert_eq!(usual(vec![audio(1, "jpn", json!({})), sub(2, "eng", json!({"IsForced": true}))], "jpn", "eng"), (Some(1), Some(2)));
        assert_eq!(usual(vec![audio(1, "eng", json!({"Title": "Commentary with the director"})), audio(2, "eng", json!({}))], "eng", "off"), (Some(2), None));
        assert_eq!(usual(vec![audio(1, "fra", json!({})), sub(2, "fr-CA", json!({}))], "fre", "fre"), (Some(1), Some(2)));
        assert_eq!(usual(vec![audio(1, "fre", json!({})), sub(2, "eng", json!({}))], "fre", "fre"), (Some(1), None));
        assert_eq!(usual(vec![audio(1, "spa", json!({})), audio(2, "ita", json!({"IsDefault": true})), sub(3, "und", json!({"IsDefault": true}))], "eng", "eng"), (Some(2), Some(3)));
    }
    #[test]
    fn lets_a_choice_by_hand_win() {
        let tracks = read(vec![audio(1, "eng", json!({})), audio(2, "jpn", json!({})), sub(3, "eng", json!({}))]);
        assert_eq!(chosen(&tracks, ("jpn", "eng"), None, Picks { audio: Some(1), subtitles: Some(-1) }), (Some(1), None));
        assert_eq!(chosen(&tracks, ("jpn", "off"), None, Picks { audio: None, subtitles: Some(3) }), (Some(2), Some(3)));
        assert_eq!(chosen(&tracks, ("jpn", "eng"), None, Picks { audio: Some(99), subtitles: None }), (Some(2), Some(3)));
    }
    #[test]
    fn remembers_signs_and_songs_with_a_dub_when_the_numbers_move() {
        let first = read(vec![audio(1, "eng", json!({})), audio(2, "jpn", json!({})), sub(3, "eng", json!({"Title": "Full"})), sub(4, "eng", json!({"Title": "Signs & Songs"}))]);
        let kept = Remembered { audio: Some(Like::of(&first[0])), subtitles: Some(Wanted::Track(Like::of(&first[3]))) };
        let moved = read(vec![audio(1, "jpn", json!({})), audio(2, "eng", json!({})), sub(3, "fre", json!({})), sub(4, "eng", json!({"Title": "Signs & Songs"})), sub(5, "eng", json!({"Title": "Full"}))]);
        assert_eq!(chosen(&moved, ("jpn", "eng"), Some(&kept), Picks::default()), (Some(2), Some(4)));
        // An episode without it plays the usual one.
        let without = read(vec![audio(1, "eng", json!({})), sub(2, "eng", json!({"Title": "Full"}))]);
        assert_eq!(chosen(&without, ("jpn", "eng"), Some(&kept), Picks::default()), (Some(1), Some(2)));
        let off = Remembered { audio: None, subtitles: Some(Wanted::Off) };
        assert_eq!(chosen(&moved, ("jpn", "eng"), Some(&off), Picks::default()), (Some(1), None));
    }
    #[test]
    fn tells_two_translations_apart() {
        let file = |a: &str, b: &str| read(vec![audio(1, "jpn", json!({})), sub(2, "eng", json!({"Title": a})), sub(3, "eng", json!({"Title": b}))]);
        let kept = Remembered { audio: None, subtitles: Some(Wanted::Track(Like::of(&file("Group A", "Group B")[2]))) };
        assert_eq!(chosen(&file("Group B", "Group A"), ("jpn", "eng"), Some(&kept), Picks::default()).1, Some(2));
    }
    #[test]
    fn describes_tracks_in_words() {
        let labels: Vec<_> = read(vec![
            audio(1, "jpn", json!({"Codec": "truehd", "Channels": 8, "Profile": "Dolby TrueHD + Dolby Atmos"})), audio(2, "fre", json!({"Codec": "dts", "Profile": "DTS-HD MA"})), audio(3, "eng", json!({"Title": "Surround 5.1"})),
            sub(4, "eng", json!({"Title": "English"})), sub(5, "eng", json!({"Title": "Signs & Songs"})), sub(6, "fre", json!({"Codec": "PGSSUB", "IsForced": true})),
            sub(7, "eng", json!({"Codec": "subrip", "IsHearingImpaired": true, "IsExternal": true})), sub(8, "", json!({})),
        ]).into_iter().map(|t| t.label).collect();
        assert_eq!(labels, ["Japanese, Dolby TrueHD 7.1 Atmos", "French, DTS-HD MA 5.1", "English, Dolby Digital Plus 5.1", "English subtitles, ASS", "English subtitles, Signs & Songs, ASS", "French subtitles, forced, PGS", "Unknown language subtitles, ASS", "English subtitles, SDH, SRT"]);
    }
}
