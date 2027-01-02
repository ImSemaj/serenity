use serde::{Deserialize, Serialize};

pub type Result<T> = std::result::Result<T, Friendly>;

/// An error whose message is written for the person using the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Friendly {
    pub message: String,
    pub code: Option<Code>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    SignedOut,
    Missing,
    Unreachable,
}

impl Code {
    pub fn name(self) -> &'static str {
        match self {
            Code::SignedOut => "signed-out",
            Code::Missing => "missing",
            Code::Unreachable => "unreachable",
        }
    }
}

impl Friendly {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), code: None }
    }
    pub fn coded(message: impl Into<String>, code: Code) -> Self {
        Self { message: message.into(), code: Some(code) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Kind {
    #[default]
    Movie,
    Series,
    Episode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Images {
    pub poster: Option<String>,
    pub backdrop: Option<String>,
    pub logo: Option<String>,
    /// A wide picture. For episodes, this is where custom title cards are.
    pub still: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Title {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    /// Show name for an episode, otherwise empty.
    pub show: String,
    pub show_id: Option<String>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub year: Option<i64>,
    pub runtime_ms: i64,
    pub resume_ms: i64,
    pub watched: bool,
    pub overview: String,
    /// When it was last played, or 0.
    pub last_played: i64,
    /// When it, or its newest episode, was added.
    pub added: i64,
    pub images: Images,
    /// Kept at the front of Continue watching.
    pub pinned: bool,
}

impl Title {
    /// The show for an episode, otherwise the title itself.
    pub fn group(&self) -> &str {
        self.show_id.as_deref().unwrap_or(&self.id)
    }

    pub fn text(&self) -> String {
        if self.kind != Kind::Episode {
            return self.year.map_or(self.name.clone(), |year| format!("{} ({year})", self.name));
        }
        let number = match (self.season, self.episode) {
            (Some(season), Some(episode)) => format!(" S{season} E{episode}"),
            _ => String::new(),
        };
        format!("{}{number}: {}", self.show, self.name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Languages {
    /// Three-letter code, or empty for the file's own.
    pub audio: String,
    /// Three-letter code, or "off".
    pub subtitles: String,
}

impl Languages {
    pub fn new(audio: &str, subtitles: &str) -> Self {
        Self { audio: audio.into(), subtitles: subtitles.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Library {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub role: String,
    pub photo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Credit {
    pub label: String,
    pub names: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub titles: Vec<Title>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    pub title: Title,
    pub episodes: Vec<Title>,
    /// What the main button plays: the movie, or the episode you're up to.
    pub next: Option<Title>,
    pub file: Option<crate::media_file::MediaFile>,
    pub library: Option<Library>,
    pub certificate: String,
    pub genres: Vec<String>,
    pub score: Option<f64>,
    pub critics: Option<f64>,
    pub cast: Vec<Person>,
    pub credits: Vec<Credit>,
}
