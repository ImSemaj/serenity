//! The one door between the screens and everything else. Screens send a name and some JSON, and get JSON back.
use crate::anilist::{APPROVE_URL, AniList};
use crate::anime_ids::AnimeIds;
use crate::art;
use crate::discord::{Discord, Now};
use crate::files::Kept;
use crate::home::{self, Hidden, Shelf};
use crate::http::Http;
use crate::jellyfin::{Jellyfin, Session};
use crate::lock;
use crate::media::{self, Media, Press};
use crate::mpv::Mpv;
use crate::now_ms;
use crate::outbox::{Outbox, Reporter};
use crate::playback::{Notice, Options, Playback, Start, remember};
use crate::settings::{Settings, Sort};
use crate::shade::shade_of_file;
use crate::tracks::{Picks, Remembered, TrackKind, choose};
use crate::types::{Code, Friendly, Kind, Library, Result, Title};
pub use crate::files::{Claim, claim};
pub use crate::updates::Source;
use crate::updates::Updates;
pub use crate::vault::Store;
use crate::vault::Vault;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    install_id: String,
    session: Option<Session>,
    /// The password store never got this sign-in, so it has to be asked for again.
    unstored: bool,
    window: Value,
    settings: Settings,
    /// What was on the server last time, so opening doesn't have to wait for it.
    libraries: Vec<Library>,
    /// Tracks picked in each show, by server, person and show.
    shows: HashMap<String, Remembered>,
    /// Continue watching choices, by server and person.
    shelves: HashMap<String, Shelf>,
}

pub struct Setup {
    /// Where settings and progress live.
    pub data: PathBuf,
    /// Pictures and lists that can be fetched again.
    pub cache: PathBuf,
    pub mpv_options: Vec<(&'static str, &'static str)>,
    /// Where to write what mpv says, to find out why something won't play.
    pub mpv_log: Option<PathBuf>,
    /// Where sign-ins are kept.
    pub store: Store,
    pub report_every: Duration,
    /// Off in tests, which would otherwise answer to the keys on this PC.
    pub media_keys: bool,
    /// Where new versions come from.
    pub updates: Option<Source>,
}

/// How often to look for a new version.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 3600);

type Emit = Arc<dyn Fn(&str, Value) + Send + Sync>;

pub struct App {
    setup: Setup,
    http: Http,
    vault: Arc<Vault>,
    saved: Mutex<Kept<Saved>>,
    jellyfin: Mutex<Option<Arc<Jellyfin>>>,
    /// Reading the sign-in from the password store, which can take a moment.
    remembering: Mutex<Option<JoinHandle<()>>>,
    outbox: Arc<Outbox>,
    reporter: Reporter,
    anilist: AniList,
    discord: Discord,
    media: Option<Media>,
    emit: Emit,
    playback: OnceLock<Playback>,
    updates: Updates,
    /// Someone asked to open the new version after this one closes.
    restart: AtomicBool,
    /// Starting a title takes a few steps, and two at once would mix them up.
    starting: Mutex<()>,
    libraries: Mutex<Option<Vec<Library>>>,
    /// Things that went wrong while opening, shown once there's a window.
    problems: Mutex<Vec<String>>,
    me: Weak<App>,
    opened: Instant,
}

fn random_id() -> String {
    use std::hash::{BuildHasher, Hasher, RandomState};
    let part = || RandomState::new().build_hasher().finish();
    format!("{:016x}{:016x}", part(), part() ^ now_ms() as u64)
}

fn arg<T: DeserializeOwned>(args: &Value, name: &str) -> Result<T> {
    T::deserialize(&args[name]).map_err(|_| Friendly::new("Something went wrong. Try again."))
}

fn value(value: impl Serialize) -> Result<Value> {
    serde_json::to_value(value).map_err(|_| Friendly::new("Something went wrong. Try again."))
}

impl App {
    pub fn open(mut setup: Setup, emit: Emit) -> Arc<Self> {
        let opened = Instant::now();
        let http = Http::default();
        let mut problems = Vec::new();
        let (mut saved, message) = Kept::<Saved>::open(setup.data.join("settings.json"));
        problems.extend(message);
        let (outbox, message) = Outbox::open(setup.data.join("progress.json"), random_id());
        problems.extend(message);
        let outbox = Arc::new(outbox);
        let vault = Arc::new(Vault::new(std::mem::replace(&mut setup.store, Store::Missing), setup.data.clone()));
        if saved.data.install_id.is_empty() {
            saved.data.install_id = random_id();
            let _ = saved.save();
        }
        let ids = AnimeIds { path: setup.cache.join("anime-ids.json"), http: http.clone() };
        let _ = std::fs::create_dir_all(&setup.cache);
        let tell = emit.clone();
        let (anilist, message) = AniList::open(setup.data.join("anilist.json"), vault.clone(), Arc::new(http.clone()), Arc::new(move || ids.load()), Arc::new(move |message| tell("warning", json!({ "message": message }))));
        problems.extend(message);
        let known = Some(saved.data.libraries.clone()).filter(|known| !known.is_empty());
        let app = Arc::new_cyclic(|me: &Weak<App>| {
            let owner = me.clone();
            let discord = Discord::new(Arc::new(move |title| owner.upgrade()?.jellyfin().ok()?.public_poster(title)));
            let (presser, finder) = (me.clone(), me.clone());
            let media = setup.media_keys.then(|| {
                Media::new(
                    Arc::new(move |what| {
                        if let Some(app) = presser.upgrade() {
                            app.on_press(what);
                        }
                    }),
                    Arc::new(move |title| finder.upgrade()?.picture_on_disk(title.images.poster.as_deref().or(title.images.still.as_deref())?, 480)),
                    saved.data.settings.volume,
                )
            });
            let tell = emit.clone();
            let updates = Updates::new(setup.updates.take(), setup.cache.join("update"), http.clone(), Box::new(move || tell("updates", Value::Null)));
            Self {
                updates, restart: AtomicBool::new(false), reporter: Reporter::new(outbox.clone()), setup, http, vault, saved: Mutex::new(saved), jellyfin: Mutex::new(None), remembering: Mutex::new(None), outbox, anilist, discord, media, emit,
                playback: OnceLock::new(), starting: Mutex::new(()), libraries: Mutex::new(known), problems: Mutex::new(problems), me: me.clone(), opened,
            }
        });
        let owner = Arc::downgrade(&app);
        *lock(&app.remembering) = Some(std::thread::spawn(move || {
            if let Some(app) = owner.upgrade() {
                app.remember_sign_in();
            }
        }));
        let owner = Arc::downgrade(&app);
        std::thread::Builder::new()
            .name("catching up".into())
            .spawn(move || {
                for round in 0u64.. {
                    std::thread::sleep(Duration::from_secs(if round == 0 { 2 } else { 15 }));
                    let Some(app) = owner.upgrade() else { return };
                    if let Ok(jellyfin) = app.jellyfin()
                        && !app.outbox.is_empty(&jellyfin)
                        && app.outbox.flush(&jellyfin)
                    {
                        (app.emit)("changed", Value::Null);
                    }
                    if round % 20 == 0 {
                        app.sync_anilist();
                    }
                }
            })
            .expect("a thread");
        if app.updates.supported() {
            let owner = Arc::downgrade(&app);
            std::thread::Builder::new()
                .name("updates".into())
                .spawn(move || {
                    while let Some(app) = owner.upgrade() {
                        app.updates.check(app.settings().updates);
                        drop(app);
                        std::thread::sleep(CHECK_EVERY);
                    }
                })
                .expect("a thread");
        }
        app
    }

    /// Made separately, because mpv has to start after the window system has.
    pub fn start_player(&self) -> std::result::Result<(), String> {
        let mpv = Mpv::new(self.settings().use_mpv_config, self.setup.mpv_log.is_some(), &self.setup.mpv_options)?;
        let (me, options) = (self.me.clone(), self.me.clone());
        let playback = Playback::new(
            mpv,
            self.outbox.clone(),
            self.reporter.clone(),
            Arc::new(move |notice| {
                if let Some(app) = me.upgrade() {
                    app.on_notice(notice);
                }
            }),
            Arc::new(move || options.upgrade().map_or(Options { autoplay: false, intros: "button".into() }, |app| {
                let Settings { autoplay, intros, .. } = app.settings();
                Options { autoplay, intros }
            })),
            self.setup.report_every,
            self.setup.mpv_log.as_ref().and_then(|path| {
                std::fs::create_dir_all(path.parent()?).ok()?;
                crate::files::private(path).ok()
            }),
        );
        let _ = playback.mpv.set("volume", &self.settings().volume.to_string());
        let _ = self.playback.set(playback);
        Ok(())
    }

    pub fn playback(&self) -> Option<&Playback> {
        self.playback.get()
    }

    fn player(&self) -> Result<&Playback> {
        self.playback.get().ok_or_else(|| Friendly::new("mpv couldn’t start, so nothing can play. Check that mpv is installed."))
    }

    fn remember_sign_in(&self) {
        let adopted = self.vault.adopt("jellyfin");
        let mut saved = lock(&self.saved);
        if let Some(stored) = adopted {
            saved.data.unstored = !stored;
            let _ = saved.save();
        }
        let (session, unstored) = (saved.data.session.clone(), saved.data.unstored);
        drop(saved);
        // Whatever the store has is older than the sign-in that never got there, and could be someone else's.
        let token = if unstored && adopted.is_none() { None } else { self.vault.get("jellyfin") };
        *lock(&self.jellyfin) = session.zip(token).map(|(session, token)| Arc::new(Jellyfin::new(Session { token, ..session }, self.http.clone())));
    }

    /// Everyone waits here until it's known who's signed in.
    fn remembered(&self) {
        if let Some(reading) = lock(&self.remembering).take() {
            let _ = reading.join();
        }
    }

    fn jellyfin(&self) -> Result<Arc<Jellyfin>> {
        self.remembered();
        lock(&self.jellyfin).clone().ok_or_else(|| Friendly::coded("Sign in to Jellyfin first.", Code::SignedOut))
    }

    pub fn settings(&self) -> Settings {
        lock(&self.saved).data.settings.clone()
    }

    fn change<T>(&self, change: impl FnOnce(&mut Saved) -> T) -> T {
        let mut saved = lock(&self.saved);
        let result = change(&mut saved.data);
        if saved.save().is_err() {
            (self.emit)("warning", json!({ "message": "That change couldn’t be saved on this PC, so it only lasts until Serenity closes." }));
        }
        result
    }

    fn on_notice(&self, notice: Notice) {
        match notice {
            Notice::Show(name, details) => {
                let number = |name: &str| details[name].as_i64().unwrap_or(0);
                if name == "playing" && details["loaded"] == true {
                    if let Ok(item) = Title::deserialize(&details["item"]) {
                        let (position_ms, duration_ms, paused) = (number("positionMs"), number("durationMs"), details["paused"] == true);
                        if let Some(media) = &self.media {
                            media.update(Some(media::Now { item: item.clone(), position_ms, duration_ms, paused, has_next: !details["next"].is_null() }));
                        }
                        if self.settings().discord {
                            self.discord.update(Some(Now { item, position_ms, duration_ms, paused }));
                        }
                    }
                } else if name == "time" {
                    if let Some(media) = &self.media {
                        media.position(number("positionMs"));
                    }
                } else if name == "ended" && details["following"] != true {
                    self.nothing_plays();
                }
                (self.emit)(name, details);
            }
            Notice::Finished(title, who) => {
                self.anilist.finished(&title, &who);
                self.sync_anilist();
            }
            Notice::Remember(show, remembered) => self.keep_tracks(&show, remembered),
            Notice::Follow(next, ask) => {
                let me = self.me.clone();
                std::thread::spawn(move || {
                    let Some(app) = me.upgrade() else { return };
                    let Ok(player) = app.player() else { return };
                    if !player.is_latest(ask) {
                        return;
                    }
                    if let Err(error) = app.play(&next, false, Picks::default(), Some(ask)) {
                        (app.emit)("ended", json!({ "following": false, "problem": error.message, "retry": next }));
                    }
                });
            }
            Notice::Changed => (self.emit)("changed", Value::Null),
        }
    }

    fn nothing_plays(&self) {
        self.discord.update(None);
        if let Some(media) = &self.media {
            media.update(None);
        }
    }

    /// A media key, or a button on the desktop's panel.
    fn on_press(&self, what: Press) {
        let Some(player) = self.playback() else { return };
        let mpv = &player.mpv;
        let _ = match what {
            Press::PlayPause => mpv.command(&["cycle", "pause"]),
            Press::Play => mpv.set("pause", "no"),
            Press::Pause => mpv.set("pause", "yes"),
            Press::SeekBy(ms) => mpv.command(&["seek", &format!("{:.3}", ms as f64 / 1000.0), "relative+exact"]),
            Press::SeekTo(ms) => mpv.command(&["seek", &format!("{:.3}", ms as f64 / 1000.0), "absolute+exact"]),
            Press::Next => {
                player.next();
                Ok(())
            }
            Press::Volume(level) => {
                self.set_volume(level, false, true);
                (self.emit)("volume", json!({ "level": level }));
                Ok(())
            }
            // The window does these itself, so it leaves the player the same way as always.
            Press::Stop | Press::Raise | Press::Quit => {
                (self.emit)("press", json!({ "what": format!("{what:?}").to_lowercase() }));
                Ok(())
            }
        };
    }

    fn set_volume(&self, level: f64, muted: bool, keep: bool) {
        if let Some(player) = self.playback() {
            let _ = player.mpv.set("volume", &level.to_string());
            let _ = player.mpv.set("mute", if muted { "yes" } else { "no" });
        }
        if let Some(media) = &self.media {
            media.volume(if muted { 0.0 } else { level });
        }
        if keep {
            self.change(|saved| saved.settings.volume = level);
        }
    }

    fn sync_anilist(&self) {
        let me = self.me.clone();
        std::thread::spawn(move || {
            let Some(app) = me.upgrade() else { return };
            let jellyfin = app.jellyfin().ok();
            let settings = app.settings();
            app.anilist.sync(jellyfin.as_deref(), &(Arc::new(move |library: &Library| settings.library(Some(library)).anilist) as Arc<dyn Fn(&Library) -> bool + Send + Sync>));
        });
    }

    fn person(jellyfin: &Jellyfin) -> String {
        format!("{}|{}", jellyfin.session.server, jellyfin.session.user_id)
    }

    fn keep_tracks(&self, show: &str, remembered: Remembered) {
        let Ok(jellyfin) = self.jellyfin() else { return };
        let key = format!("{}|{show}", Self::person(&jellyfin));
        self.change(|saved| if remembered.is_empty() { drop(saved.shows.remove(&key)) } else { drop(saved.shows.insert(key, remembered)) });
    }

    fn tracks_of(&self, jellyfin: &Jellyfin, title: &Title) -> Option<Remembered> {
        let key = format!("{}|{}", Self::person(jellyfin), title.show_id.as_ref()?);
        lock(&self.saved).data.shows.get(&key).cloned()
    }

    fn shelf(&self, jellyfin: &Jellyfin) -> Shelf {
        lock(&self.saved).data.shelves.get(&Self::person(jellyfin)).cloned().unwrap_or_default()
    }

    /// Kept between calls, because every part of the home screen needs them.
    fn libraries(&self, jellyfin: &Jellyfin, again: bool) -> Result<Vec<Library>> {
        if let Some(known) = lock(&self.libraries).clone().filter(|_| !again) {
            return Ok(known);
        }
        let libraries = jellyfin.libraries()?;
        // Someone else may have signed in while this waited.
        if self.jellyfin().is_ok_and(|now| Self::person(&now) == Self::person(jellyfin)) {
            *lock(&self.libraries) = Some(libraries.clone());
            if lock(&self.saved).data.libraries != libraries {
                self.change(|saved| saved.libraries = libraries.clone());
            }
        }
        Ok(libraries)
    }

    /// Where to start. The server's own answer after everything waiting has reached it, never a card that may be old.
    fn position(&self, jellyfin: &Jellyfin, title: &Title, from_start: bool) -> i64 {
        // Also when starting over, or an older position that's on its way could land after the new one.
        self.outbox.flush(jellyfin);
        if from_start {
            return 0;
        }
        // Still waiting means the server is down or busy, and this PC knows better.
        self.outbox.place_of(jellyfin, &title.id).unwrap_or_else(|| jellyfin.title(&title.id).map_or(title.resume_ms, |now| now.resume_ms))
    }

    fn play(&self, title: &Title, from_start: bool, picks: Picks, ask: Option<u64>) -> Result<()> {
        let result = self.try_play(title, from_start, picks, ask);
        if let (Err(error), Some(player)) = (&result, self.playback()) {
            player.never_started(&error.message);
        }
        result
    }

    fn try_play(&self, title: &Title, from_start: bool, picks: Picks, ask: Option<u64>) -> Result<()> {
        let player = self.player()?;
        let ask = ask.unwrap_or_else(|| player.ask());
        let _one = lock(&self.starting);
        let jellyfin = self.jellyfin()?;
        if !player.is_latest(ask) {
            return Ok(()); // Something else was chosen while this waited.
        }
        // Whatever was playing goes first, so playing the same title again carries on from where it really was.
        player.make_way();
        let started = self.start(player, &jellyfin, title, from_start, picks, ask);
        if !matches!(started, Ok(true)) {
            self.nothing_plays(); // The last one is gone, and this one never came.
        }
        started.map(drop)
    }

    /// Gives back whether it's playing. It isn't when something else was chosen in the meantime.
    fn start(&self, player: &Playback, jellyfin: &Arc<Jellyfin>, title: &Title, from_start: bool, picks: Picks, ask: u64) -> Result<bool> {
        self.reporter.settle(Duration::from_secs(3));
        let (position, info, library) = std::thread::scope(|scope| {
            let info = scope.spawn(|| jellyfin.play_info(&title.id));
            let library = scope.spawn(|| jellyfin.library_of(title).ok().flatten());
            let position = self.position(jellyfin, title, from_start);
            (position, info.join(), library.join().unwrap_or_default())
        });
        let info = info.unwrap_or_else(|_| Err(Friendly::new("Something went wrong. Try again.")))?;
        let settings = self.settings();
        let languages = settings.library(library.as_ref()).languages;
        let mut remembered = self.tracks_of(jellyfin, title).unwrap_or_default();
        let chosen = choose(&info.tracks, &languages, Some(&remembered), &picks);
        if let Some(show) = title.show_id.as_ref().filter(|_| title.kind == Kind::Episode && picks != Picks::default()) {
            // Playing something with tracks picked on its page makes them stick.
            if picks.audio.is_some() {
                remember(&mut remembered, &info.tracks, &languages, TrackKind::Audio, chosen.audio.as_ref());
            }
            if picks.subtitles.is_some() {
                remember(&mut remembered, &info.tracks, &languages, TrackKind::Subtitles, chosen.subtitles.as_ref());
            }
            self.keep_tracks(show, remembered.clone());
        }
        let person = Self::person(jellyfin);
        if self.shelf(jellyfin).hidden.contains_key(title.group()) {
            self.change(|saved| saved.shelves.entry(person).or_default().hidden.remove(title.group()));
        }
        if !player.is_latest(ask) {
            return Ok(false);
        }
        player.play(Start { title: title.clone(), info, chosen, languages, remembered, jellyfin: jellyfin.clone(), start_ms: position, subtitle_scale: settings.subtitle_scale() }).map(|()| true)
    }

    /// Saves your place before Serenity goes.
    pub fn close(&self) {
        if let Some(player) = self.playback() {
            player.stop();
        }
        self.reporter.settle(Duration::from_secs(4));
        self.nothing_plays();
    }

    /// What to open now that this one is closing, if someone asked for that.
    pub fn opens_next(&self) -> Option<PathBuf> {
        self.updates.program().filter(|_| self.restart.load(Ordering::Acquire))
    }

    fn clear_art(&self) {
        let _ = std::fs::remove_dir_all(self.setup.cache.join("art"));
    }

    /// A picture by its name, from disk when it was seen before. Its tag changes whenever the artwork does.
    pub fn picture(&self, name: &str, width: u32) -> Option<Vec<u8>> {
        self.find_picture(name, width).map(|(bytes, _)| bytes)
    }

    fn picture_on_disk(&self, name: &str, width: u32) -> Option<PathBuf> {
        self.find_picture(name, width).map(|(_, file)| file).filter(|file| file.exists())
    }

    fn find_picture(&self, name: &str, width: u32) -> Option<(Vec<u8>, PathBuf)> {
        let format = if name.contains("/Logo/") { "Png" } else { "Jpg" };
        let path = art::path(name, width, format)?;
        let jellyfin = self.jellyfin().ok()?;
        let hash = Sha256::digest(format!("{}{path}", jellyfin.session.server));
        let folder = self.setup.cache.join("art").join(format!("{:02x}", hash[0]));
        let file = folder.join(hash.iter().skip(1).take(15).map(|byte| format!("{byte:02x}")).collect::<String>());
        if let Ok(bytes) = std::fs::read(&file) {
            return Some((bytes, file));
        }
        let bytes = jellyfin.picture(&path).ok()?;
        let new = file.with_extension(random_id());
        let _ = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&new, &bytes)).and_then(|()| std::fs::rename(&new, &file));
        Some((bytes, file))
    }

    fn account(jellyfin: &Jellyfin) -> Value {
        let Session { server, server_name, user_name, .. } = &jellyfin.session;
        json!({ "server": server, "serverName": server_name, "userName": user_name })
    }

    fn change_shelf(&self, args: &Value) -> Result<Value> {
        let jellyfin = self.jellyfin()?;
        let (id, action, name): (String, String, String) = (arg(args, "id")?, arg(args, "action")?, arg(args, "name").unwrap_or_default());
        self.change(|saved| {
            let shelf = saved.shelves.entry(Self::person(&jellyfin)).or_default();
            match action.as_str() {
                "hide" => drop(shelf.hidden.insert(id, Hidden { at: now_ms(), name })),
                "show" => drop(shelf.hidden.remove(&id)),
                "pin" => {
                    shelf.pinned.retain(|each| *each != id);
                    shelf.pinned.insert(0, id);
                }
                "unpin" => shelf.pinned.retain(|each| *each != id),
                _ => {}
            }
        });
        Ok(Value::Null)
    }

    pub fn call(&self, method: &str, args: &Value) -> Result<Value> {
        match method {
            "account" => Ok(self.jellyfin().map_or(Value::Null, |jellyfin| Self::account(&jellyfin))),
            // Fills in the sign-in page, when it's only the password that's missing.
            "last-account" => value(lock(&self.saved).data.session.as_ref().map(|session| json!({ "server": session.server, "user": session.user_name }))),
            "problems" => value(std::mem::take(&mut *lock(&self.problems))),
            "sign-in" => {
                self.remembered();
                let install_id = lock(&self.saved).data.install_id.clone();
                let jellyfin = Jellyfin::sign_in(&arg::<String>(args, "server")?, &arg::<String>(args, "user")?, &arg::<String>(args, "password")?, &install_id, self.http.clone())?;
                let stored = self.vault.set("jellyfin", &jellyfin.session.token);
                if !stored {
                    let place = if cfg!(windows) { "Windows Credential Manager, and it didn’t answer" } else { "KWallet or GNOME Keyring, and neither one answered" };
                    (self.emit)("warning", json!({ "message": format!("Serenity will ask you to sign in again next time. It only saves sign-ins in {place}.") }));
                }
                self.change(|saved| (saved.session, saved.unstored, saved.libraries) = (Some(jellyfin.session.clone()), !stored, Vec::new()));
                *lock(&self.libraries) = None;
                let account = Self::account(&jellyfin);
                *lock(&self.jellyfin) = Some(Arc::new(jellyfin));
                self.sync_anilist();
                Ok(account)
            }
            "sign-out" => {
                self.remembered();
                if let Some(player) = self.playback() {
                    player.stop();
                }
                self.reporter.settle(Duration::from_secs(3));
                let jellyfin = lock(&self.jellyfin).take();
                self.vault.forget("jellyfin");
                self.change(|saved| (saved.session, saved.libraries) = (None, Vec::new()));
                *lock(&self.libraries) = None;
                self.clear_art();
                if let Some(jellyfin) = jellyfin {
                    let _ = jellyfin.sign_out(); // Signing out works even when the server is off.
                }
                Ok(Value::Null)
            }
            "settings" => {
                let libraries = self.jellyfin().ok().and_then(|jellyfin| self.libraries(&jellyfin, args["again"] == true).ok()).or_else(|| lock(&self.libraries).clone());
                value(self.settings().tidy(libraries.as_deref()))
            }
            "save-settings" => {
                let settings = arg::<Settings>(args, "settings")?.tidy(None);
                if let Some(player) = self.playback() {
                    let _ = player.mpv.set("volume", &settings.volume.to_string());
                }
                if !settings.discord {
                    self.discord.update(None);
                }
                self.change(|saved| saved.settings = settings);
                self.sync_anilist();
                Ok(Value::Null)
            }
            "window" => Ok(lock(&self.saved).data.window.clone()),
            "save-window" => {
                self.change(|saved| saved.window = args.clone());
                Ok(Value::Null)
            }

            "watching" => {
                let jellyfin = self.jellyfin()?;
                self.outbox.flush(&jellyfin); // So the cards have the right positions.
                let all = home::continue_watching(&jellyfin)?;
                // The media bar's Resume still knows about hidden ones.
                Ok(json!({ "shown": home::arrange(&all, &self.shelf(&jellyfin)), "all": all }))
            }
            "shelf" => {
                let mut titles = self.jellyfin()?.newest(&arg::<String>(args, "id")?)?;
                titles.truncate(20);
                value(titles)
            }
            "featured" => {
                let jellyfin = self.jellyfin()?;
                let settings = self.settings().tidy(Some(&self.libraries(&jellyfin, false)?));
                value(home::featured(&jellyfin, &settings.libraries, &settings.source)?)
            }
            "suggest" => {
                let jellyfin = self.jellyfin()?;
                let settings = self.settings().tidy(Some(&self.libraries(&jellyfin, false)?));
                value(home::suggest(&jellyfin, &settings.libraries, args["minutes"].as_i64().unwrap_or(0).clamp(0, 1000), &arg(args, "among").unwrap_or_default())?)
            }
            "all-collections" => value(self.jellyfin()?.all_collections()?),
            "change-shelf" => self.change_shelf(args),
            "hidden" => {
                let mut hidden: Vec<(String, Hidden)> = self.shelf(&*self.jellyfin()?).hidden.into_iter().collect();
                hidden.sort_by_key(|(_, hidden)| std::cmp::Reverse(hidden.at));
                Ok(hidden.into_iter().map(|(id, hidden)| json!({ "id": id, "name": hidden.name })).collect())
            }

            "browse" => {
                let library: Option<String> = arg(args, "library")?;
                let genre: Option<String> = arg(args, "genre")?;
                let (titles, total) = self.jellyfin()?.browse(library.as_deref(), &arg::<Sort>(args, "sort")?, genre.as_deref(), args["unwatched"] == true, args["start"].as_i64().unwrap_or(0))?;
                Ok(json!({ "titles": titles, "total": total }))
            }
            "genres" => value(self.jellyfin()?.genres(args["library"].as_str())?),
            "search" => value(self.jellyfin()?.search(&arg::<String>(args, "term")?)?),
            "details" => {
                let jellyfin = self.jellyfin()?;
                let details = jellyfin.details(&arg::<String>(args, "id")?)?;
                let remembered = details.next.as_ref().and_then(|next| self.tracks_of(&jellyfin, next));
                let languages = self.settings().library(details.library.as_ref()).languages;
                let chosen = details.file.as_ref().map(|file| choose(&file.tracks, &languages, remembered.as_ref(), &Picks::default())).unwrap_or_default();
                let mut answer = value(&details)?;
                answer["remembered"] = json!(remembered.is_some());
                answer["languages"] = value(languages)?;
                answer["audioIndex"] = json!(chosen.audio.map(|track| track.index));
                answer["subtitlesIndex"] = json!(chosen.subtitles.map_or(-1, |track| track.index));
                Ok(answer)
            }
            "similar" => value(self.jellyfin()?.similar(&arg::<String>(args, "id")?)?),
            "collections" => value(self.jellyfin()?.collections(&arg::<String>(args, "id")?)?),
            "forget-tracks" => {
                self.keep_tracks(&arg::<String>(args, "show")?, Remembered::default());
                Ok(Value::Null)
            }
            "set-watched" => {
                self.jellyfin()?.set_watched(&arg::<String>(args, "id")?, args["watched"] == true)?;
                Ok(Value::Null)
            }
            "shade" => {
                let picture = self.picture(&arg::<String>(args, "image")?, 64);
                Ok(json!(picture.as_deref().and_then(shade_of_file)))
            }

            "play" => {
                let mut title: Title = arg(args, "title")?;
                if title.kind == Kind::Series {
                    let next = crate::follow::up_next(&self.jellyfin()?.episodes(&title.id)?);
                    title = next.ok_or_else(|| Friendly::new(format!("{} has no episodes yet.", title.name)))?;
                }
                let picks = arg(args, "picks").unwrap_or_default();
                self.play(&title, args["fromStart"] == true, picks, None)?;
                Ok(Value::Null)
            }
            "stop" => {
                self.player()?.stop();
                self.nothing_plays(); // Between two episodes there's nothing to stop, but the last one still shows.
                Ok(Value::Null)
            }
            "next" => {
                self.player()?.next();
                Ok(Value::Null)
            }
            "skip" => {
                self.player()?.skip();
                Ok(Value::Null)
            }
            "hold" => {
                let _ = self.player()?.mpv.set("pause", "yes");
                Ok(Value::Null)
            }
            "pause" => {
                let mpv = &self.player()?.mpv;
                let _ = mpv.command(&["cycle", "pause"]);
                Ok(Value::Null)
            }
            "seek" => {
                // Exact when it's a jump by hand, quick while dragging.
                let how = if args["by"].is_number() { "relative+exact" } else if args["quick"] == true { "absolute+keyframes" } else { "absolute+exact" };
                let seconds = args["by"].as_f64().or(args["to"].as_f64()).unwrap_or(0.0) / 1000.0;
                let _ = self.player()?.mpv.command(&["seek", &format!("{seconds:.3}"), how]);
                Ok(Value::Null)
            }
            "volume" => {
                self.set_volume(args["level"].as_f64().unwrap_or(100.0).clamp(0.0, 100.0), args["muted"] == true, args["keep"] == true);
                Ok(Value::Null)
            }
            "pick-track" => {
                let kind = if args["kind"] == "audio" { TrackKind::Audio } else { TrackKind::Subtitles };
                self.player()?.pick(kind, args["index"].as_i64().unwrap_or(-1));
                Ok(Value::Null)
            }
            "episodes" => value(self.jellyfin()?.episodes(&arg::<String>(args, "show")?)?),
            "diagnostics" => Ok(self.player()?.diagnostics()),

            "anilist" => Ok(self.anilist.status()),
            "anilist-url" => Ok(json!(APPROVE_URL)),
            "connect-anilist" => {
                let name = self.anilist.connect(&arg::<String>(args, "code")?)?;
                self.sync_anilist();
                Ok(json!(name))
            }
            "disconnect-anilist" => {
                self.anilist.disconnect();
                Ok(Value::Null)
            }
            "updates" => Ok(self.updates.status()),
            "check-updates" => {
                self.updates.check(args["install"] == true || self.settings().updates);
                Ok(self.updates.status())
            }
            "restart" => {
                self.restart.store(true, Ordering::Release);
                Ok(Value::Null)
            }
            // How far opening has come, to see what's slow.
            "opened" => {
                if std::env::var_os("SERENITY_TIMES").is_some() {
                    eprintln!("{:>6} ms  {}", self.opened.elapsed().as_millis(), args["what"].as_str().unwrap_or_default());
                }
                Ok(Value::Null)
            }
            "about" => Ok(json!({ "version": env!("CARGO_PKG_VERSION"), "mpv": self.playback().and_then(|player| player.mpv.get("mpv-version")) })),
            "clear-art" => {
                self.clear_art();
                Ok(Value::Null)
            }
            _ => Err(Friendly::new("Serenity doesn’t know how to do that.")),
        }
    }
}
