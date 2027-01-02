//! Keeps mpv and Jellyfin in step while a title plays. One thread owns all of it, so nothing happens out of order.
use crate::follow::{Part, Segment, is_finished, segment_at};
use crate::jellyfin::{Jellyfin, PlayInfo, Progress};
use crate::mpv::{End, Event, Mpv};
use crate::outbox::{Outbox, Reporter};
use crate::report::{Log, Session, Sessions, clean, longest_first, secrets};
use crate::tracks::{Chosen, Like, Picks, Remembered, Track, TrackKind, Wanted, choose};
use crate::types::{Friendly, Kind, Languages, Result, Title};
use crate::{lock, now_ms};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long to wait for Jellyfin before telling someone their place is only on this PC.
const SAVE_WAIT: Duration = Duration::from_secs(3);
/// How old the numbers in a report can be when something breaks.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// Everything a title needs to start.
pub struct Start {
    pub title: Title,
    pub info: PlayInfo,
    pub chosen: Chosen,
    pub languages: Languages,
    pub remembered: Remembered,
    pub jellyfin: Arc<Jellyfin>,
    pub start_ms: i64,
    pub subtitle_scale: f64,
}

/// What playback tells the rest of Serenity.
#[derive(Debug, Clone)]
pub enum Notice {
    /// For the screens, with a name and its details.
    Show(&'static str, Value),
    /// Watched to the end, or into the credits.
    Finished(Title, Arc<JellyfinId>),
    /// A track was picked in a show.
    Remember(String, Remembered),
    /// Time for the next episode. The number says which request it belongs to, so a newer choice wins.
    Follow(Title, u64),
    /// Jellyfin has a new position.
    Changed,
}

#[derive(Debug, Clone, PartialEq)]
pub struct JellyfinId {
    pub server: String,
    pub user_id: String,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub autoplay: bool,
    pub intros: String,
}

enum Message {
    Play(Box<Start>, Sender<Result<()>>),
    /// Ends what's playing because something else is about to start.
    MakeWay(Sender<()>),
    Stop(Sender<()>),
    Event(Event),
    LookAhead { serial: u64, next: Option<Title>, segments: Vec<Segment> },
    SubtitlesLoaded { serial: u64, index: i64, id: Option<String> },
    Pick { kind: TrackKind, index: i64 },
    Skip,
    Next,
    Quit,
}

struct Current {
    serial: u64,
    start: Start,
    tracks: Vec<Track>,
    /// mpv's number for this file, so late events from the previous one are ignored.
    entry: i64,
    loaded: bool,
    position_ms: i64,
    duration_ms: i64,
    buffered_ms: i64,
    paused: bool,
    waiting: bool,
    /// The first picture is on screen.
    started: bool,
    audio: Option<i64>,
    subtitles: Option<i64>,
    /// The subtitle file that was asked for last and isn't here yet. A newer choice clears it.
    loading: Option<i64>,
    /// mpv's numbers for subtitle files that were added.
    added: HashMap<i64, String>,
    next: Option<Title>,
    segments: Vec<Segment>,
    segment: Option<Segment>,
    /// Skipped once already, so going back to watch an intro works.
    skipped: Vec<Segment>,
    reported: Instant,
    shown: i64,
    /// The latest numbers, because mpv forgets them the moment a file ends.
    seen: Option<(Value, Instant)>,
    began: i64,
    log: Log,
}

pub struct Playback {
    pub mpv: Arc<Mpv>,
    messages: Sender<Message>,
    /// Goes up whenever someone plays or stops something, so autoplay never overrules them.
    asks: Arc<AtomicU64>,
    /// Set once there's a surface to draw on.
    surface: Arc<AtomicBool>,
    sessions: Arc<Mutex<Sessions>>,
    log: Arc<Mutex<Log>>,
    live: Arc<AtomicBool>,
}

type Notify = Arc<dyn Fn(Notice) + Send + Sync>;

struct Worker {
    mpv: Arc<Mpv>,
    outbox: Arc<Outbox>,
    reporter: Reporter,
    notify: Notify,
    options: Arc<dyn Fn() -> Options + Send + Sync>,
    messages: Sender<Message>,
    asks: Arc<AtomicU64>,
    surface: Arc<AtomicBool>,
    sessions: Arc<Mutex<Sessions>>,
    log: Arc<Mutex<Log>>,
    /// What to keep out of the report and the log. Covers the title before this one too, because mpv can still have something to say about it.
    secrets: Vec<String>,
    own_secrets: Vec<String>,
    /// Everything mpv says, if someone asked for it.
    trace: Option<File>,
    live: Arc<AtomicBool>,
    current: Option<Current>,
    active_entry: i64,
    active_loaded: bool,
    serial: u64,
    every: Duration,
    /// The scale from mpv.conf, which Serenity's setting multiplies.
    own_scale: f64,
}

impl Drop for Playback {
    fn drop(&mut self) {
        let _ = self.messages.send(Message::Quit);
    }
}

impl Playback {
    pub fn new(mpv: Mpv, outbox: Arc<Outbox>, reporter: Reporter, notify: Notify, options: Arc<dyn Fn() -> Options + Send + Sync>, every: Duration, trace: Option<File>) -> Self {
        let mpv = Arc::new(mpv);
        let (messages, inbox) = channel();
        let (asks, surface) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let (sessions, log) = (Arc::new(Mutex::new(Sessions::default())), Arc::new(Mutex::new(Log::default())));
        let live = Arc::new(AtomicBool::new(false));
        let own_scale = mpv.number("sub-scale").unwrap_or(1.0);
        let mut worker = Worker {
            mpv: mpv.clone(), outbox, reporter, notify, options, messages: messages.clone(), asks: asks.clone(), surface: surface.clone(), sessions: sessions.clone(), log: log.clone(), secrets: Vec::new(), own_secrets: Vec::new(), trace, live: live.clone(),
            current: None, active_entry: -1, active_loaded: false, serial: 0, every, own_scale,
        };
        std::thread::Builder::new().name("playback".into()).spawn(move || worker.run(&inbox)).expect("a thread");
        let (events, source) = (messages.clone(), Arc::downgrade(&mpv));
        std::thread::Builder::new()
            .name("mpv events".into())
            .spawn(move || {
                while let Some(mpv) = source.upgrade() {
                    if let Some(event) = mpv.next_event(0.5)
                        && events.send(Message::Event(event)).is_err()
                    {
                        return;
                    }
                }
            })
            .expect("a thread");
        Self { mpv, messages, asks, surface, sessions, log, live }
    }

    /// The window can draw video now. Without it, mpv would play sound only.
    pub fn surface_ready(&self) {
        self.surface.store(true, Ordering::Release);
    }

    pub fn ask(&self) -> u64 {
        self.asks.fetch_add(1, Ordering::AcqRel) + 1
    }
    pub fn is_latest(&self, ask: u64) -> bool {
        self.asks.load(Ordering::Acquire) == ask
    }

    fn wait(&self, message: impl FnOnce(Sender<()>) -> Message) {
        let (done, answer) = channel();
        if self.messages.send(message(done)).is_ok() {
            let _ = answer.recv();
        }
    }

    pub fn play(&self, start: Start) -> Result<()> {
        let (done, answer) = channel();
        let _ = self.messages.send(Message::Play(Box::new(start), done));
        answer.recv().unwrap_or_else(|_| Err(Friendly::new("Playback stopped working. Restart Serenity.")))
    }
    pub fn make_way(&self) {
        self.wait(Message::MakeWay);
    }
    pub fn stop(&self) {
        self.ask();
        self.wait(Message::Stop);
    }
    pub fn next(&self) {
        let _ = self.messages.send(Message::Next);
    }
    pub fn skip(&self) {
        let _ = self.messages.send(Message::Skip);
    }
    /// Picks a track by Jellyfin's number for it, or -1 for no subtitles.
    pub fn pick(&self, kind: TrackKind, index: i64) {
        let _ = self.messages.send(Message::Pick { kind, index });
    }

    /// What's playing now, how the last one went, and the last one that went wrong.
    /// Holds no titles, addresses or accounts, so it's safe to share.
    pub fn diagnostics(&self) -> Value {
        let now = self.live.load(Ordering::Acquire).then(|| Session { numbers: measure(&self.mpv), log: lock(&self.log).clone() }.show());
        let sessions = lock(&self.sessions);
        json!({ "now": now, "last": sessions.last.as_ref().map(Session::show), "failed": sessions.failed.as_ref().map(Session::show) })
    }

    /// Something went wrong before mpv had anything to play.
    pub fn never_started(&self, problem: &str) {
        let mut numbers = measure(&self.mpv);
        numbers["live"] = json!(false);
        numbers["problem"] = json!(problem);
        let session = Session { numbers, log: Log::default() };
        let mut sessions = lock(&self.sessions);
        sessions.last = Some(session.clone());
        sessions.failed = Some(session);
    }
}

/// Reads the numbers from mpv. Anything mpv doesn't know stays null instead of being guessed.
fn measure(mpv: &Mpv) -> Value {
    let text = |name: &str| mpv.get(name).filter(|value| !value.is_empty());
    let number = |name: &str| mpv.number(name);
    json!({
        "live": true, "at": now_ms(), "serenity": env!("CARGO_PKG_VERSION"), "mpv": text("mpv-version"), "ffmpeg": text("ffmpeg-version"), "system": std::env::consts::OS,
        "width": number("video-params/w"), "height": number("video-params/h"), "fps": number("container-fps"), "displayFps": number("display-fps"), "pixels": text("video-params/hw-pixelformat").or_else(|| text("video-params/pixelformat")),
        "video": text("current-tracks/video/codec").map(|codec| crate::media_file::video_name(&codec)), "decoder": text("hwdec-current"), "output": text("current-vo"), "videoBitrate": number("video-bitrate"),
        "audio": text("audio-codec-name").map(|codec| crate::media_file::audio_name(&codec)), "channels": text("audio-params/channel-count"), "sampleRate": number("audio-params/samplerate"), "audioBitrate": number("audio-bitrate"), "audioOutput": text("current-ao"),
        "subtitles": text("current-tracks/sub/codec").map(|codec| crate::media_file::subtitle_name(&codec)), "audioLanguage": text("current-tracks/audio/lang"), "subtitleLanguage": text("current-tracks/sub/lang"),
        "buffer": number("demuxer-cache-duration"), "droppedByOutput": number("frame-drop-count"), "droppedByDecoder": number("decoder-frame-drop-count"), "late": number("vo-delayed-frame-count"),
    })
}

impl Worker {
    fn run(&mut self, inbox: &Receiver<Message>) {
        loop {
            match inbox.recv_timeout(Duration::from_millis(500)) {
                Ok(Message::Play(start, done)) => drop(done.send(self.play(*start))),
                Ok(Message::MakeWay(done)) => {
                    self.finish(None, true);
                    let _ = self.mpv.command(&["stop"]);
                    let _ = done.send(());
                }
                Ok(Message::Stop(done)) => {
                    self.finish(None, false);
                    let _ = self.mpv.command(&["stop"]);
                    let _ = done.send(());
                }
                Ok(Message::Event(event)) => self.on_event(event),
                Ok(Message::LookAhead { serial, next, segments }) => {
                    if let Some(current) = self.current.as_mut().filter(|current| current.serial == serial) {
                        current.next = next;
                        current.segments = segments;
                        self.check_segment();
                        self.show();
                    }
                }
                Ok(Message::SubtitlesLoaded { serial, index, id }) => self.on_subtitles(serial, index, id),
                Ok(Message::Pick { kind, index }) => self.pick(kind, index),
                Ok(Message::Skip) => self.press(),
                Ok(Message::Next) => self.go_next(),
                Ok(Message::Quit) => return,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            if self.current.as_ref().is_some_and(|current| current.loaded && current.reported.elapsed() >= self.every) {
                self.report();
            }
            if self.current.as_ref().is_some_and(|current| current.started && current.seen.as_ref().is_none_or(|(_, at)| at.elapsed() >= LOOK_EVERY)) {
                self.look();
            }
        }
    }

    /// Keeps the latest numbers. A file can end before its event arrives here, and mpv forgets them one by one while it closes.
    /// So once some are missing that were there before, the ones from before are the ones to keep.
    fn look(&mut self) {
        let numbers = measure(&self.mpv);
        if let Some(current) = self.current.as_mut() {
            let gone = |(before, _): &(Value, Instant)| ["width", "video", "audio"].iter().any(|name| numbers[name].is_null() && !before[name].is_null());
            if !current.seen.as_ref().is_some_and(gone) {
                current.seen = Some((numbers, Instant::now()));
            }
        }
    }

    fn play(&mut self, start: Start) -> Result<()> {
        self.finish(None, true);
        // The player is only just appearing, so its surface can take a moment.
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.surface.load(Ordering::Acquire) {
            if Instant::now() > deadline {
                return Err(Friendly::new("The player couldn’t draw in this window. Restart Serenity and try again."));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        self.serial += 1;
        let log = Log::default();
        *lock(&self.log) = log.clone();
        let before = std::mem::replace(&mut self.own_secrets, secrets(&start));
        self.secrets = longest_first(before.into_iter().chain(self.own_secrets.iter().cloned()));
        let tracks = start.info.tracks.clone();
        let mpv = &self.mpv;
        let failed = |_| Friendly::new("mpv couldn’t open this title.");
        // Sent as a header, so the token never shows in an address. mpv splits lists at commas, unless they're escaped.
        mpv.set("http-header-fields", &format!("Authorization: {}", start.jellyfin.authorization()).replace(',', "\\,")).map_err(failed)?;
        mpv.set("start", &if start.start_ms > 0 { format!("{:.3}", start.start_ms as f64 / 1000.0) } else { "none".into() }).map_err(failed)?;
        let _ = mpv.set("force-media-title", &start.title.text());
        let _ = mpv.set("aid", &number_of(&tracks, start.chosen.audio.as_ref()).unwrap_or("auto".into()));
        let _ = mpv.set("sid", &if tracks.is_empty() && start.languages.subtitles != "off" { "auto".into() } else { number_of(&tracks, start.chosen.subtitles.as_ref()).unwrap_or("no".into()) });
        let _ = mpv.set("sub-scale", &(self.own_scale * start.subtitle_scale).to_string());
        let _ = mpv.set("pause", "no");
        mpv.command(&["loadfile", &start.info.url]).map_err(failed)?;
        let entry = mpv.number("playlist/0/id").map_or(-1, |id| id as i64);
        self.current = Some(Current {
            serial: self.serial, entry, loaded: false, position_ms: start.start_ms, duration_ms: start.title.runtime_ms, buffered_ms: 0, paused: false, waiting: true, started: false,
            audio: start.chosen.audio.as_ref().map(|track| track.index), subtitles: start.chosen.subtitles.as_ref().map(|track| track.index),
            loading: None, added: HashMap::new(), next: None, segments: Vec::new(), segment: None, skipped: Vec::new(), reported: Instant::now(), shown: -1, seen: None, began: now_ms(), log, tracks, start,
        });
        self.live.store(true, Ordering::Release);
        self.show();
        self.check_loaded();
        Ok(())
    }

    fn on_event(&mut self, event: Event) {
        match event {
            Event::StartFile { entry } => {
                self.active_entry = entry;
                self.active_loaded = false;
            }
            Event::FileLoaded => {
                self.active_loaded = true;
                self.check_loaded();
            }
            Event::EndFile { entry, reason, error } => self.on_end(entry, reason, error),
            Event::Log { part, text, serious } => {
                // Repeated lines often differ only in where in memory something is.
                let text = text.split_whitespace().filter(|word| !word.starts_with("0x")).collect::<Vec<_>>().join(" ");
                if !text.is_empty() {
                    let line = clean(&format!("{part}: {text}"), &self.secrets);
                    if let Some(trace) = &mut self.trace {
                        let _ = writeln!(trace, "{line}");
                    }
                    if serious {
                        lock(&self.log).add(line);
                    }
                }
            }
            Event::Restarted => {
                if let Some(current) = self.playing() {
                    current.waiting = false;
                    current.started = true;
                    self.report();
                    self.show();
                }
            }
            Event::Number(name, value) => self.on_number(name, value),
            Event::Flag(name, on) => {
                let Some(current) = self.playing() else { return };
                let held = if name == "pause" { &mut current.paused } else { &mut current.waiting };
                if *held != on {
                    *held = on;
                    if name == "pause" {
                        self.report();
                    }
                    self.show();
                }
            }
            Event::Text(..) => {}
        }
    }

    /// What's playing, once this file is the one mpv is talking about.
    fn playing(&mut self) -> Option<&mut Current> {
        let active = self.active_entry;
        self.current.as_mut().filter(|current| current.loaded && current.entry == active)
    }

    fn check_loaded(&mut self) {
        let (active, ready) = (self.active_entry, self.active_loaded);
        let Some(current) = self.current.as_mut().filter(|current| !current.loaded && ready && current.entry == active) else { return };
        current.loaded = true;
        current.reported = Instant::now();
        if current.tracks.is_empty() {
            // Jellyfin didn't say what's in the file, so ask mpv.
            current.tracks = tracks_from(&self.mpv);
            let selected = |name: &str| self.mpv.number(name).map(|id| id as i64);
            let find = |kind, id: Option<i64>| current.tracks.iter().filter(|track| track.kind == kind).nth((id? - 1) as usize).map(|track| track.index);
            current.audio = find(TrackKind::Audio, selected("aid"));
            current.subtitles = find(TrackKind::Subtitles, selected("sid"));
        } else if self.mpv.get("aid").as_deref() == Some("no") {
            // Never silent because a file's tracks weren't what Jellyfin said.
            let _ = self.mpv.set("aid", "auto");
        }
        let (serial, jellyfin, title) = (current.serial, current.start.jellyfin.clone(), current.start.title.clone());
        let external = current.start.chosen.subtitles.as_ref().filter(|track| track.external).map(|track| track.index);
        self.reporter.start(&jellyfin, progress_of(current));
        self.outbox.save(&jellyfin, &progress_of(current), true);
        if let Some(index) = external {
            self.add_subtitles(index);
        }
        // The next episode and the parts worth skipping. Playback is fine without either.
        let messages = self.messages.clone();
        std::thread::spawn(move || {
            let segments = jellyfin.segments(&title.id).unwrap_or_default();
            let next = jellyfin.episode_after(&title).ok().flatten();
            let _ = messages.send(Message::LookAhead { serial, next, segments });
        });
        self.show();
    }

    fn on_number(&mut self, name: &str, value: Option<f64>) {
        let Some(current) = self.playing() else { return };
        let Some(ms) = value.map(|seconds| (seconds * 1000.0).round() as i64) else { return };
        match name {
            "duration" => {
                current.duration_ms = ms;
                self.show();
            }
            "demuxer-cache-time" => current.buffered_ms = ms,
            _ => {
                current.position_ms = ms.max(0);
                if (ms - current.shown).abs() >= 200 {
                    current.shown = ms;
                    let event = json!({ "positionMs": current.position_ms, "bufferedMs": current.buffered_ms });
                    (self.notify)(Notice::Show("time", event));
                }
                self.check_segment();
            }
        }
    }

    fn on_end(&mut self, entry: i64, reason: End, error: Option<String>) {
        let Some(current) = self.current.as_mut().filter(|current| current.entry == entry) else { return };
        match reason {
            End::Eof => {
                // mpv also says "end of file" when the server drops, so only trust it near the end.
                if current.duration_ms > 0 && current.position_ms >= current.duration_ms - 5000 {
                    current.position_ms = current.duration_ms;
                    let next = current.next.clone().filter(|_| (self.options)().autoplay);
                    self.follow(next);
                } else {
                    self.finish(Some("The connection to Jellyfin dropped."), false);
                }
            }
            End::Error => {
                let problem = if current.loaded { "Playback stopped because of an error." } else { "mpv couldn’t open this file." };
                self.finish_with(Some(problem), false, error);
            }
            End::Other => self.finish(None, false),
        }
    }

    /// Ends this one and asks for the next, unless someone chooses something else first.
    fn follow(&mut self, next: Option<Title>) {
        self.finish(None, next.is_some());
        if let Some(next) = next {
            let ask = self.asks.load(Ordering::Acquire);
            (self.notify)(Notice::Follow(next, ask));
        }
    }

    /// Next was pressed. The real position is kept, so leaving early never counts as watched.
    fn go_next(&mut self) {
        if let Some(next) = self.current.as_ref().and_then(|current| current.next.clone()) {
            self.follow(Some(next));
            let _ = self.mpv.command(&["stop"]);
        }
    }

    fn check_segment(&mut self) {
        let intros = (self.options)().intros;
        let Some(current) = self.playing() else { return };
        let segment = segment_at(&current.segments, current.position_ms);
        if segment == current.segment {
            return;
        }
        current.segment = segment;
        if let Some(segment) = segment.filter(|segment| segment.kind != Part::Credits && intros == "skip" && !current.skipped.contains(segment)) {
            self.skip(segment);
        }
        self.show();
    }

    fn skip(&mut self, segment: Segment) {
        if let Some(current) = self.current.as_mut() {
            current.skipped.push(segment);
        }
        let _ = self.mpv.command(&["seek", &format!("{:.3}", segment.end_ms as f64 / 1000.0), "absolute+exact"]);
    }

    /// The button on screen: skip this part, or go to the next episode.
    fn press(&mut self) {
        match self.current.as_ref().and_then(|current| current.segment) {
            Some(segment) if segment.kind != Part::Credits => self.skip(segment),
            Some(_) => self.go_next(),
            None => {}
        }
    }

    fn pick(&mut self, kind: TrackKind, index: i64) {
        let Some(current) = self.playing() else { return };
        let Some(track) = current.tracks.iter().find(|track| track.kind == kind && track.index == index).cloned().map(Some).or((index == -1).then_some(None)) else { return };
        if let Some(track) = track.as_ref().filter(|track| track.external && !current.added.contains_key(&track.index)) {
            // Only counts as picked once it has loaded.
            return self.add_subtitles(track.index);
        }
        if kind == TrackKind::Subtitles {
            current.loading = None;
        }
        self.select(kind, track.as_ref());
        self.remember(kind, track.as_ref());
        self.show();
    }

    fn select(&mut self, kind: TrackKind, track: Option<&Track>) {
        let Some(current) = self.current.as_mut() else { return };
        let number = track.and_then(|track| current.added.get(&track.index).cloned().or_else(|| number_of(&current.tracks, Some(track)))).unwrap_or("no".into());
        let index = track.map(|track| track.index);
        if kind == TrackKind::Audio {
            let _ = self.mpv.set("aid", &number);
            current.audio = index;
        } else {
            let _ = self.mpv.set("sid", &number);
            current.subtitles = index;
        }
    }

    /// Keeps the choice for the show. Picking what settings would pick anyway means there's nothing to remember.
    fn remember(&mut self, kind: TrackKind, track: Option<&Track>) {
        let Some(current) = self.current.as_mut() else { return };
        let Some(show) = current.start.title.show_id.clone().filter(|_| current.start.title.kind == Kind::Episode) else { return };
        remember(&mut current.start.remembered, &current.tracks, &current.start.languages, kind, track);
        let remembered = current.start.remembered.clone();
        (self.notify)(Notice::Remember(show, remembered));
    }

    /// Downloading a subtitle file can take a while, so playback carries on meanwhile.
    fn add_subtitles(&mut self, index: i64) {
        let Some(current) = self.current.as_mut() else { return };
        let Some(subtitle) = current.start.info.external_subtitles.iter().find(|each| each.index == index).cloned() else { return };
        current.loading = Some(index);
        let (serial, mpv, messages) = (current.serial, self.mpv.clone(), self.messages.clone());
        std::thread::spawn(move || {
            let added = mpv.command(&["sub-add", &subtitle.url, "select", &subtitle.title, &subtitle.language]);
            let id = added.ok().and_then(|()| mpv.get("sid")).filter(|id| id.parse::<i64>().is_ok());
            let _ = messages.send(Message::SubtitlesLoaded { serial, index, id });
        });
    }

    fn on_subtitles(&mut self, serial: u64, index: i64, id: Option<String>) {
        let Some(current) = self.current.as_mut().filter(|current| current.serial == serial) else { return };
        let Some(track) = current.tracks.iter().find(|track| track.index == index).cloned() else { return };
        let by_hand = current.subtitles != Some(index);
        let wanted = current.loading == Some(index);
        if wanted {
            current.loading = None;
        }
        match id {
            Some(id) if !wanted => {
                // mpv just switched to it, but something else was picked in the meantime.
                current.added.insert(index, id);
                let now = current.tracks.iter().find(|track| Some(track.index) == current.subtitles).cloned();
                self.select(TrackKind::Subtitles, now.as_ref());
            }
            Some(id) => {
                current.added.insert(index, id);
                self.select(TrackKind::Subtitles, Some(&track));
                if by_hand {
                    self.remember(TrackKind::Subtitles, Some(&track));
                }
            }
            None => {
                // Nothing is remembered from this: a file that didn't load isn't a choice.
                if !by_hand {
                    current.subtitles = None;
                }
                if wanted {
                    (self.notify)(Notice::Show("warning", json!({ "message": format!("Couldn’t load the {} file.", track.label) })));
                }
            }
        }
        self.show();
    }

    fn show(&mut self) {
        let Some(current) = self.current.as_ref() else { return };
        let intros = (self.options)().intros;
        let button = match current.segment.map(|segment| segment.kind) {
            Some(Part::Credits) if current.next.is_some() => "Next episode",
            Some(Part::Intro) if intros != "play" => "Skip intro",
            Some(Part::Recap) if intros != "play" => "Skip recap",
            _ => "",
        };
        let of = |kind| current.tracks.iter().filter(move |track| track.kind == kind).collect::<Vec<_>>();
        let state = json!({
            "item": current.start.title, "title": current.start.title.text(), "next": current.next, "positionMs": current.position_ms, "durationMs": current.duration_ms, "bufferedMs": current.buffered_ms,
            "paused": current.paused, "waiting": current.waiting || !current.loaded, "loaded": current.loaded, "started": current.started, "button": button, "segments": current.segments,
            "audio": of(TrackKind::Audio), "subtitles": of(TrackKind::Subtitles), "audioIndex": current.audio, "subtitlesIndex": current.subtitles.unwrap_or(-1),
        });
        (self.notify)(Notice::Show("playing", state));
    }

    /// Tells Jellyfin where you are, and keeps a copy here in case Serenity never gets to say goodbye.
    fn report(&mut self) {
        let Some(current) = self.current.as_mut().filter(|current| current.loaded) else { return };
        current.reported = Instant::now();
        let (jellyfin, progress) = (current.start.jellyfin.clone(), progress_of(current));
        self.outbox.save(&jellyfin, &progress, true);
        self.reporter.progress(&jellyfin, progress);
    }

    /// Ends the current title once, however it ended.
    fn finish(&mut self, problem: Option<&str>, following: bool) {
        self.finish_with(problem, following, None);
    }

    fn finish_with(&mut self, problem: Option<&str>, following: bool, error: Option<String>) {
        if self.current.as_ref().is_some_and(|current| current.started) {
            self.look();
        }
        let Some(current) = self.current.take() else { return };
        let (jellyfin, title, progress) = (current.start.jellyfin.clone(), current.start.title.clone(), progress_of(&current));
        let mut numbers = current.seen.as_ref().map_or_else(|| measure(&self.mpv), |(numbers, _)| numbers.clone());
        let how = if is_finished(progress.position_ms, current.duration_ms, &current.segments) { "Watched to the end" } else { "Stopped by you" };
        for (name, value) in [("live", json!(false)), ("problem", json!(problem)), ("how", json!(problem.is_none().then_some(how))), ("reason", json!(error)), ("positionMs", json!(progress.position_ms)), ("durationMs", json!(current.duration_ms)), ("began", json!(current.began)), ("at", json!(now_ms())), ("loaded", json!(current.loaded))] {
            numbers[name] = value;
        }
        let session = Session { numbers, log: current.log.clone() };
        let mut sessions = lock(&self.sessions);
        if problem.is_some() {
            sessions.failed = Some(session.clone());
        }
        sessions.last = Some(session);
        drop(sessions);
        self.live.store(false, Ordering::Release);
        let retry = problem.map(|_| Title { resume_ms: progress.position_ms, ..title.clone() });
        (self.notify)(Notice::Show("ended", json!({ "following": following, "problem": problem, "retry": retry })));
        if !current.loaded {
            return;
        }
        if is_finished(progress.position_ms, current.duration_ms, &current.segments) {
            let session = &jellyfin.session;
            (self.notify)(Notice::Finished(title.clone(), Arc::new(JellyfinId { server: session.server.clone(), user_id: session.user_id.clone() })));
        }
        let on_disk = self.outbox.save(&jellyfin, &progress, false);
        let answer = self.reporter.stop(&jellyfin, progress.item_id.clone());
        let (notify, had_problem) = (self.notify.clone(), problem.is_some());
        std::thread::spawn(move || {
            // Only says what is known to be true: on the server, on this PC, or neither.
            let state = |place: &str| json!({ "place": place, "positionMs": progress.position_ms, "title": title.text(), "hadProblem": had_problem });
            let first = answer.recv_timeout(SAVE_WAIT);
            if first == Ok(true) {
                notify(Notice::Show("saved", state("server")));
                return notify(Notice::Changed);
            }
            notify(Notice::Show("saved", state(if on_disk { "pc" } else { "nowhere" })));
            if first == Err(RecvTimeoutError::Timeout) && answer.recv() == Ok(true) {
                notify(Notice::Show("saved", state("late")));
                notify(Notice::Changed);
            }
        });
    }
}

/// Keeps a picked track for a show, or forgets it when settings would pick the same one.
pub fn remember(remembered: &mut Remembered, tracks: &[Track], languages: &Languages, kind: TrackKind, track: Option<&Track>) {
    let usual = choose(tracks, languages, None, &Picks::default());
    if kind == TrackKind::Audio {
        remembered.audio = track.filter(|track| Some(*track) != usual.audio.as_ref()).map(Like::of);
    } else {
        remembered.subtitles = (track != usual.subtitles.as_ref()).then(|| track.map_or(Wanted::Off, |track| Wanted::Track(Like::of(track))));
    }
}

fn progress_of(current: &Current) -> Progress {
    Progress {
        item_id: current.start.title.id.clone(),
        source_id: current.start.info.source_id.clone(),
        play_session_id: current.start.info.play_session_id.clone(),
        position_ms: current.position_ms,
        paused: current.paused,
    }
}

/// mpv counts each kind of track in the file from 1. Separate subtitle files aren't in it.
fn number_of(tracks: &[Track], track: Option<&Track>) -> Option<String> {
    let track = track.filter(|track| !track.external)?;
    let at = tracks.iter().filter(|each| each.kind == track.kind && !each.external).position(|each| each.index == track.index)?;
    Some((at + 1).to_string())
}

fn tracks_from(mpv: &Mpv) -> Vec<Track> {
    let count = mpv.number("track-list/count").unwrap_or(0.0) as i64;
    (0..count)
        .filter_map(|at| {
            let field = |name: &str| mpv.get(&format!("track-list/{at}/{name}")).unwrap_or_default();
            let kind = match field("type").as_str() {
                "audio" => TrackKind::Audio,
                "sub" => TrackKind::Subtitles,
                _ => return None,
            };
            let (language, title) = (field("lang"), field("title"));
            let label = [crate::media_file::language_name(&language), title.clone(), field("codec").to_uppercase()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
            Some(Track { index: 1000 + at, kind, language, label, title, ..Track::default() })
        })
        .collect()
}
