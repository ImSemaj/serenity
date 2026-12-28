//! Every setting, its default and how saved ones are read back.
use crate::types::{Languages, Library};
use serde::{Deserialize, Serialize};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Library rows on the home screen, in order. Every other library starts hidden.
const ROWS: [&str; 4] = ["movies", "tv shows", "anime", "anime movies"];

/// Lower case and without accents, so "Séries Françaises" matches "Series Francaises".
pub fn plain(text: &str) -> String {
    text.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().trim().to_lowercase()
}

/// An unknown library keeps the file's own audio, with English subtitles.
pub fn languages_for(library: &str) -> Languages {
    match plain(library).as_str() {
        "anime" | "anime movies" | "japan movies" => Languages::new("jpn", "eng"),
        "korean movies" | "korean tv shows" => Languages::new("kor", "eng"),
        "film francais" | "series francaises" => Languages::new("fre", "fre"),
        "movies" | "tv shows" => Languages::new("eng", "off"),
        _ => Languages::new("", "eng"),
    }
}

fn syncs_anilist(library: &str) -> bool {
    ["anime", "anime movies"].contains(&plain(library).as_str())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sort {
    /// "name", "added", "year", "rating" or "runtime".
    pub by: String,
    pub descending: bool,
}

impl Default for Sort {
    fn default() -> Self {
        Self { by: "name".into(), descending: false }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LibrarySettings {
    pub id: String,
    pub name: String,
    /// Has its own row on the home screen.
    pub shown: bool,
    /// Feeds the media bar, Recently added and Can't decide?
    pub used: bool,
    pub languages: Languages,
    pub sort: Sort,
    /// Finishing something here updates AniList.
    pub anilist: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopRow {
    /// "watching", "recent" or "pick".
    pub id: String,
    pub shown: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub top_rows: Vec<TopRow>,
    pub libraries: Vec<LibrarySettings>,
    /// What the media bar shows: "recent", "unwatched" or "random".
    pub source: String,
    /// 0 keeps the media bar still.
    pub rotate_seconds: u32,
    /// "artwork", "dark" or "black".
    pub background: String,
    pub sort: Sort,
    /// "small", "medium" or "large".
    pub size: String,
    pub subtitle_size: String,
    pub use_mpv_config: bool,
    pub autoplay: bool,
    /// "skip", "button" or "play".
    pub intros: String,
    pub discord: bool,
    /// New versions install themselves.
    pub updates: bool,
    pub volume: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            top_rows: ["watching", "recent", "pick"].map(|id| TopRow { id: id.into(), shown: true }).to_vec(),
            libraries: Vec::new(),
            source: "recent".into(),
            rotate_seconds: 9,
            background: "artwork".into(),
            sort: Sort::default(),
            size: "medium".into(),
            subtitle_size: "medium".into(),
            use_mpv_config: true,
            autoplay: true,
            intros: "button".into(),
            discord: true,
            updates: true,
            volume: 100.0,
        }
    }
}

impl Settings {
    /// Multiplies the size from mpv, or from the person's mpv.conf, so large is the size mpv would draw anyway.
    pub fn subtitle_scale(&self) -> f64 {
        match self.subtitle_size.as_str() {
            "small" => 0.65,
            "large" => 1.0,
            _ => 0.8,
        }
    }

    /// Anything unknown becomes its default. New libraries are added, and removed ones dropped.
    pub fn tidy(mut self, libraries: Option<&[Library]>) -> Self {
        let usual = Settings::default();
        let fix = |value: &mut String, allowed: &[&str], usual: &str| {
            if !allowed.contains(&value.as_str()) {
                *value = usual.into();
            }
        };
        fix(&mut self.source, &["recent", "unwatched", "random"], &usual.source);
        fix(&mut self.background, &["artwork", "dark", "black"], &usual.background);
        fix(&mut self.size, &["small", "medium", "large"], &usual.size);
        fix(&mut self.subtitle_size, &["small", "medium", "large"], &usual.subtitle_size);
        fix(&mut self.intros, &["skip", "button", "play"], &usual.intros);
        self.volume = if self.volume.is_finite() { self.volume.clamp(0.0, 100.0) } else { 100.0 };
        let mut rows: Vec<TopRow> = Vec::new();
        for row in self.top_rows.into_iter().chain(usual.top_rows.iter().cloned()) {
            if usual.top_rows.iter().any(|each| each.id == row.id) && !rows.iter().any(|each| each.id == row.id) {
                rows.push(row);
            }
        }
        self.top_rows = rows;
        if let Some(libraries) = libraries {
            self.libraries = merge(self.libraries, libraries);
        }
        self
    }

    pub fn library(&self, library: Option<&Library>) -> LibrarySettings {
        let Some(library) = library else { return LibrarySettings { languages: languages_for(""), ..LibrarySettings::default() } };
        merge(self.libraries.clone(), std::slice::from_ref(library)).remove(0)
    }
}

fn merge(saved: Vec<LibrarySettings>, libraries: &[Library]) -> Vec<LibrarySettings> {
    let mut merged: Vec<(usize, LibrarySettings)> = libraries
        .iter()
        .map(|library| {
            // A library that was deleted and made again has a new ID but the same name.
            let before = saved.iter().position(|each| each.id == library.id).or_else(|| saved.iter().position(|each| plain(&each.name) == plain(&library.name)));
            match before {
                Some(at) => (at, LibrarySettings { id: library.id.clone(), name: library.name.clone(), ..saved[at].clone() }),
                None => {
                    let row = ROWS.iter().position(|name| *name == plain(&library.name));
                    let place = saved.len() + row.unwrap_or(ROWS.len());
                    let (languages, anilist) = (languages_for(&library.name), syncs_anilist(&library.name));
                    (place, LibrarySettings { id: library.id.clone(), name: library.name.clone(), shown: row.is_some(), used: true, languages, sort: Sort::default(), anilist })
                }
            }
        })
        .collect();
    merged.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| plain(&a.1.name).cmp(&plain(&b.1.name))));
    merged.into_iter().map(|(_, library)| library).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn libraries(names: &[&str]) -> Vec<Library> {
        names.iter().map(|name| Library { id: format!("id-{name}"), name: name.to_string() }).collect()
    }
    #[test]
    fn starts_with_the_usual_rows() {
        let settings = Settings::default().tidy(Some(&libraries(&["Korean Movies", "Anime", "Séries Françaises", "Movies"])));
        let rows: Vec<_> = settings.libraries.iter().map(|each| (each.name.as_str(), each.shown, each.languages.audio.as_str(), each.anilist)).collect();
        assert_eq!(rows, [("Movies", true, "eng", false), ("Anime", true, "jpn", true), ("Korean Movies", false, "kor", false), ("Séries Françaises", false, "fre", false)]);
    }
    #[test]
    fn keeps_choices_when_a_library_is_made_again() {
        let mut settings = Settings::default().tidy(Some(&libraries(&["Movies", "Anime"])));
        settings.libraries.reverse();
        settings.libraries[0].shown = false;
        let again = settings.tidy(Some(&[Library { id: "new".into(), name: "Anime".into() }, Library { id: "id-Movies".into(), name: "Movies".into() }]));
        assert_eq!(again.libraries.iter().map(|each| (each.id.as_str(), each.shown)).collect::<Vec<_>>(), [("new", false), ("id-Movies", true)]);
    }
    #[test]
    fn replaces_what_it_does_not_know() {
        let settings: Settings = serde_json::from_str(r#"{"background":"pink","topRows":[{"id":"pick","shown":false},{"id":"nope","shown":true}],"volume":900}"#).unwrap();
        let settings = settings.tidy(None);
        assert_eq!((settings.background.as_str(), settings.volume), ("artwork", 100.0));
        assert_eq!(settings.top_rows.iter().map(|row| (row.id.as_str(), row.shown)).collect::<Vec<_>>(), [("pick", false), ("watching", true), ("recent", true)]);
    }
}
