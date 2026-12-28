//! What the home screen shows. Each part loads by itself, so a slow library never holds up Continue watching.
use crate::jellyfin::{Jellyfin, day_text};
use crate::now_ms;
use crate::settings::LibrarySettings;
use crate::types::{Code, Kind, Result, Title};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher, RandomState};

/// Choices about Continue watching, for one person on one server. Jellyfin never hears about these.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    /// When each was hidden, by show or movie. Playing it again brings it back.
    pub hidden: HashMap<String, Hidden>,
    pub pinned: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hidden {
    pub at: i64,
    pub name: String,
}

/// One row failing shouldn't empty the whole screen, but being signed out should be noticed.
fn optional(titles: Result<Vec<Title>>) -> Result<Vec<Title>> {
    titles.or_else(|error| if error.code == Some(Code::SignedOut) { Err(error) } else { Ok(Vec::new()) })
}

/// What's half watched and the next episode of shows in progress, by when you last watched. One card per show.
pub fn continue_watching(jellyfin: &Jellyfin) -> Result<Vec<Title>> {
    let since = day_text(now_ms() - 365 * 86_400_000);
    let (resume, next, watched) = std::thread::scope(|scope| {
        let next = scope.spawn(|| jellyfin.next_up(&since));
        // Jellyfin doesn't say when a next episode's show was last watched, so its latest watched episode has to.
        let watched = scope.spawn(|| jellyfin.watched_episodes());
        (jellyfin.resumable(), next.join(), watched.join())
    });
    let (resume, next, watched) = (resume?, optional(next.unwrap_or(Ok(Vec::new())))?, optional(watched.unwrap_or(Ok(Vec::new())))?);
    let oldest = watched.last().map_or(0, |title| title.last_played);
    let dated = next.into_iter().map(|title| {
        let last_played = watched.iter().find(|episode| episode.show_id == title.show_id).map_or(oldest, |episode| episode.last_played);
        Title { last_played, ..title }
    });
    let mut all: Vec<Title> = resume.into_iter().chain(dated).collect();
    all.sort_by_key(|title| std::cmp::Reverse(title.last_played));
    let mut seen = HashSet::new();
    all.retain(|title| seen.insert(title.group().to_string()));
    Ok(all)
}

/// Applied after everything is combined, so a hidden show can't come back through another list.
pub fn arrange(titles: &[Title], shelf: &Shelf) -> Vec<Title> {
    let visible = |title: &&Title| shelf.hidden.get(title.group()).is_none_or(|hidden| title.last_played > hidden.at);
    let mut shown: Vec<Title> = titles.iter().filter(visible).map(|title| Title { pinned: shelf.pinned.iter().any(|id| id == title.group()), ..title.clone() }).collect();
    shown.sort_by_key(|title| shelf.pinned.iter().position(|id| id == title.group()).unwrap_or(usize::MAX));
    shown
}

pub fn shuffle<T>(list: &mut [T]) {
    let mut random = RandomState::new().build_hasher();
    for at in (1..list.len()).rev() {
        random.write_usize(at);
        list.swap(at, (random.finish() % (at as u64 + 1)) as usize);
    }
}

/// One request covers every library, unless some are left out.
fn pool(jellyfin: &Jellyfin, libraries: &[LibrarySettings], query: &str) -> Result<Vec<Title>> {
    if libraries.iter().all(|library| library.used) {
        return jellyfin.pool(None, query);
    }
    let mut all = Vec::new();
    for library in libraries.iter().filter(|library| library.used) {
        all.extend(optional(jellyfin.pool(Some(&library.id), query))?);
    }
    Ok(all)
}

/// The media bar, when it isn't just the newest titles.
pub fn featured(jellyfin: &Jellyfin, libraries: &[LibrarySettings], source: &str) -> Result<Vec<Title>> {
    let mut titles = if source == "random" {
        let mut titles = pool(jellyfin, libraries, "sortBy=Random&limit=40")?;
        shuffle(&mut titles);
        titles
    } else {
        let mut titles = pool(jellyfin, libraries, "sortBy=DateCreated&sortOrder=Descending&isPlayed=false&limit=40")?;
        titles.sort_by_key(|title| std::cmp::Reverse(title.added));
        titles
    };
    titles.retain(|title| title.images.backdrop.is_some());
    titles.truncate(15);
    Ok(titles)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub title: Title,
    /// What's left to watch. 0 when it isn't known, or for a whole show.
    pub left_ms: i64,
    /// "started", "next", "new" or "again".
    pub why: &'static str,
}

/// How long ago "a while" is.
const A_WHILE: i64 = 183 * 86_400_000;

/// Where suggestions come from.
#[derive(Debug, Clone, PartialEq, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Among {
    #[default]
    Anything,
    /// Finished, but not lately.
    Again,
    Collection(String),
}

/// Something to watch, in the time there is. 0 minutes means there's no hurry.
pub fn suggest(jellyfin: &Jellyfin, libraries: &[LibrarySettings], minutes: i64, among: &Among) -> Result<Vec<Suggestion>> {
    let titles = match among {
        Among::Anything => return anything(jellyfin, libraries, minutes),
        Among::Again => {
            let since = now_ms() - A_WHILE;
            let mut titles = pool(jellyfin, libraries, "sortBy=Random&isPlayed=true&limit=300")?;
            titles.retain(|title| title.last_played < since);
            // Jellyfin doesn't say when a whole show was last watched, so its episodes have to.
            if titles.iter().any(|title| title.kind == Kind::Series) {
                let recent = jellyfin.shows_watched_since(since)?;
                titles.retain(|title| !recent.contains(&title.id));
            }
            titles
        }
        Among::Collection(id) => {
            let mut titles = jellyfin.in_collection(id)?;
            // What you haven't seen, unless you've seen all of it.
            if titles.iter().any(|title| !title.watched) {
                titles.retain(|title| !title.watched);
            }
            titles
        }
    };
    let mut fitting: Vec<Suggestion> = titles
        .into_iter()
        .filter(|title| title.images.backdrop.is_some())
        .map(|title| Suggestion {
            // How long a whole show takes doesn't say much.
            left_ms: if title.kind == Kind::Movie { title.runtime_ms - title.resume_ms } else { 0 },
            why: if title.resume_ms > 0 { "started" } else if title.watched { "again" } else { "new" },
            title,
        })
        .filter(|each| minutes == 0 || each.left_ms > 0 && each.left_ms <= minutes * 60_000)
        .collect();
    shuffle(&mut fitting);
    fitting.truncate(12);
    Ok(fitting)
}

fn anything(jellyfin: &Jellyfin, libraries: &[LibrarySettings], minutes: i64) -> Result<Vec<Suggestion>> {
    let budget = minutes * 60_000;
    if budget == 0 {
        let mut titles = pool(jellyfin, libraries, "sortBy=Random&isPlayed=false&limit=12")?;
        titles.retain(|title| title.images.backdrop.is_some());
        shuffle(&mut titles);
        return Ok(titles.into_iter().take(12).map(|title| Suggestion { left_ms: if title.kind == Kind::Movie { title.runtime_ms } else { 0 }, title, why: "new" }).collect());
    }
    let everything = libraries.iter().all(|library| library.used);
    let allowed = |title: &Title| everything || jellyfin.library_of(title).ok().flatten().is_some_and(|library| libraries.iter().any(|each| each.used && each.id == library.id));
    let mut started: Vec<Suggestion> = continue_watching(jellyfin)
        .unwrap_or_default()
        .into_iter()
        .map(|title| Suggestion { left_ms: title.runtime_ms - title.resume_ms, why: if title.resume_ms > 0 { "started" } else { "next" }, title })
        .filter(|each| each.left_ms > 0 && each.left_ms <= budget && each.title.images.backdrop.is_some())
        .take(12)
        .filter(|each| allowed(&each.title))
        .collect();
    shuffle(&mut started);
    started.truncate(5);
    let mut films: Vec<Suggestion> = pool(jellyfin, libraries, "sortBy=Random&isPlayed=false&limit=300")?
        .into_iter()
        .filter(|title| title.kind == Kind::Movie && title.runtime_ms > 0 && title.runtime_ms <= budget && title.resume_ms == 0 && title.images.backdrop.is_some())
        .map(|title| Suggestion { left_ms: title.runtime_ms, title, why: "new" })
        .collect();
    shuffle(&mut films);
    films.truncate(12 - started.len());
    started.extend(films);
    shuffle(&mut started);
    Ok(started)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn card(id: &str, show: Option<&str>, last_played: i64) -> Title {
        Title { id: id.into(), show_id: show.map(String::from), last_played, ..Title::default() }
    }
    #[test]
    fn hides_until_played_again_and_keeps_pins_first() {
        let titles = [card("e5", Some("show"), 50), card("film", None, 40), card("old", None, 10)];
        let mut shelf = Shelf { pinned: vec!["old".into()], ..Shelf::default() };
        shelf.hidden.insert("show".into(), Hidden { at: 60, name: "Show".into() });
        let ids = |titles: &[Title], shelf: &Shelf| arrange(titles, shelf).into_iter().map(|title| title.id).collect::<Vec<_>>();
        assert_eq!(ids(&titles, &shelf), ["old", "film"]);
        // The next episode of a hidden show stays hidden too, until something of it is played.
        assert_eq!(ids(&[card("e6", Some("show"), 50)], &shelf), Vec::<String>::new());
        assert_eq!(ids(&[card("e6", Some("show"), 70)], &shelf), ["e6"]);
    }
}
