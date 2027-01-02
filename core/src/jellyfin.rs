//! Talks to the server. The token stays in here: it never reaches a screen, an address or a log.
use crate::art;
use crate::follow::{self, Part, Segment};
use crate::genres::{self, Genre};
use crate::http::{Http, Reply, UNREACHABLE};
use crate::media_file::file_from;
use crate::settings::Sort;
use crate::tracks::Track;
use crate::types::{Code, Collection, Credit, Details, Friendly, Kind, Library, Person, Result, Title};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(10);
/// Jellyfin 12 only looks inside folders when the item types are named.
const TITLES: &str = "recursive=true&includeItemTypes=Movie,Series";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub server: String,
    pub server_name: String,
    pub user_id: String,
    pub user_name: String,
    pub device_id: String,
    /// Kept in the system's password store, never in a file with the rest.
    #[serde(skip)]
    pub token: String,
}

/// What mpv needs to play a title, and what Jellyfin needs to track it.
#[derive(Debug, Clone, Default)]
pub struct PlayInfo {
    pub url: String,
    pub source_id: String,
    pub play_session_id: Option<String>,
    pub tracks: Vec<Track>,
    pub external_subtitles: Vec<ExternalSubtitle>,
}

#[derive(Debug, Clone)]
pub struct ExternalSubtitle {
    pub index: i64,
    pub url: String,
    pub title: String,
    pub language: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub item_id: String,
    pub source_id: String,
    pub play_session_id: Option<String>,
    pub position_ms: i64,
    pub paused: bool,
}

#[derive(Clone)]
pub struct Jellyfin {
    pub session: Session,
    http: Http,
}

pub fn encode(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// Accepts what people paste: no scheme, a trailing slash, or the web client's address.
pub fn clean_server(input: &str) -> Result<String> {
    let text = input.trim();
    if text.is_empty() {
        return Err(Friendly::new("Enter your Jellyfin address."));
    }
    let wrong = || Friendly::new("That address doesn’t look right. Try something like 192.168.1.10:8096.");
    let lower = text.to_ascii_lowercase();
    let (scheme, rest) = if lower.starts_with("https://") { ("https", &text[8..]) } else if lower.starts_with("http://") { ("http", &text[7..]) } else { ("http", text) };
    let uri: ureq::http::Uri = format!("{scheme}://{}", rest.split(['?', '#']).next().unwrap_or_default()).parse().map_err(|_| wrong())?;
    let authority = uri.authority().map(|a| a.as_str().to_lowercase()).filter(|a| !a.is_empty() && !a.contains('@')).ok_or_else(wrong)?;
    let path = uri.path().trim_end_matches('/');
    let path = path.to_lowercase().find("/web").filter(|at| matches!(path.as_bytes().get(at + 4), None | Some(b'/'))).map_or(path, |at| &path[..at]);
    Ok(format!("{scheme}://{authority}{}", path.trim_end_matches('/')))
}

/// An address inside the home or a private network, where plain http is normal.
fn is_local(server: &str) -> bool {
    let rest = server.split("://").nth(1).unwrap_or_default().split('/').next().unwrap_or_default();
    if let Some(inside) = rest.strip_prefix('[') {
        let host = inside.split(']').next().unwrap_or_default();
        return host == "::1" || host.starts_with("fc") || host.starts_with("fd") || ["fe8", "fe9", "fea", "feb"].iter().any(|start| host.starts_with(start));
    }
    let host = rest.split(':').next().unwrap_or_default();
    if let Ok(ip) = host.parse::<std::net::Ipv4Addr>() {
        let [a, b, ..] = ip.octets();
        return ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b));
    }
    !host.contains('.') || [".local", ".localhost", ".localdomain", ".lan", ".home", ".internal", ".home.arpa"].iter().any(|end| host.ends_with(end))
}

/// The addresses to try, best first. https always comes first, and plain http to the internet has to be typed out.
pub fn addresses_for(input: &str) -> Result<Vec<String>> {
    let typed = input.trim().to_ascii_lowercase();
    let address = clean_server(input)?;
    if typed.starts_with("https://") {
        return Ok(vec![address]);
    }
    let secure = address.replacen("http:", "https:", 1);
    Ok(if typed.starts_with("http://") || is_local(&address) { vec![secure, address] } else { vec![secure] })
}

pub fn auth_header(device_id: &str, token: &str) -> String {
    let mut parts = vec![("Client", "Serenity"), ("Device", "Serenity Desktop"), ("DeviceId", device_id), ("Version", env!("CARGO_PKG_VERSION"))];
    if !token.is_empty() {
        parts.push(("Token", token));
    }
    format!("MediaBrowser {}", parts.iter().map(|(key, value)| format!("{key}=\"{}\"", encode(value))).collect::<Vec<_>>().join(", "))
}

/// Jellyfin allows one sign-in per device ID, so each user on this PC gets their own.
pub fn device_id(install_id: &str, user_name: &str) -> String {
    let hash = Sha256::digest(format!("{install_id}:{}", user_name.to_lowercase()));
    hash.iter().take(16).map(|byte| format!("{byte:02x}")).collect()
}

fn check(reply: Reply) -> Result<Reply> {
    match reply.status {
        401 => Err(Friendly::coded("Jellyfin signed you out. Sign in again.", Code::SignedOut)),
        404 => Err(Friendly::coded("Jellyfin can’t find that. It may have been deleted.", Code::Missing)),
        _ if reply.ok() => Ok(reply),
        status => Err(Friendly::new(format!("Jellyfin returned an error ({status})."))),
    }
}

impl Jellyfin {
    pub fn new(session: Session, http: Http) -> Self {
        Self { session, http }
    }

    pub fn sign_in(address: &str, user: &str, password: &str, install_id: &str, http: Http) -> Result<Self> {
        let addresses = addresses_for(address)?;
        let user = user.trim();
        if user.is_empty() {
            return Err(Friendly::new("Enter your Jellyfin username."));
        }
        // Finds Jellyfin first, before anything private is sent.
        let mut answered = false;
        let mut found = None;
        for (at, server) in addresses.iter().enumerate() {
            // A plain http server can leave an https attempt hanging, so only the last address gets the full wait.
            let wait = if at + 1 < addresses.len() { Duration::from_secs(3) } else { TIMEOUT };
            let Ok(reply) = http.send("GET", &format!("{server}/System/Info/Public"), &[], None, wait) else { continue };
            answered = true;
            if let Some(info) = reply.json().filter(|info| reply.ok() && info["Version"].is_string()) {
                found = Some((server.clone(), info["ServerName"].as_str().unwrap_or("Jellyfin").to_string()));
                break;
            }
        }
        let Some((server, server_name)) = found else {
            return Err(if answered {
                Friendly::new("Something answered at that address, but it isn’t Jellyfin.")
            } else if addresses.iter().all(|address| address.starts_with("https:")) {
                Friendly::new("Can’t reach Jellyfin securely at that address. Check it, or start it with http:// to connect without encryption.")
            } else {
                Friendly::coded(UNREACHABLE, Code::Unreachable)
            });
        };
        let device_id = device_id(install_id, user);
        let body = json!({ "Username": user, "Pw": password }).to_string().into_bytes();
        let reply = http.send("POST", &format!("{server}/Users/AuthenticateByName"), &[("Authorization", &auth_header(&device_id, ""))], Some(body), TIMEOUT)?;
        if reply.status == 401 {
            return Err(Friendly::new("That username or password is wrong."));
        }
        let answer = reply.json().filter(|_| reply.ok());
        let field = |value: &Value| value.as_str().map(String::from);
        match answer.as_ref().and_then(|answer| Some((field(&answer["AccessToken"])?, field(&answer["User"]["Id"])?, field(&answer["User"]["Name"])?))) {
            Some((token, user_id, user_name)) => Ok(Self::new(Session { server, server_name, user_id, user_name, device_id, token }, http)),
            None => Err(Friendly::new(format!("Jellyfin couldn’t sign you in (error {}).", reply.status))),
        }
    }

    pub fn authorization(&self) -> String {
        auth_header(&self.session.device_id, &self.session.token)
    }

    fn call(&self, method: &str, path: &str, body: Option<Value>) -> Result<Reply> {
        let url = format!("{}{path}", self.session.server);
        check(self.http.send(method, &url, &[("Authorization", &self.authorization())], body.map(|body| body.to_string().into_bytes()), TIMEOUT)?)
    }

    fn json(&self, path: &str) -> Result<Value> {
        self.call("GET", path, None)?.json().ok_or_else(|| Friendly::new("Jellyfin sent something Serenity can’t read."))
    }

    fn user(&self) -> &str {
        &self.session.user_id
    }

    pub fn sign_out(&self) -> Result<()> {
        self.call("POST", "/Sessions/Logout", None).map(drop)
    }

    fn page(&self, path: &str, query: &str) -> Result<(Vec<Title>, i64)> {
        let answer = self.json(&format!("{path}?userId={}&enableUserData=true&imageTypeLimit=1&fields=Overview,DateCreated,DateLastMediaAdded&{query}", self.user()))?;
        Ok((list(&answer["Items"]).iter().map(to_title).collect(), answer["TotalRecordCount"].as_i64().unwrap_or(0)))
    }

    fn titles(&self, path: &str, query: &str) -> Result<Vec<Title>> {
        Ok(self.page(path, query)?.0)
    }

    pub fn libraries(&self) -> Result<Vec<Library>> {
        let answer = self.json(&format!("/UserViews?userId={}", self.user()))?;
        Ok(list(&answer["Items"])
            .iter()
            .filter(|view| matches!(view["CollectionType"].as_str(), None | Some("" | "movies" | "tvshows")))
            .map(|view| Library { id: string(&view["Id"]), name: string(&view["Name"]) })
            .collect())
    }

    pub fn resumable(&self) -> Result<Vec<Title>> {
        self.titles("/UserItems/Resume", "mediaTypes=Video&limit=20")
    }

    pub fn next_up(&self, since: &str) -> Result<Vec<Title>> {
        self.titles("/Shows/NextUp", &format!("limit=20&enableResumable=false&nextUpDateCutoff={since}"))
    }

    /// Episodes by when you watched them, newest first.
    pub fn watched_episodes(&self) -> Result<Vec<Title>> {
        self.titles("/Items", "recursive=true&includeItemTypes=Episode&isPlayed=true&sortBy=DatePlayed&sortOrder=Descending&limit=200&enableImages=false")
    }

    /// Every show with an episode you watched after this, however many episodes that takes.
    pub fn shows_watched_since(&self, since: i64) -> Result<HashSet<String>> {
        let (mut shows, mut start) = (HashSet::new(), 0);
        loop {
            let page = self.titles("/Items", &format!("recursive=true&includeItemTypes=Episode&isPlayed=true&sortBy=DatePlayed&sortOrder=Descending&startIndex={start}&limit=500&enableImages=false"))?;
            let recent = page.iter().filter(|episode| episode.last_played >= since);
            shows.extend(recent.filter_map(|episode| episode.show_id.clone()));
            start += page.len();
            if page.len() < 500 || page.last().is_none_or(|episode| episode.last_played < since) {
                return Ok(shows);
            }
        }
    }

    pub fn newest(&self, library: &str) -> Result<Vec<Title>> {
        self.titles("/Items", &format!("{TITLES}&parentId={}&sortBy=DateLastContentAdded,DateCreated&sortOrder=Descending&limit=20", encode(library)))
    }

    /// Movies and shows from one library, or from all of them.
    pub fn pool(&self, library: Option<&str>, query: &str) -> Result<Vec<Title>> {
        self.titles("/Items", &format!("{TITLES}{}&{query}", library.map(|id| format!("&parentId={}", encode(id))).unwrap_or_default()))
    }

    pub fn browse(&self, library: Option<&str>, sort: &Sort, genre: Option<&str>, unwatched: bool, start: i64) -> Result<(Vec<Title>, i64)> {
        let way = if sort.descending { "Descending" } else { "Ascending" };
        let keys: &[&str] = match sort.by.as_str() {
            "added" => &["DateLastContentAdded", "DateCreated"],
            "year" => &["ProductionYear", "PremiereDate"],
            "rating" => &["CommunityRating"],
            "runtime" => &["Runtime"],
            _ => &[],
        };
        // Titles that tie are in name order.
        let (by, order) = if keys.is_empty() { ("SortName".into(), way.to_string()) } else { (format!("{},SortName", keys.join(",")), format!("{}Ascending", format!("{way},").repeat(keys.len()))) };
        let mut query = format!("{TITLES}&sortBy={by}&sortOrder={order}&startIndex={start}&limit=60");
        if let Some(library) = library {
            query += &format!("&parentId={}", encode(library));
        }
        if let Some(genre) = genre {
            query += &format!("&genreIds={}", encode(genre));
        }
        if unwatched {
            query += "&isPlayed=false";
        }
        self.page("/Items", &query)
    }

    pub fn genres(&self, library: Option<&str>) -> Result<Vec<Genre>> {
        let parent = library.map(|id| format!("&parentId={}", encode(id))).unwrap_or_default();
        let answer = self.json(&format!("/Genres?userId={}&includeItemTypes=Movie,Series&sortBy=SortName&enableImages=false{parent}", self.user()))?;
        Ok(genres::merge(list(&answer["Items"]).iter().map(|genre| Genre { id: string(&genre["Id"]), name: string(&genre["Name"]) }).collect()))
    }

    pub fn search(&self, term: &str) -> Result<Vec<Title>> {
        self.titles("/Items", &format!("{TITLES}&searchTerm={}&limit=60", encode(term)))
    }

    fn item(&self, id: &str) -> Result<Value> {
        self.json(&format!("/Items/{}?userId={}", encode(id), self.user()))
    }

    pub fn title(&self, id: &str) -> Result<Title> {
        self.item(id).map(|item| to_title(&item))
    }

    pub fn episodes(&self, show: &str) -> Result<Vec<Title>> {
        self.titles(&format!("/Shows/{}/Episodes", encode(show)), "isMissing=false")
    }

    pub fn details(&self, id: &str) -> Result<Details> {
        let item = self.item(id)?;
        let title = to_title(&item);
        let (episodes, library) = std::thread::scope(|scope| {
            let library = scope.spawn(|| self.library_of(&title).ok().flatten());
            let episodes = if title.kind == Kind::Series { self.episodes(id) } else { Ok(Vec::new()) };
            (episodes, library.join().unwrap_or_default())
        });
        let episodes = episodes?;
        let next = if title.kind == Kind::Series { follow::up_next(&episodes) } else { Some(title.clone()) };
        let playing = next.as_ref().and_then(|next| if next.id == title.id { Some(item.clone()) } else { self.item(&next.id).ok() });
        let file = playing.as_ref().and_then(|item| item["MediaSources"].get(0)).map(file_from);
        let people = list(&item["People"]);
        let credit = |label: &str, names: Vec<String>| {
            let mut unique: Vec<String> = Vec::new();
            for name in names {
                if !name.is_empty() && !unique.contains(&name) && unique.len() < 4 {
                    unique.push(name);
                }
            }
            Credit { label: label.into(), names: unique }
        };
        let named = |kind: &str| people.iter().filter(|person| person["Type"] == kind).map(|person| string(&person["Name"])).collect::<Vec<_>>();
        let credits = vec![
            credit("Created by", named("Creator")),
            credit("Director", named("Director")),
            credit("Writer", named("Writer")),
            credit("Studio", list(&item["Studios"]).iter().map(|studio| string(&studio["Name"])).collect()),
        ];
        Ok(Details {
            episodes,
            next,
            file,
            library,
            certificate: string(&item["OfficialRating"]),
            genres: list(&item["Genres"]).iter().map(string).collect(),
            score: item["CommunityRating"].as_f64(),
            critics: item["CriticRating"].as_f64(),
            cast: people
                .iter()
                .filter(|person| person["Type"] == "Actor")
                .take(24)
                .map(|person| {
                    let id = string(&person["Id"]);
                    Person { photo: art::person(&id, person["PrimaryImageTag"].as_str()), id, name: string(&person["Name"]), role: string(&person["Role"]) }
                })
                .collect(),
            credits: credits.into_iter().filter(|credit| !credit.names.is_empty()).collect(),
            title,
        })
    }

    /// Titles in your own library that Jellyfin thinks are alike.
    pub fn similar(&self, id: &str) -> Result<Vec<Title>> {
        Ok(self.titles(&format!("/Items/{}/Similar", encode(id)), "limit=20")?.into_iter().filter(|title| title.kind != Kind::Episode).collect())
    }

    /// The collections a title is in, oldest title first. Ones with nothing else to show are left out.
    pub fn collections(&self, id: &str) -> Result<Vec<Collection>> {
        let answer = self.json(&format!("/Items/{}/Collections?userId={}&limit=4", encode(id), self.user()))?;
        Ok(list(&answer["Items"])
            .iter()
            .map(|set| {
                let query = format!("parentId={}&collapseBoxSetItems=false&sortBy=PremiereDate,ProductionYear,SortName&sortOrder=Ascending", encode(set["Id"].as_str().unwrap_or_default()));
                let titles = self.titles("/Items", &query).unwrap_or_default();
                Collection { id: string(&set["Id"]), name: string(&set["Name"]), titles: titles.into_iter().filter(|title| title.id != id && title.kind != Kind::Episode).collect() }
            })
            .filter(|set| !set.titles.is_empty())
            .collect())
    }

    pub fn all_collections(&self) -> Result<Vec<Library>> {
        let sets = self.titles("/Items", "recursive=true&includeItemTypes=BoxSet&sortBy=SortName&enableImages=false")?;
        Ok(sets.into_iter().map(|set| Library { id: set.id, name: set.name }).collect())
    }

    /// The movies and shows in a collection.
    pub fn in_collection(&self, id: &str) -> Result<Vec<Title>> {
        Ok(self.titles("/Items", &format!("parentId={}&collapseBoxSetItems=false", encode(id)))?.into_iter().filter(|title| title.kind != Kind::Episode).collect())
    }

    pub fn episode_after(&self, title: &Title) -> Result<Option<Title>> {
        match (&title.show_id, title.kind) {
            (Some(show), Kind::Episode) => Ok(follow::next_episode(&self.episodes(show)?, title)),
            _ => Ok(None),
        }
    }

    /// Where the intro, recap and credits are. The Intro Skipper plugin finds them.
    pub fn segments(&self, id: &str) -> Result<Vec<Segment>> {
        let answer = self.json(&format!("/MediaSegments/{}", encode(id)))?;
        Ok(list(&answer["Items"])
            .iter()
            .filter_map(|part| {
                let kind = match part["Type"].as_str()? {
                    "Intro" => Part::Intro,
                    "Recap" => Part::Recap,
                    "Outro" => Part::Credits,
                    _ => return None,
                };
                Some(Segment { kind, start_ms: ms(&part["StartTicks"]), end_ms: ms(&part["EndTicks"]) })
            })
            .collect())
    }

    /// The IDs other sites know a title by, with lower-case names.
    pub fn provider_ids(&self, id: &str) -> Result<serde_json::Map<String, Value>> {
        let item = self.item(id)?;
        Ok(item["ProviderIds"].as_object().map(|ids| ids.iter().map(|(name, id)| (name.to_lowercase(), id.clone())).collect()).unwrap_or_default())
    }

    pub fn set_watched(&self, id: &str, watched: bool) -> Result<()> {
        self.call(if watched { "POST" } else { "DELETE" }, &format!("/UserPlayedItems/{}?userId={}", encode(id), self.user()), None).map(drop)
    }

    /// The library a title belongs to, for its audio and subtitle languages.
    pub fn library_of(&self, title: &Title) -> Result<Option<Library>> {
        let parents = self.json(&format!("/Items/{}/Ancestors?userId={}", encode(title.group()), self.user()))?;
        Ok(list(&parents).iter().find(|parent| parent["Type"] == "CollectionFolder").map(|parent| Library { id: string(&parent["Id"]), name: string(&parent["Name"]) }))
    }

    pub fn picture(&self, path: &str) -> Result<Vec<u8>> {
        self.call("GET", path, None).map(|reply| reply.body)
    }

    pub fn play_info(&self, id: &str) -> Result<PlayInfo> {
        let Session { server, user_id, device_id, .. } = &self.session;
        // mpv plays everything, so ask for the original file and never a conversion.
        let body = json!({ "UserId": user_id, "EnableDirectPlay": true, "EnableDirectStream": true, "EnableTranscoding": false, "DeviceProfile": { "DirectPlayProfiles": [{ "Type": "Video" }] } });
        let info = self.call("POST", &format!("/Items/{}/PlaybackInfo?userId={user_id}", encode(id)), Some(body))?.json().unwrap_or_default();
        let source = info["MediaSources"].get(0).ok_or_else(|| Friendly::new("Jellyfin has no playable file for this title."))?;
        let source_id = string(&source["Id"]);
        let play_session_id = info["PlaySessionId"].as_str().map(String::from);
        let session = play_session_id.as_deref().map(|id| format!("&playSessionId={}", encode(id))).unwrap_or_default();
        Ok(PlayInfo {
            url: format!("{server}/Videos/{}/stream?static=true&mediaSourceId={}&deviceId={}{session}", encode(id), encode(&source_id), encode(device_id)),
            tracks: file_from(source).tracks,
            external_subtitles: list(&source["MediaStreams"])
                .iter()
                .filter(|stream| stream["Type"] == "Subtitle" && stream["IsExternal"] == true)
                .map(|stream| {
                    let index = stream["Index"].as_i64().unwrap_or(-1);
                    let extension = match stream["Codec"].as_str().unwrap_or("srt").to_lowercase().as_str() {
                        "subrip" => "srt".to_string(),
                        "webvtt" => "vtt".to_string(),
                        other => other.to_string(),
                    };
                    ExternalSubtitle {
                        index,
                        url: format!("{server}/Videos/{}/{}/Subtitles/{index}/0/Stream.{extension}", encode(id), encode(&source_id)),
                        title: stream["DisplayTitle"].as_str().or(stream["Title"].as_str()).unwrap_or_default().to_string(),
                        language: string(&stream["Language"]),
                    }
                })
                .collect(),
            source_id,
            play_session_id,
        })
    }

    /// A poster's public address, from TMDB or whichever source the library uses.
    /// Discord needs a picture anyone can load, and this avoids showing people the server's own address.
    pub fn public_poster(&self, title: &Title) -> Option<String> {
        let answer = self.json(&format!("/Items/{}/RemoteImages?type=Primary&limit=1", encode(title.group()))).ok()?;
        let url = answer["Images"][0]["Url"].as_str()?;
        (url.starts_with("https://") && url.len() <= 256 && !url.starts_with(&self.session.server)).then(|| url.to_string())
    }

    pub fn report_start(&self, progress: &Progress) -> Result<()> {
        self.report("/Sessions/Playing", progress)
    }
    pub fn report_progress(&self, progress: &Progress) -> Result<()> {
        self.report("/Sessions/Playing/Progress", progress)
    }
    pub fn report_stop(&self, progress: &Progress) -> Result<()> {
        self.report("/Sessions/Playing/Stopped", progress)
    }

    fn report(&self, path: &str, progress: &Progress) -> Result<()> {
        let body = json!({
            "ItemId": progress.item_id, "MediaSourceId": progress.source_id, "PlaySessionId": progress.play_session_id,
            "PositionTicks": progress.position_ms.max(0) * 10_000, "IsPaused": progress.paused, "IsMuted": false, "CanSeek": true,
            "PlayMethod": "DirectPlay", "RepeatMode": "RepeatNone", "PlaybackOrder": "Default",
        });
        self.call("POST", path, Some(body)).map(drop)
    }
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}
fn ms(ticks: &Value) -> i64 {
    ticks.as_i64().unwrap_or(0) / 10_000
}

/// Reads Jellyfin's dates, such as 2026-12-20T20:00:00.1234567Z, as milliseconds since 1970. 0 when there's none.
pub fn date(value: &Value) -> i64 {
    let parse = |text: &str| -> Option<i64> {
        let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
        let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
        let (hour, minute, second) = (number(11, 13).unwrap_or(0), number(14, 16).unwrap_or(0), number(17, 19).unwrap_or(0));
        let fraction = text.get(20..23).and_then(|part| part.parse::<i64>().ok()).unwrap_or(0);
        // Days since 1970, counting years from March so leap days come last.
        let shifted = if month <= 2 { year - 1 } else { year };
        let era = shifted.div_euclid(400);
        let of_era = shifted - era * 400;
        let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
        let days = era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468;
        Some(((days * 24 + hour) * 60 + minute) * 60_000 + second * 1000 + fraction)
    };
    value.as_str().and_then(parse).unwrap_or(0)
}

/// The other way around, to the day.
pub fn day_text(at: i64) -> String {
    let (year, month, day) = civil(at);
    format!("{year:04}-{month:02}-{day:02}T00:00:00Z")
}

pub fn civil(at: i64) -> (i64, i64, i64) {
    let days = at.div_euclid(86_400_000) + 719_468;
    let era = days.div_euclid(146_097);
    let of_era = days - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, of_year - (153 * shifted + 2) / 5 + 1)
}

pub fn to_title(item: &Value) -> Title {
    let user = &item["UserData"];
    Title {
        id: string(&item["Id"]),
        kind: match item["Type"].as_str() {
            Some("Series") => Kind::Series,
            Some("Episode") => Kind::Episode,
            _ => Kind::Movie,
        },
        name: string(&item["Name"]),
        show: string(&item["SeriesName"]),
        show_id: item["SeriesId"].as_str().map(String::from),
        season: item["ParentIndexNumber"].as_i64(),
        episode: item["IndexNumber"].as_i64(),
        year: item["ProductionYear"].as_i64(),
        runtime_ms: ms(&item["RunTimeTicks"]),
        resume_ms: ms(&user["PlaybackPositionTicks"]),
        watched: user["Played"].as_bool().unwrap_or(false),
        overview: string(&item["Overview"]),
        last_played: date(&user["LastPlayedDate"]),
        added: Some(date(&item["DateLastMediaAdded"])).filter(|at| *at > 0).unwrap_or_else(|| date(&item["DateCreated"])),
        images: art::images_for(item),
        pinned: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_what_people_paste() {
        for (typed, clean) in [("192.168.1.10:8096", "http://192.168.1.10:8096"), (" https://Jellyfin.example.com/ ", "https://jellyfin.example.com"), ("http://nas:8096/web/index.html#/home", "http://nas:8096"), ("example.com/jellyfin/web/", "http://example.com/jellyfin")] {
            assert_eq!(clean_server(typed).unwrap(), clean);
        }
        assert!(clean_server(" ").is_err() && clean_server("http://a b").is_err());
    }
    #[test]
    fn never_falls_back_to_plain_http_on_the_internet_by_itself() {
        assert_eq!(addresses_for("jellyfin.example.com").unwrap(), ["https://jellyfin.example.com"]);
        assert_eq!(addresses_for("http://jellyfin.example.com").unwrap(), ["https://jellyfin.example.com", "http://jellyfin.example.com"]);
        assert_eq!(addresses_for("192.168.1.10:8096").unwrap().len(), 2);
        assert_eq!(addresses_for("https://nas").unwrap(), ["https://nas"]);
        assert_eq!([is_local("http://172.32.0.1"), is_local("http://100.64.0.1"), is_local("http://[fd00::1]:80"), is_local("http://nas.lan:1")], [false, true, true, true]);
    }
    #[test]
    fn reads_dates_both_ways() {
        assert_eq!(date(&json!("2026-12-20T20:00:00.1234567Z")), 1_797_796_800_123);
        assert_eq!(date(&json!("1970-01-01T00:00:00Z")) + date(&Value::Null), 0);
        assert_eq!(day_text(1_797_796_800_123), "2026-12-20T00:00:00Z");
    }
    #[test]
    fn escapes_values_in_the_sign_in_header() {
        assert!(auth_header("a\"b", "").contains("DeviceId=\"a%22b\""));
        assert_ne!(device_id("i", "james"), device_id("i", "dad"));
        assert_eq!(device_id("i", "James"), device_id("i", "james"));
    }
}
