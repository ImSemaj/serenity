//! A small stand-in for Jellyfin 12: new sign-in header only, real file streaming, and it remembers positions.
#![allow(dead_code)]
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

pub const TOKEN: &str = "test-token-123";
pub const DAY: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub kind: &'static str,
    pub item: String,
    pub seconds: f64,
}

#[derive(Default)]
pub struct State {
    pub reports: Vec<Report>,
    pub requests: Vec<String>,
    /// Position in ms, watched, and when it was last played.
    pub user: HashMap<String, (i64, bool, i64)>,
    pub down: bool,
    pub fail_reports: bool,
    pub fail_subtitles: bool,
    /// Holds back the next subtitle file for this long.
    pub slow_subtitles: Option<Duration>,
    /// Breaks the stream off here, and then stays down.
    pub cut_after: Option<usize>,
    /// Sends text where the video should be.
    pub broken_file: bool,
    /// Holds back the next stop report for this long.
    pub slow_stop: Option<Duration>,
    pub segments: Vec<(&'static str, i64, i64)>,
    /// Gives everything a wide picture.
    pub pictures: bool,
}

pub struct Fake {
    pub url: String,
    state: Arc<Mutex<State>>,
}

fn iso(at: i64) -> String {
    let (year, month, day) = serenity_core::jellyfin::civil(at);
    let rest = at.rem_euclid(DAY);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}0000Z", rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000)
}

pub fn streams() -> Value {
    // What is really in media/clip.mkv.
    json!([
        { "Type": "Video", "Index": 0, "Codec": "h264", "Width": 1920, "Height": 804 },
        { "Type": "Audio", "Index": 1, "Codec": "aac", "Language": "eng", "Channels": 1, "IsDefault": true },
        { "Type": "Audio", "Index": 2, "Codec": "aac", "Language": "jpn", "Channels": 1 },
        { "Type": "Subtitle", "Index": 3, "Codec": "ass", "Language": "eng" },
        { "Type": "Subtitle", "Index": 4, "Codec": "subrip", "IsExternal": true, "Language": "eng", "Title": "Signs & Songs", "DisplayTitle": "Signs & Songs" }
    ])
}

impl Fake {
    pub fn start() -> Self {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        std::thread::spawn(move || {
            for stream in server.incoming().flatten() {
                let state = shared.clone();
                std::thread::spawn(move || while serve(&stream, &state).is_some() {});
            }
        });
        Self { url, state }
    }
    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
    pub fn stops(&self) -> Vec<(String, f64)> {
        self.state().reports.iter().filter(|report| report.kind == "stop").map(|report| (report.item.clone(), report.seconds)).collect()
    }
}

fn item(id: &str, state: &State) -> Option<Value> {
    let (position, played, last) = state.user.get(id).copied().unwrap_or_default();
    let user = json!({ "PlaybackPositionTicks": position * 10_000, "Played": played, "LastPlayedDate": (last > 0).then(|| iso(last)) });
    let mut item = match id {
        "film" => json!({ "Type": "Movie", "Name": "Harrow Pass", "ProductionYear": 2024, "ProviderIds": { "AniList": "9" } }),
        "other" => json!({ "Type": "Movie", "Name": "Other", "ProductionYear": 2020 }),
        "set" => json!({ "Type": "BoxSet", "Name": "Harrow Collection" }),
        "show" => json!({ "Type": "Series", "Name": "Lantern Tide", "ProviderIds": { "Tvdb": "7" } }),
        _ => {
            let number: i64 = id.strip_prefix("ep")?.parse().ok()?;
            json!({ "Type": "Episode", "Name": format!("Part {number}"), "SeriesName": "Lantern Tide", "SeriesId": "show", "ParentIndexNumber": 1, "IndexNumber": number })
        }
    };
    item["Id"] = json!(id);
    item["RunTimeTicks"] = json!(300_000_000i64);
    item["UserData"] = user;
    if state.pictures {
        item["BackdropImageTags"] = json!(["picture"]);
    }
    item["MediaSources"] = json!([{ "Id": "source", "MediaStreams": streams() }]);
    Some(item)
}

fn send(mut stream: &TcpStream, status: u16, headers: &str, length: usize, body: &[u8]) -> Option<()> {
    write!(stream, "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\n{headers}\r\n").ok()?;
    stream.write_all(body).ok()
}

/// Answers one request. None when the connection is over.
fn serve(stream: &TcpStream, state: &Mutex<State>) -> Option<()> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok().filter(|count| *count > 0)?;
    let url = line.split(' ').nth(1).filter(|url| url.starts_with('/'))?.to_string();
    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        match line.trim().split_once(": ") {
            Some((name, value)) => drop(headers.insert(name.to_lowercase(), value.to_string())),
            None => break,
        }
    }
    let header = |name: &str| headers.get(name).cloned().unwrap_or_default();
    let mut body = vec![0; header("content-length").parse().unwrap_or(0)];
    reader.read_exact(&mut body).ok()?;
    let body = String::from_utf8(body).ok()?;
    let path = url.split('?').next().unwrap().to_string();
    let (sign_in, range, request) = (header("authorization"), header("range"), stream);
    let reply = |request: &TcpStream, status: u16, value: Value| send(request, status, "", value.to_string().len(), value.to_string().as_bytes());
    let mut guard = state.lock().unwrap();
    guard.requests.push(url.clone());
    if guard.down {
        drop(guard);
        return reply(request, 503, json!({}));
    }
    if path == "/System/Info/Public" {
        return reply(request, 200, json!({ "ServerName": "James-Server", "Version": "12.4.0" }));
    }
    if path == "/Users/AuthenticateByName" {
        let sent: Value = serde_json::from_str(&body).unwrap();
        let name = sent["Username"].as_str().unwrap();
        return if sent["Pw"] == "right" { reply(request, 200, json!({ "AccessToken": TOKEN, "User": { "Id": format!("user-{name}"), "Name": name } })) } else { reply(request, 401, json!({})) };
    }
    if !sign_in.contains(&format!("Token=\"{TOKEN}\"")) {
        return reply(request, 401, json!({}));
    }
    if path.starts_with("/Sessions/Playing") {
        if guard.fail_reports {
            return reply(request, 500, json!({}));
        }
        let kind = if path.ends_with("/Progress") { "progress" } else if path.ends_with("/Stopped") { "stop" } else { "start" };
        if kind == "stop" && let Some(wait) = guard.slow_stop.take() {
            drop(guard);
            std::thread::sleep(wait);
            guard = state.lock().unwrap();
        }
        let sent: Value = serde_json::from_str(&body).unwrap();
        let (id, ms) = (sent["ItemId"].as_str().unwrap().to_string(), sent["PositionTicks"].as_i64().unwrap() / 10_000);
        guard.reports.push(Report { kind, item: id.clone(), seconds: ms as f64 / 1000.0 });
        let done = kind == "stop" && ms >= 27_000;
        guard.user.insert(id, (if done { 0 } else { ms }, done, serenity_core::now_ms()));
        return reply(request, 200, json!({}));
    }
    if path.contains("/Subtitles/") {
        let (failing, wait) = (guard.fail_subtitles, guard.slow_subtitles.take());
        drop(guard);
        std::thread::sleep(wait.unwrap_or_default());
        return if failing { reply(request, 500, json!({})) } else { { let text = include_bytes!("../media/external.srt"); send(request, 200, "", text.len(), text) } };
    }
    if path.starts_with("/Videos/") {
        let cut = guard.cut_after;
        guard.down = cut.is_some();
        if guard.broken_file {
            drop(guard);
            return send(request, 200, "", 11, b"not a video");
        }
        drop(guard);
        let file: &'static [u8] = include_bytes!("../media/clip.mkv");
        let from: usize = range.strip_prefix("bytes=").and_then(|range| range.split('-').next()).and_then(|from| from.parse().ok()).unwrap_or(0).min(file.len());
        let rest = &file[from..];
        let about = format!("Accept-Ranges: bytes\r\nContent-Range: bytes {from}-{}/{}\r\n", file.len() - 1, file.len());
        send(request, if range.is_empty() { 200 } else { 206 }, &about, rest.len(), &rest[..cut.unwrap_or(rest.len()).min(rest.len())])?;
        return cut.is_none().then_some(());
    }
    let part = |start: &str, end: &str| path.strip_prefix(start).and_then(|rest| rest.strip_suffix(end)).map(String::from);
    let episodes = |guard: &State| ["ep1", "ep2", "ep3"].iter().filter_map(|id| item(id, guard)).collect::<Vec<_>>();
    let found = if path == "/UserViews" {
        json!({ "Items": [{ "Id": "lib-movies", "Name": "Movies", "CollectionType": "movies" }, { "Id": "lib-anime", "Name": "Anime", "CollectionType": "tvshows" }] })
    } else if path == "/UserItems/Resume" {
        {
            let started: Vec<Value> = ["film", "other", "ep1", "ep2", "ep3"].iter().filter(|id| guard.user.get(**id).is_some_and(|user| user.0 > 0)).filter_map(|id| item(id, &guard)).collect();
            json!({ "Items": started })
        }
    } else if path == "/Shows/NextUp" {
        json!({ "Items": [item("ep2", &guard)] })
    } else if part("/Shows/", "/Episodes").is_some() {
        json!({ "Items": episodes(&guard) })
    } else if path == "/Items" {
        let named = |ids: &[&str]| ids.iter().filter_map(|id| item(id, &guard)).collect::<Vec<_>>();
        let mut found = if url.contains("=BoxSet") { named(&["set"]) } else if url.contains("parentId=set&") { named(&["film", "other"]) } else if url.contains("=Episode") { episodes(&guard) } else { named(&["film", "show"]) };
        if url.contains("isPlayed=true") {
            found.retain(|item| item["UserData"]["Played"] == true);
        }
        json!({ "Items": found, "TotalRecordCount": 2 })
    } else if let Some(id) = part("/Items/", "/Ancestors") {
        json!([{ "Id": if id == "film" { "lib-movies" } else { "lib-anime" }, "Type": "CollectionFolder", "Name": if id == "film" { "Movies" } else { "Anime" } }])
    } else if part("/Items/", "/PlaybackInfo").is_some() {
        json!({ "PlaySessionId": "session", "MediaSources": [{ "Id": "source", "MediaStreams": streams() }] })
    } else if part("/MediaSegments/", "").is_some() {
        json!({ "Items": guard.segments.iter().map(|(kind, start, end)| json!({ "Type": kind, "StartTicks": start * 10_000_000, "EndTicks": end * 10_000_000 })).collect::<Vec<_>>() })
    } else if let Some(found) = part("/Items/", "").and_then(|id| item(&id, &guard)) {
        found
    } else {
        drop(guard);
        return reply(request, 404, json!({}));
    };
    drop(guard);
    reply(request, 200, found)
}
