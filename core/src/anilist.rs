//! Updates the person's AniList when they finish something. A completion is on disk before anything needs the network.
use crate::anime_ids::{Entry, Watched, candidates};
use crate::files::Kept;
use crate::follow::count_episodes;
use crate::http::Http;
use crate::jellyfin::{Jellyfin, civil};
use crate::playback::JellyfinId;
use crate::types::{Code, Friendly, Kind, Library, Result, Title};
use crate::vault::Vault;
use crate::{lock, now_ms};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Serenity's AniList client. It isn't a secret: AniList puts it in the address of the approval page.
pub const APPROVE_URL: &str = "https://anilist.co/api/v2/oauth/authorize?client_id=61266&response_type=token";
const KEEP: i64 = 30 * 86_400_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pending {
    pub server: String,
    pub user_id: String,
    /// The AniList account that was connected when it was finished. No other account ever gets it.
    pub account: String,
    pub title: Title,
    pub at: i64,
    /// Filled in once Jellyfin has said what it is.
    pub watched: Option<Watched>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub name: Option<String>,
    /// AniList ended the sign-in. Things finished meanwhile still wait for this account.
    pub expired: bool,
    /// The password store never got the code, so it has to be connected again after a restart.
    pub unstored: bool,
    pub pending: Vec<Pending>,
    /// The last thing that reached the list, for the settings page.
    pub last: Option<String>,
}

/// How a request to AniList went.
#[derive(Debug, PartialEq)]
pub enum Trouble {
    /// AniList said no in a way that trying again won't fix.
    Refused,
    /// Worth another try later.
    Later,
}

pub trait Ask: Send + Sync {
    fn ask(&self, token: &str, query: &str, variables: Value) -> std::result::Result<Value, Trouble>;
}

impl Ask for Http {
    fn ask(&self, token: &str, query: &str, variables: Value) -> std::result::Result<Value, Trouble> {
        let body = json!({ "query": query, "variables": variables }).to_string().into_bytes();
        let headers = [("Authorization", &*format!("Bearer {token}")), ("Accept", "application/json")];
        let reply = self.send("POST", "https://graphql.anilist.co", &headers, Some(body), Duration::from_secs(20)).map_err(|_| Trouble::Later)?;
        let answer = reply.json().unwrap_or_default();
        let refused = answer["errors"].as_array().is_some_and(|errors| {
            errors.iter().any(|error| {
                let message = error["message"].as_str().unwrap_or_default().to_lowercase();
                message.contains("invalid token") || message.contains("unauthorized")
            })
        });
        match reply.status {
            401 => Err(Trouble::Refused),
            _ if refused => Err(Trouble::Refused),
            404 => Ok(json!({ "Media": null })), // A removed entry.
            _ if reply.ok() && answer["data"].is_object() => Ok(answer["data"].clone()),
            _ => Err(Trouble::Later),
        }
    }
}

/// Only as many episodes as exist, so a bad match is caught before it reaches the list.
pub fn fits(media: &Value, progress: i64) -> bool {
    media["episodes"].as_i64().is_none_or(|episodes| progress <= episodes) && media["nextAiringEpisode"]["episode"].as_i64().is_none_or(|next| progress < next)
}

/// What to change on the list, or None when it's already right. Progress never goes down.
pub fn change_for(media: &Value, progress: i64, at: i64) -> Option<Value> {
    let entry = &media["mediaListEntry"];
    let status = entry["status"].as_str();
    let done = media["episodes"].as_i64().is_some_and(|episodes| progress >= episodes);
    let repeating = status == Some("REPEATING");
    let before = entry["progress"].as_i64().unwrap_or(0);
    if status == Some("COMPLETED") {
        return None; // Watching a finished show again doesn't restart it.
    }
    if !entry.is_null() && before >= progress && !done && (status == Some("CURRENT") || repeating) {
        return None;
    }
    let (year, month, day) = civil(at);
    let today = json!({ "year": year, "month": month, "day": day });
    let mut change = json!({ "mediaId": media["id"], "progress": progress.max(before), "status": if done { "COMPLETED" } else if repeating { "REPEATING" } else { "CURRENT" } });
    if progress == 1 && !entry["startedAt"]["year"].is_i64() {
        change["startedAt"] = today.clone();
    }
    if done && !entry["completedAt"]["year"].is_i64() {
        change["completedAt"] = today;
    }
    if done && repeating {
        change["repeat"] = json!(entry["repeat"].as_i64().unwrap_or(0) + 1);
    }
    Some(change)
}

type OptedIn = Arc<dyn Fn(&Library) -> bool + Send + Sync>;
type LoadIds = Arc<dyn Fn() -> Result<Vec<Entry>> + Send + Sync>;

pub struct AniList {
    state: Mutex<Kept<State>>,
    vault: Arc<Vault>,
    ask: Arc<dyn Ask>,
    ids: LoadIds,
    tell: Arc<dyn Fn(String) + Send + Sync>,
    syncing: Mutex<()>,
}

impl AniList {
    pub fn open(path: PathBuf, vault: Arc<Vault>, ask: Arc<dyn Ask>, ids: LoadIds, tell: Arc<dyn Fn(String) + Send + Sync>) -> (Self, Option<String>) {
        let (mut kept, message) = Kept::<State>::open(path);
        match vault.adopt("anilist") {
            Some(stored) => {
                kept.data.unstored = !stored;
                let _ = kept.save();
            }
            // Whatever the store has is older than the code that never got there.
            None if kept.data.unstored && !kept.data.expired => {
                kept.data.expired = true;
                let _ = kept.save();
            }
            None => {}
        }
        (Self { state: Mutex::new(kept), vault, ask, ids, tell, syncing: Mutex::new(()) }, message)
    }

    fn change(&self, change: impl FnOnce(&mut State)) {
        let mut kept = lock(&self.state);
        change(&mut kept.data);
        let _ = kept.save();
    }

    pub fn status(&self) -> Value {
        let kept = lock(&self.state);
        let State { name, expired, pending, last, .. } = &kept.data;
        json!({ "name": name.as_ref().filter(|_| !expired), "expired": expired, "last": last, "waiting": pending.iter().filter(|each| Some(&each.account) == name.as_ref()).count() })
    }

    /// Checks the code from AniList's page, then keeps it.
    pub fn connect(&self, code: &str) -> Result<String> {
        let token = code.trim();
        if token.is_empty() {
            return Err(Friendly::new("Paste the code from AniList first."));
        }
        let wrong = || Friendly::new("AniList didn’t accept that code. Copy all of it and try again.");
        let answer = self.ask.ask(token, "query { Viewer { name } }", json!({})).map_err(|trouble| if trouble == Trouble::Refused { wrong() } else { Friendly::new("Can’t reach AniList. Try again in a minute.") })?;
        let name = answer["Viewer"]["name"].as_str().ok_or_else(wrong)?.to_string();
        let stored = self.vault.set("anilist", token);
        if !stored {
            (self.tell)("AniList needs connecting again next time you open Serenity. Its code is only saved in KWallet or GNOME Keyring, and neither one answered.".into());
        }
        self.change(|state| {
            state.name = Some(name.clone());
            state.expired = false;
            state.unstored = !stored;
        });
        Ok(name)
    }

    pub fn disconnect(&self) {
        self.vault.forget("anilist");
        self.change(|state| *state = State::default());
    }

    /// Written down before anything is looked up, so finishing something offline still counts.
    pub fn finished(&self, title: &Title, who: &JellyfinId) {
        self.change(|state| {
            let Some(account) = state.name.clone() else { return };
            let entry = Pending { server: who.server.clone(), user_id: who.user_id.clone(), account, title: title.clone(), at: now_ms(), watched: None };
            if !state.pending.iter().any(|each| each.title.id == entry.title.id && each.account == entry.account && each.server == entry.server) {
                state.pending.push(entry);
            }
        });
    }

    /// Sends everything that can go now, oldest first.
    pub fn sync(&self, jellyfin: Option<&Jellyfin>, opted_in: &OptedIn) {
        let Ok(_turn) = self.syncing.try_lock() else { return };
        let (account, waiting) = {
            let kept = lock(&self.state);
            let Some(account) = kept.data.name.clone().filter(|_| !kept.data.expired) else { return };
            let waiting: Vec<Pending> = kept.data.pending.iter().filter(|each| each.account == account).cloned().collect();
            (account, waiting)
        };
        if waiting.is_empty() {
            return;
        }
        let Some(token) = self.vault.get("anilist") else { return };
        for entry in waiting {
            // Someone may have connected another account in the meantime.
            if lock(&self.state).data.name.as_ref() != Some(&account) {
                return;
            }
            let outcome = self.look_up(&entry, jellyfin, opted_in).and_then(|watched| match watched {
                Some(watched) => self.send(&token, &watched).map(|sent| sent.then_some(watched.name)),
                None => Ok(None),
            });
            match outcome {
                Ok(last) => self.change(|state| {
                    state.pending.retain(|each| !same(each, &entry));
                    if last.is_some() {
                        state.last = last;
                    }
                }),
                Err(Trouble::Refused) => {
                    self.change(|state| state.expired = true);
                    (self.tell)("AniList signed you out. Connect it again in Settings, under Accounts.".into());
                    return;
                }
                Err(Trouble::Later) if now_ms() - entry.at > KEEP => self.change(|state| state.pending.retain(|each| !same(each, &entry))),
                // Something else in the list may still work, such as one that's already been looked up.
                Err(Trouble::Later) => {}
            }
        }
    }

    /// None when it shouldn't be sent at all.
    fn look_up(&self, entry: &Pending, jellyfin: Option<&Jellyfin>, opted_in: &OptedIn) -> std::result::Result<Option<Watched>, Trouble> {
        if let Some(watched) = &entry.watched {
            return Ok(Some(watched.clone()));
        }
        // Only the server and person it was watched with can say what it is.
        let jellyfin = jellyfin.filter(|jellyfin| jellyfin.session.server == entry.server && jellyfin.session.user_id == entry.user_id).ok_or(Trouble::Later)?;
        let found = || -> Result<Option<Watched>> {
            match jellyfin.library_of(&entry.title)? {
                Some(library) if opted_in(&library) => describe(jellyfin, &entry.title, entry.at).map(Some),
                _ => Ok(None),
            }
        };
        let watched = match found() {
            Ok(watched) => watched,
            Err(error) if error.code == Some(Code::Missing) => None,
            Err(_) => return Err(Trouble::Later),
        };
        if watched.is_some() {
            self.change(|state| state.pending.iter_mut().filter(|each| same(each, entry)).for_each(|each| each.watched = watched.clone()));
        }
        Ok(watched)
    }

    /// Whether the list now has it.
    fn send(&self, token: &str, watched: &Watched) -> std::result::Result<bool, Trouble> {
        let list = (self.ids)().map_err(|_| Trouble::Later)?;
        for (id, progress) in candidates(&list, watched) {
            let query = "query ($id: Int) { Media(id: $id, type: ANIME) { id episodes nextAiringEpisode { episode } mediaListEntry { status progress repeat startedAt { year } completedAt { year } } } }";
            let answer = self.ask.ask(token, query, json!({ "id": id }))?;
            let media = &answer["Media"];
            if media.is_null() || !fits(media, progress) {
                continue;
            }
            if let Some(change) = change_for(media, progress, watched.at) {
                let mutation = "mutation ($mediaId: Int, $progress: Int, $status: MediaListStatus, $repeat: Int, $startedAt: FuzzyDateInput, $completedAt: FuzzyDateInput) { SaveMediaListEntry(mediaId: $mediaId, progress: $progress, status: $status, repeat: $repeat, startedAt: $startedAt, completedAt: $completedAt) { id } }";
                self.ask.ask(token, mutation, change)?;
            }
            return Ok(true);
        }
        (self.tell)(format!("Couldn’t match {} on AniList, so your list wasn’t changed.", watched.name));
        Ok(false)
    }
}

fn same(a: &Pending, b: &Pending) -> bool {
    a.at == b.at && a.title.id == b.title.id && a.account == b.account
}

/// Everything needed to find a title on AniList.
fn describe(jellyfin: &Jellyfin, title: &Title, at: i64) -> Result<Watched> {
    let ids = jellyfin.provider_ids(title.group())?;
    let number = |name: &str| ids.get(name).and_then(Value::as_str).and_then(|id| id.parse().ok()).filter(|id: &i64| *id > 0);
    let is_episode = title.kind == Kind::Episode;
    let (episode, absolute) = match &title.show_id {
        Some(show) if is_episode => count_episodes(&jellyfin.episodes(show)?, title),
        _ => (None, None),
    };
    let name = if is_episode {
        format!("{}{} E{}", title.show, title.season.filter(|season| *season > 0).map(|season| format!(" S{season}")).unwrap_or_default(), title.episode.unwrap_or(0))
    } else {
        title.name.clone()
    };
    Ok(Watched {
        name, movie: !is_episode, at, anilist: number("anilist"), tvdb: number("tvdb"), tmdb: number("tmdb"),
        imdb: ids.get("imdb").and_then(Value::as_str).map(String::from), season: title.season, episode, absolute,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn starts_continues_and_completes_but_never_goes_back() {
        let at = 1_797_796_800_123;
        let media = |entry: Value| json!({ "id": 1, "episodes": 12, "mediaListEntry": entry });
        assert_eq!(change_for(&media(Value::Null), 1, at).unwrap(), json!({ "mediaId": 1, "progress": 1, "status": "CURRENT", "startedAt": { "year": 2026, "month": 12, "day": 20 } }));
        assert_eq!(change_for(&media(json!({ "status": "CURRENT", "progress": 11 })), 12, at).unwrap()["status"], "COMPLETED");
        assert_eq!(change_for(&media(json!({ "status": "CURRENT", "progress": 5 })), 3, at), None);
        assert_eq!(change_for(&media(json!({ "status": "COMPLETED", "progress": 12 })), 1, at), None);
        assert_eq!(change_for(&media(json!({ "status": "PAUSED", "progress": 5 })), 3, at).unwrap()["progress"], 5);
        assert_eq!(change_for(&media(json!({ "status": "REPEATING", "progress": 11, "repeat": 1 })), 12, at).unwrap()["repeat"], 2);
    }
    #[test]
    fn turns_down_episodes_that_do_not_exist_yet() {
        assert!(!fits(&json!({ "episodes": 12 }), 13) && !fits(&json!({ "nextAiringEpisode": { "episode": 5 } }), 5) && fits(&json!({}), 900));
    }
}
