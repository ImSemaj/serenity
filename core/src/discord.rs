//! Shows what's playing on the person's Discord profile, through the Discord app on this PC.
use crate::now_ms;
use crate::types::{Kind, Title};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// The Discord application Serenity shows up as. It isn't a secret: Discord sends it to everyone who sees the status.
const APP_ID: &str = "1585298974271873116";
/// Discord ignores updates sent faster than this.
const SEND_EVERY: Duration = Duration::from_secs(4);
const RETRY: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    pub item: Title,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub paused: bool,
}

type FindPoster = Arc<dyn Fn(&Title) -> Option<String> + Send + Sync>;

pub struct Discord {
    updates: Sender<Option<Now>>,
}

impl Discord {
    pub fn new(find_poster: FindPoster) -> Self {
        Self::with(find_poster, SEND_EVERY, pipes())
    }

    pub fn with(find_poster: FindPoster, send_every: Duration, pipes: Vec<PathBuf>) -> Self {
        let (updates, inbox) = channel();
        std::thread::Builder::new().name("discord".into()).spawn(move || work(&inbox, &find_poster, send_every, &pipes)).expect("a thread");
        Self { updates }
    }

    /// Call as often as you like: only real changes reach Discord.
    pub fn update(&self, now: Option<Now>) {
        let _ = self.updates.send(now);
    }
}

fn work(inbox: &Receiver<Option<Now>>, find_poster: &FindPoster, send_every: Duration, pipes: &[PathBuf]) {
    let mut now: Option<(Now, i64)> = None;
    let mut line: Option<Line> = None;
    let mut shown = (String::new(), 0i64);
    let (mut last_sent, mut last_try): (Option<Instant>, Option<Instant>) = (None, None);
    let mut posters: HashMap<String, Option<String>> = HashMap::new();
    loop {
        match inbox.recv_timeout(Duration::from_millis(if now.is_some() || line.is_some() { 500.min(send_every.as_millis() as u64) } else { 60_000 })) {
            Ok(update) => {
                now = update.map(|update| (update, now_ms()));
                // Only the newest one matters.
                while let Ok(newer) = inbox.try_recv() {
                    now = newer.map(|newer| (newer, now_ms()));
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // A new title, a pause, or a jump. Time simply passing is not a change.
        let changed = match &now {
            None => !shown.0.is_empty(),
            Some((now, at)) => shown.0 != key(now) || (!now.paused && (at - now.position_ms - shown.1).abs() > 3000),
        };
        if !changed || last_sent.is_some_and(|at| at.elapsed() < send_every) {
            continue;
        }
        if line.is_none() {
            if now.is_none() || last_try.is_some_and(|at| at.elapsed() < RETRY) {
                continue;
            }
            last_try = Some(Instant::now());
            line = pipes.iter().find_map(|pipe| connect(pipe));
        }
        let Some(open) = line.as_mut() else { continue };
        let (activity, next) = match &now {
            None => (Value::Null, (String::new(), 0)),
            Some((now, at)) => {
                let started = at - now.position_ms;
                let poster = posters.entry(now.item.group().to_string()).or_insert_with(|| find_poster(&now.item)).clone();
                (activity_for(now, started, poster), (key(now), started))
            }
        };
        let nonce = format!("{}", now_ms());
        if frame(open, 1, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity }, "nonce": nonce })).is_some() && receive(open).is_some() {
            shown = next;
            last_sent = Some(Instant::now());
        } else {
            line = None;
            shown.0.clear();
        }
        if now.is_none() {
            line = None; // Discord clears the status when the connection ends.
            shown.0.clear();
        }
    }
}

fn key(now: &Now) -> String {
    format!("{}:{}", now.item.id, now.paused)
}

pub fn activity_for(now: &Now, started_at: i64, poster: Option<String>) -> Value {
    let item = &now.item;
    let is_episode = item.kind == Kind::Episode;
    let place = match (item.season, item.episode) {
        (Some(season), Some(episode)) if is_episode => format!("Season {season}, episode {episode}"),
        _ => String::new(),
    };
    let line = if is_episode { [place, item.name.clone()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(": ") } else { item.year.map(|year| year.to_string()).unwrap_or_default() };
    let state = if now.paused { ["Paused".to_string(), line].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ") } else { line };
    let name = clip(if is_episode && !item.show.is_empty() { &item.show } else { &item.name });
    // 3 is "Watching", and the 2 names the show in the member list instead of the app.
    let mut activity = json!({ "type": 3, "status_display_type": 2, "details": name });
    if !state.is_empty() {
        activity["state"] = json!(clip(&state));
    }
    if !now.paused {
        activity["timestamps"] = json!({ "start": started_at });
        if now.duration_ms > 0 {
            activity["timestamps"]["end"] = json!(started_at + now.duration_ms);
        }
    }
    if let Some(poster) = poster {
        activity["assets"] = json!({ "large_image": poster, "large_text": name });
    }
    activity
}

/// Discord rejects text under 2 or over 128 characters.
fn clip(text: &str) -> String {
    match text.chars().count() {
        0 | 1 => format!("{text}\u{200b}\u{200b}"),
        129.. => text.chars().take(127).chain(['…']).collect(),
        _ => text.to_string(),
    }
}

fn pipes() -> Vec<PathBuf> {
    if cfg!(windows) {
        return (0..10).map(|n| PathBuf::from(format!(r"\\?\pipe\discord-ipc-{n}"))).collect();
    }
    let folder = PathBuf::from(std::env::var("XDG_RUNTIME_DIR").or_else(|_| std::env::var("TMPDIR")).unwrap_or("/tmp".into()));
    // Discord from Flatpak keeps its socket in a folder of its own.
    ["", "app/com.discordapp.Discord", ".flatpak/dev.vencord.Vesktop/xdg-run"].iter().flat_map(|inside| (0..10).map(|n| folder.join(inside).join(format!("discord-ipc-{n}"))).collect::<Vec<_>>()).collect()
}

#[cfg(unix)]
type Line = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Line = std::fs::File;

#[cfg(unix)]
fn open(pipe: &PathBuf) -> Option<Line> {
    let line = Line::connect(pipe).ok()?;
    line.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    line.set_write_timeout(Some(Duration::from_secs(3))).ok()?;
    Some(line)
}
#[cfg(windows)]
fn open(pipe: &PathBuf) -> Option<Line> {
    std::fs::OpenOptions::new().read(true).write(true).open(pipe).ok()
}

fn connect(pipe: &PathBuf) -> Option<Line> {
    let mut line = open(pipe)?;
    frame(&mut line, 0, &json!({ "v": 1, "client_id": APP_ID }))?;
    (receive(&mut line)?["evt"] == "READY").then_some(line)
}

fn frame(line: &mut Line, op: u32, body: &Value) -> Option<()> {
    let body = body.to_string();
    let mut message = op.to_le_bytes().to_vec();
    message.extend((body.len() as u32).to_le_bytes());
    message.extend(body.as_bytes());
    line.write_all(&message).ok()
}

/// Waits for Discord's answer. None when the connection is no use anymore.
fn receive(line: &mut Line) -> Option<Value> {
    loop {
        let mut head = [0u8; 8];
        line.read_exact(&mut head).ok()?;
        let (op, length) = (u32::from_le_bytes(head[..4].try_into().ok()?), u32::from_le_bytes(head[4..].try_into().ok()?));
        let mut body = vec![0; length.min(1 << 20) as usize];
        line.read_exact(&mut body).ok()?;
        let body = serde_json::from_slice(&body).unwrap_or_default();
        match op {
            2 => return None,
            3 => frame(line, 4, &body)?,
            _ => return Some(body),
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    fn episode() -> Title {
        Title { id: "e7".into(), kind: Kind::Episode, name: "The river turns".into(), show: "Lantern Tide".into(), show_id: Some("lantern".into()), season: Some(1), episode: Some(7), ..Title::default() }
    }

    #[test]
    fn shows_the_episode_then_the_pause_and_nothing_in_between() {
        let pipe = std::env::temp_dir().join(format!("serenity-discord-{}", std::process::id()));
        let _ = std::fs::remove_file(&pipe);
        let listener = UnixListener::bind(&pipe).unwrap();
        let (seen, activities) = channel();
        std::thread::spawn(move || {
            let (mut line, _) = listener.accept().unwrap();
            while let Some(message) = receive(&mut line) {
                let _ = seen.send(message);
                frame(&mut line, 1, &json!({ "evt": "READY" }));
            }
        });
        let discord = Discord::with(Arc::new(|_| Some("https://image.example.org/p.jpg".into())), Duration::from_millis(50), vec!["/nowhere".into(), pipe]);
        let now = |position_ms, paused| Some(Now { item: episode(), position_ms, duration_ms: 1_440_000, paused });
        discord.update(now(60_000, false));
        assert_eq!(activities.recv_timeout(Duration::from_secs(5)).unwrap()["client_id"], APP_ID);
        let first = activities.recv_timeout(Duration::from_secs(5)).unwrap()["args"]["activity"].clone();
        assert_eq!((first["details"].as_str(), first["state"].as_str()), (Some("Lantern Tide"), Some("Season 1, episode 7: The river turns")));
        assert_eq!(first["timestamps"]["end"].as_i64().unwrap() - first["timestamps"]["start"].as_i64().unwrap(), 1_440_000);
        std::thread::sleep(Duration::from_millis(200));
        discord.update(now(60_200, false));
        assert!(activities.recv_timeout(Duration::from_millis(700)).is_err());
        discord.update(now(60_300, true));
        assert!(activities.recv_timeout(Duration::from_secs(5)).unwrap()["args"]["activity"]["state"].as_str().unwrap().starts_with("Paused"));
        discord.update(None);
        assert!(activities.recv_timeout(Duration::from_secs(5)).unwrap()["args"]["activity"].is_null());
    }
}
