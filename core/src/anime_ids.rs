//! Works out which AniList entry an episode belongs to.
use crate::http::Http;
use crate::types::{Friendly, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

/// Community list of which AniList entry each TheTVDB or TMDB season is.
const LIST: &str = "https://raw.githubusercontent.com/Fribb/anime-lists/master/anime-list-full.json";
const FRESH: Duration = Duration::from_secs(7 * 86_400);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub anilist: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub tvdb: Option<i64>,
    /// A show's ID, not a movie's.
    pub tmdb: Option<i64>,
    pub movies: Vec<i64>,
    pub imdb: Vec<String>,
    pub season: HashMap<String, i64>,
    /// How many episodes of that season come before this entry.
    pub offset: HashMap<String, i64>,
}

/// Something finished, with every way to look it up.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watched {
    pub name: String,
    pub movie: bool,
    pub at: i64,
    pub anilist: Option<i64>,
    pub tvdb: Option<i64>,
    pub tmdb: Option<i64>,
    pub imdb: Option<String>,
    pub season: Option<i64>,
    /// Counted from the start of its season.
    pub episode: Option<i64>,
    /// Counted from the very first episode.
    pub absolute: Option<i64>,
}

/// The AniList entries this could be and the progress to give them, best first.
/// Anything unclear is left out, because a wrong update is worse than none.
pub fn candidates(list: &[Entry], watched: &Watched) -> Vec<(i64, i64)> {
    if watched.movie {
        if let Some(id) = watched.anilist {
            return vec![(id, 1)];
        }
        let mut ids: Vec<i64> = list
            .iter()
            .filter(|entry| watched.tmdb.is_some_and(|id| entry.movies.contains(&id)) || (entry.kind == "MOVIE" && watched.imdb.as_ref().is_some_and(|id| entry.imdb.contains(id))))
            .map(|entry| entry.anilist)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        return if ids.len() == 1 { vec![(ids[0], 1)] } else { Vec::new() };
    }
    let (Some(season @ 1..), Some(episode @ 1..)) = (watched.season, watched.episode) else { return Vec::new() }; // Specials are numbered differently everywhere.
    let mut found = Vec::new();
    for provider in ["tvdb", "tmdb"] {
        let own = if provider == "tvdb" { watched.tvdb } else { watched.tmdb };
        let id_of = |entry: &Entry| if provider == "tvdb" { entry.tvdb } else { entry.tmdb };
        let offset = |entry: &Entry| entry.offset.get(provider).copied().unwrap_or(0);
        let show: Vec<&Entry> = list.iter().filter(|entry| entry.kind != "MOVIE" && own.is_some() && id_of(entry) == own).collect();
        let in_season: Vec<&Entry> = show.iter().copied().filter(|entry| entry.season.get(provider) == Some(&season) && offset(entry) < episode).collect();
        if let Some(latest) = in_season.iter().map(|entry| offset(entry)).max() {
            if let Some(entry) = clearest(in_season.into_iter().filter(|entry| offset(entry) == latest).collect()) {
                found.push((entry.anilist, episode - latest));
            }
        } else if !show.iter().any(|entry| entry.season.get(provider).is_some_and(|season| *season > 0)) {
            // Long runners such as One Piece are a single AniList entry.
            if let (Some(entry), Some(absolute)) = (clearest(show), watched.absolute) {
                found.push((entry.anilist, absolute));
            }
        }
    }
    found.dedup();
    found
}

/// The one entry of the most likely kind, unless there are several.
fn clearest(entries: Vec<&Entry>) -> Option<&Entry> {
    for kind in ["TV", "ONA", "OVA", "SPECIAL"] {
        let of_kind: Vec<&Entry> = entries.iter().copied().filter(|entry| entry.kind == kind).collect();
        if let Some(first) = of_kind.first() {
            return of_kind.iter().all(|entry| entry.anilist == first.anilist).then_some(*first);
        }
    }
    None
}

/// Keeps a small copy of the list on disk, and fetches it again once a week.
pub struct AnimeIds {
    pub path: PathBuf,
    pub http: Http,
}

impl AnimeIds {
    pub fn load(&self) -> Result<Vec<Entry>> {
        let saved = || std::fs::read(&self.path).ok().and_then(|text| serde_json::from_slice::<Vec<Entry>>(&text).ok());
        let fresh = std::fs::metadata(&self.path).and_then(|about| about.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age < FRESH);
        if fresh && let Some(list) = saved() {
            return Ok(list);
        }
        let fetched = self.http.send("GET", LIST, &[], None, Duration::from_secs(60)).ok().filter(|reply| reply.ok()).and_then(|reply| reply.json());
        let Some(list) = fetched.as_ref().and_then(Value::as_array).map(|list| shrink(list)) else {
            // An older copy is nearly as good.
            return saved().ok_or_else(|| Friendly::new("The anime list couldn’t be loaded."));
        };
        if let Ok(text) = serde_json::to_vec(&list) {
            let new = self.path.with_extension("new");
            let _ = std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, &self.path));
        }
        Ok(list)
    }
}

fn shrink(list: &[Value]) -> Vec<Entry> {
    let numbers = |value: &Value| match value {
        Value::Array(all) => all.iter().filter_map(Value::as_i64).collect(),
        one => one.as_i64().into_iter().collect::<Vec<_>>(),
    };
    let texts = |value: &Value| match value {
        Value::Array(all) => all.iter().filter_map(|each| each.as_str().map(String::from)).collect(),
        one => one.as_str().map(String::from).into_iter().collect::<Vec<_>>(),
    };
    let map = |value: &Value| value.as_object().map(|map| map.iter().filter_map(|(key, value)| Some((key.clone(), value.as_i64()?))).collect()).unwrap_or_default();
    list.iter()
        .filter_map(|each| {
            let kind = each["type"].as_str().unwrap_or_default().to_string();
            let entry = Entry {
                anilist: each["anilist_id"].as_i64().filter(|id| *id > 0)?,
                tvdb: each["tvdb_id"].as_i64(),
                tmdb: numbers(&each["themoviedb_id"]["tv"]).first().copied(),
                movies: numbers(&each["themoviedb_id"]["movie"]),
                imdb: if kind == "MOVIE" { texts(&each["imdb_id"]) } else { Vec::new() },
                season: map(&each["season"]),
                offset: map(&each["episode_offset"]),
                kind,
            };
            (entry.tvdb.is_some() || each["themoviedb_id"].is_object() || !each["imdb_id"].is_null()).then_some(entry)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn list() -> Vec<Entry> {
        shrink(json!([
            { "type": "TV", "anilist_id": 154587, "tvdb_id": 424536, "season": { "tvdb": 1 } },
            { "type": "TV", "anilist_id": 182255, "tvdb_id": 424536, "season": { "tvdb": 2 } },
            { "type": "TV", "anilist_id": 1, "tvdb_id": 7, "season": { "tvdb": 1 } },
            { "type": "TV", "anilist_id": 2, "tvdb_id": 7, "season": { "tvdb": 1 }, "episode_offset": { "tvdb": 12 } },
            { "type": "TV", "anilist_id": 21, "tvdb_id": 81797 },
            { "type": "MOVIE", "anilist_id": 9, "themoviedb_id": { "movie": [500] }, "imdb_id": "tt5" },
            { "type": "MOVIE" }
        ]).as_array().unwrap())
    }
    fn episode(tvdb: i64, season: i64, episode: i64, absolute: i64) -> Watched {
        Watched { tvdb: Some(tvdb), season: Some(season), episode: Some(episode), absolute: Some(absolute), ..Watched::default() }
    }
    #[test]
    fn finds_the_entry() {
        assert_eq!(candidates(&list(), &episode(424536, 2, 3, 31)), [(182255, 3)]);
        assert_eq!(candidates(&list(), &episode(7, 1, 12, 12)), [(1, 12)]);
        assert_eq!(candidates(&list(), &episode(7, 1, 13, 13)), [(2, 1)]);
        assert_eq!(candidates(&list(), &episode(81797, 21, 5, 896)), [(21, 896)]);
        assert_eq!(candidates(&list(), &episode(7, 0, 1, 1)), []);
        assert_eq!(candidates(&list(), &Watched { movie: true, tmdb: Some(500), ..Watched::default() }), [(9, 1)]);
        assert_eq!(candidates(&list(), &Watched { movie: true, imdb: Some("tt5".into()), ..Watched::default() }), [(9, 1)]);
    }
}
