//! Tells the desktop what's playing, so media keys and its playback controls work. On Linux that's MPRIS, over D-Bus.
//! On Windows it's the system media controls, which show up next to the volume.
//! Serenity is only there while something plays, so the keys go to other players the rest of the time.
use crate::types::{Kind, Title};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq)]
pub struct Now {
    pub item: Title,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub paused: bool,
    pub has_next: bool,
}

/// What someone pressed outside Serenity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Press {
    PlayPause,
    Play,
    Pause,
    Stop,
    Next,
    SeekBy(i64),
    SeekTo(i64),
    /// Out of 100.
    Volume(f64),
    Raise,
    Quit,
}

pub type OnPress = Arc<dyn Fn(Press) + Send + Sync>;
/// A picture that's already on this PC. The desktop never gets the server's address.
pub type FindPicture = Arc<dyn Fn(&Title) -> Option<PathBuf> + Send + Sync>;

enum Update {
    Now(Option<Box<Now>>),
    Position(i64),
    /// Not used by Windows, which has a volume of its own for every app.
    #[cfg_attr(windows, allow(dead_code))]
    Volume(f64),
    /// For this title, once it has loaded.
    Picture(String, PathBuf),
}

pub struct Media {
    updates: Sender<Update>,
}

impl Media {
    pub fn new(press: OnPress, find_picture: FindPicture, volume: f64) -> Self {
        let (updates, inbox) = channel();
        let back = updates.clone();
        #[cfg(target_os = "linux")]
        use mpris::work;
        #[cfg(windows)]
        use system_controls::work;
        std::thread::Builder::new().name("media keys".into()).spawn(move || work(&inbox, &back, press, &find_picture, volume)).expect("a thread");
        Self { updates }
    }
    /// None once nothing plays anymore.
    pub fn update(&self, now: Option<Now>) {
        let _ = self.updates.send(Update::Now(now.map(Box::new)));
    }
    pub fn position(&self, ms: i64) {
        let _ = self.updates.send(Update::Position(ms));
    }
    /// Out of 100.
    pub fn volume(&self, level: f64) {
        let _ = self.updates.send(Update::Volume(level));
    }
}

/// Finds a picture for this title without holding up the rest.
fn look_for_picture(item: &Title, find_picture: &FindPicture, back: &Sender<Update>) {
    let (back, find_picture, item) = (back.clone(), find_picture.clone(), item.clone());
    std::thread::spawn(move || {
        if let Some(picture) = find_picture(&item) {
            let _ = back.send(Update::Picture(item.id, picture));
        }
    });
}

/// Keeps the new position. Gives back whether that was a jump, because time simply passing isn't one.
fn moved(now: Option<&mut Now>, heard: &mut Instant, ms: i64) -> bool {
    let elapsed = heard.elapsed().as_millis() as i64;
    *heard = Instant::now();
    now.is_some_and(|now| {
        let moved = ms - now.position_ms;
        now.position_ms = ms;
        moved < -500 || moved > elapsed + 1500
    })
}

/// The title, and what goes next to it.
fn names(item: &Title) -> (String, Option<String>) {
    if item.kind != Kind::Episode {
        return (item.text(), None);
    }
    let place = item.season.zip(item.episode).map(|(season, episode)| format!("S{season} E{episode}: ")).unwrap_or_default();
    (format!("{place}{}", item.name), Some(item.show.clone()))
}

#[cfg(target_os = "linux")]
mod mpris {
    use super::*;
    use crate::lock;
    use dbus::arg::{PropMap, RefArg, Variant};
    use dbus::blocking::LocalConnection;
    use dbus::blocking::stdintf::org_freedesktop_dbus::PropertiesPropertiesChanged;
    use dbus::channel::{MatchingReceiver, Sender as _};
    use dbus::message::{MatchRule, SignalArgs};
    use dbus::{Message, Path};
    use dbus_crossroads::{Crossroads, IfaceBuilder, MethodErr};
    use std::sync::Mutex;
    use std::sync::mpsc::RecvTimeoutError;

    const NAME: &str = "org.mpris.MediaPlayer2.serenity";
    const PLACE: &str = "/org/mpris/MediaPlayer2";
    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

    struct State {
        now: Option<Now>,
        /// When the position was last heard.
        heard: Instant,
        volume: f64,
        picture: Option<(String, PathBuf)>,
        press: OnPress,
    }

    pub fn work(inbox: &Receiver<Update>, back: &Sender<Update>, press: OnPress, find_picture: &FindPicture, volume: f64) {
        let state = &Arc::new(Mutex::new(State { now: None, heard: Instant::now(), volume, picture: None, press }));
        let mut line: Option<LocalConnection> = None;
        loop {
            // Presses arrive while the line is open. Without one, there's only this side to wait for.
            let update = if let Some(open) = &line {
                if open.process(Duration::from_millis(100)).is_err() {
                    line = None; // The desktop's bus is gone, such as when logging out.
                }
                inbox.try_recv().ok()
            } else {
                match inbox.recv_timeout(Duration::from_secs(60)) {
                    Err(RecvTimeoutError::Disconnected) => return,
                    update => update.ok(),
                }
            };
            for update in update.into_iter().chain(inbox.try_iter()) {
                match update {
                    Update::Now(None) => {
                        lock(state).now = None;
                        line = None; // Closing the line also gives up the name.
                    }
                    Update::Now(Some(now)) => {
                        let (new, changes) = {
                            let mut state = lock(state);
                            let before = changing(&state);
                            let new = state.now.as_ref().is_none_or(|old| old.item.id != now.item.id);
                            state.heard = Instant::now();
                            state.now = Some(*now.clone());
                            (new, before.into_iter().zip(changing(&state)).filter(|(old, new)| old.1 != new.1).map(|(_, new)| new.0).collect::<Vec<_>>())
                        };
                        if new {
                            look_for_picture(&now.item, find_picture, back);
                        }
                        match &line {
                            Some(line) => tell(line, state, &changes),
                            None => line = open(state).ok(),
                        }
                    }
                    Update::Position(ms) => {
                        let jumped = {
                            let mut state = lock(state);
                            let State { now, heard, .. } = &mut *state;
                            moved(now.as_mut(), heard, ms)
                        };
                        if let Some(line) = line.as_ref().filter(|_| jumped) {
                            let _ = line.send(Message::new_signal(PLACE, PLAYER, "Seeked").expect("valid names").append1(ms * 1000));
                        }
                    }
                    Update::Volume(level) => {
                        lock(state).volume = level;
                        if let Some(line) = &line {
                            tell(line, state, &["Volume"]);
                        }
                    }
                    Update::Picture(id, picture) => {
                        // A slow one for the last title mustn't take the place of this one's.
                        let wanted = {
                            let mut state = lock(state);
                            let wanted = state.now.as_ref().is_some_and(|now| now.item.id == id);
                            if wanted {
                                state.picture = Some((id, picture));
                            }
                            wanted
                        };
                        if let Some(line) = line.as_ref().filter(|_| wanted) {
                            tell(line, state, &["Metadata"]);
                        }
                    }
                }
            }
        }
    }

    /// The properties that change while playing, in a form that's easy to compare.
    fn changing(state: &State) -> [(&'static str, String); 3] {
        let now = state.now.as_ref();
        [("PlaybackStatus", status(state).into()), ("Metadata", now.map(|now| format!("{} {}", now.item.id, now.duration_ms)).unwrap_or_default()), ("CanGoNext", now.is_some_and(|now| now.has_next).to_string())]
    }

    fn status(state: &State) -> &'static str {
        match &state.now {
            Some(now) if now.paused => "Paused",
            Some(_) => "Playing",
            None => "Stopped",
        }
    }

    fn track(state: &State) -> Path<'static> {
        let id: String = state.now.as_ref().map(|now| now.item.id.chars().filter(char::is_ascii_alphanumeric).collect()).unwrap_or_default();
        Path::new(format!("/serenity/title/{id}")).unwrap_or_else(|_| Path::from("/org/mpris/MediaPlayer2/TrackList/NoTrack"))
    }

    fn metadata(state: &State) -> PropMap {
        let mut all = PropMap::new();
        let mut add = |name: &str, value: Box<dyn RefArg>| drop(all.insert(name.into(), Variant(value)));
        add("mpris:trackid", Box::new(track(state)));
        let Some(now) = &state.now else { return all };
        let item = &now.item;
        add("mpris:length", Box::new(now.duration_ms * 1000));
        let (title, beside) = names(item);
        add("xesam:title", Box::new(title));
        if let Some(show) = beside {
            // Desktops show this one next to the title.
            add("xesam:artist", Box::new(vec![show]));
        }
        if let Some((_, picture)) = state.picture.as_ref().filter(|(id, _)| *id == item.id) {
            add("mpris:artUrl", Box::new(address(picture)));
        }
        all
    }

    fn address(path: &std::path::Path) -> String {
        use std::os::unix::ffi::OsStrExt;
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte);
        path.as_os_str().as_bytes().iter().fold("file://".to_string(), |all, byte| if plain(*byte) { all + &char::from(*byte).to_string() } else { format!("{all}%{byte:02X}") })
    }

    fn tell(line: &LocalConnection, state: &Mutex<State>, names: &[&str]) {
        if names.is_empty() {
            return;
        }
        let state = lock(state);
        let value = |name: &str| -> Box<dyn RefArg> {
            match name {
                "PlaybackStatus" => Box::new(status(&state).to_string()),
                "Metadata" => Box::new(metadata(&state)),
                "Volume" => Box::new(state.volume / 100.0),
                _ => Box::new(state.now.as_ref().is_some_and(|now| now.has_next)),
            }
        };
        let changed = names.iter().map(|name| (name.to_string(), Variant(value(name)))).collect();
        let _ = line.send(PropertiesPropertiesChanged { interface_name: PLAYER.into(), changed_properties: changed, invalidated_properties: Vec::new() }.to_emit_message(&PLACE.into()));
    }

    type Shared = Arc<Mutex<State>>;

    fn press(shared: &Shared, what: Press) {
        // Not while holding on to it, because the answer can change it.
        let press = lock(shared).press.clone();
        press(what);
    }

    fn open(state: &Shared) -> Result<LocalConnection, dbus::Error> {
        let line = LocalConnection::new_session()?;
        let mut all = Crossroads::new();
        let root = all.register("org.mpris.MediaPlayer2", |b: &mut IfaceBuilder<Shared>| {
            for (name, what) in [("Raise", Press::Raise), ("Quit", Press::Quit)] {
                b.method(name, (), (), move |_, shared, (): ()| {
                    press(shared, what);
                    Ok(())
                });
            }
            b.property("CanRaise").get(|_, _| Ok(true));
            b.property("CanQuit").get(|_, _| Ok(true));
            b.property("HasTrackList").get(|_, _| Ok(false));
            b.property("Identity").get(|_, _| Ok("Serenity".to_string()));
            b.property("DesktopEntry").get(|_, _| Ok("serenity-rust".to_string()));
            b.property("SupportedUriSchemes").get(|_, _| Ok(Vec::<String>::new()));
            b.property("SupportedMimeTypes").get(|_, _| Ok(Vec::<String>::new()));
        });
        let player = all.register(PLAYER, |b: &mut IfaceBuilder<Shared>| {
            for (name, what) in [("PlayPause", Press::PlayPause), ("Play", Press::Play), ("Pause", Press::Pause), ("Stop", Press::Stop), ("Next", Press::Next)] {
                b.method(name, (), (), move |_, shared, (): ()| {
                    press(shared, what);
                    Ok(())
                });
            }
            b.method("Previous", (), (), |_, _, (): ()| Ok(()));
            b.method("Seek", ("Offset",), (), |_, shared, (offset,): (i64,)| {
                press(shared, Press::SeekBy(offset / 1000));
                Ok(())
            });
            b.method("SetPosition", ("TrackId", "Position"), (), |_, shared, (id, position): (Path<'static>, i64)| {
                let ms = position / 1000;
                // Anything meant for another title, or outside this one, is ignored.
                let fits = {
                    let state = lock(shared);
                    id == track(&state) && state.now.as_ref().is_some_and(|now| (0..=now.duration_ms).contains(&ms))
                };
                if fits {
                    press(shared, Press::SeekTo(ms));
                }
                Ok(())
            });
            b.method("OpenUri", ("Uri",), (), |_, _, (_,): (String,)| Err::<(), _>(MethodErr::failed("Serenity only plays from its own library")));
            b.signal::<(i64,), _>("Seeked", ("Position",));
            b.property("PlaybackStatus").get(|_, shared| Ok(status(&lock(shared)).to_string()));
            b.property("Metadata").get(|_, shared| Ok(metadata(&lock(shared))));
            b.property("Position").get(|_, shared| Ok(lock(shared).now.as_ref().map_or(0, |now| now.position_ms * 1000)));
            b.property("Volume").get(|_, shared| Ok(lock(shared).volume / 100.0)).set(|_, shared, level: f64| {
                press(shared, Press::Volume((level * 100.0).clamp(0.0, 100.0)));
                Ok(None) // Announced once it has really changed.
            });
            b.property("CanGoNext").get(|_, shared| Ok(lock(shared).now.as_ref().is_some_and(|now| now.has_next)));
            for name in ["CanPlay", "CanPause", "CanSeek", "CanControl"] {
                b.property(name).get(|_, _| Ok(true));
            }
            b.property("CanGoPrevious").get(|_, _| Ok(false));
            for name in ["Rate", "MinimumRate", "MaximumRate"] {
                b.property(name).get(|_, _| Ok(1.0));
            }
        });
        all.insert(PLACE, &[root, player], state.clone());
        line.start_receive(MatchRule::new_method_call(), Box::new(move |message, line| {
            let _ = all.handle_message(message, line);
            true
        }));
        // A second Serenity gets a name of its own, as the standard asks.
        if line.request_name(NAME, false, false, true)? != dbus::blocking::stdintf::org_freedesktop_dbus::RequestNameReply::PrimaryOwner {
            line.request_name(format!("{NAME}.instance{}", std::process::id()), false, false, true)?;
        }
        Ok(line)
    }
}

#[cfg(windows)]
mod system_controls {
    use super::*;
    use windows::Foundation::{TimeSpan, TypedEventHandler};
    use windows::Media::Playback::MediaPlayer;
    use windows::Media::{MediaPlaybackStatus, MediaPlaybackType, PlaybackPositionChangeRequestedEventArgs, SystemMediaTransportControls as Controls, SystemMediaTransportControlsButton as Button, SystemMediaTransportControlsButtonPressedEventArgs, SystemMediaTransportControlsTimelineProperties};
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream, RandomAccessStreamReference};
    use windows::core::{HSTRING, Result};

    /// Windows shows the position it last heard, so it has to hear it now and then.
    const TELL_EVERY: Duration = Duration::from_secs(4);

    pub fn work(inbox: &Receiver<Update>, back: &Sender<Update>, press: OnPress, find_picture: &FindPicture, _volume: f64) {
        // Made when something first plays, because opening Serenity shouldn't wait for it.
        let mut open: Option<(MediaPlayer, Controls)> = None;
        let mut now: Option<Now> = None;
        let (mut heard, mut told) = (Instant::now(), Instant::now());
        for update in inbox {
            if open.is_none() && matches!(update, Update::Now(Some(_))) {
                open = connect(&press).ok();
            }
            let Some((_, controls)) = &open else { continue };
            // Playback is fine without any of this, so a problem here stays here.
            let _ = match update {
                Update::Now(None) => {
                    now = None;
                    hide(controls)
                }
                Update::Now(Some(new)) => {
                    let other = now.as_ref().is_none_or(|old| old.item.id != new.item.id);
                    if other {
                        look_for_picture(&new.item, find_picture, back);
                    }
                    (heard, told) = (Instant::now(), Instant::now());
                    show(controls, now.insert(*new), other)
                }
                Update::Position(ms) => {
                    let jumped = moved(now.as_mut(), &mut heard, ms);
                    match &now {
                        Some(now) if jumped || told.elapsed() >= TELL_EVERY => {
                            told = Instant::now();
                            place(controls, now)
                        }
                        _ => Ok(()),
                    }
                }
                // A slow one for the last title mustn't take the place of this one's.
                Update::Picture(id, picture) if now.as_ref().is_some_and(|now| now.item.id == id) => std::fs::read(picture).map_or(Ok(()), |picture| dress(controls, &picture)),
                Update::Picture(..) | Update::Volume(_) => Ok(()),
            };
        }
    }

    /// The controls normally belong to a window. A player that never plays anything has some too, and it only has to stay around.
    fn connect(press: &OnPress) -> Result<(MediaPlayer, Controls)> {
        let player = MediaPlayer::new()?;
        player.CommandManager()?.SetIsEnabled(false)?;
        let controls = player.SystemMediaTransportControls()?;
        let button = press.clone();
        controls.ButtonPressed(&TypedEventHandler::<Controls, SystemMediaTransportControlsButtonPressedEventArgs>::new(move |_, pressed| {
            match pressed.ok()?.Button()? {
                Button::Play => button(Press::Play),
                Button::Pause => button(Press::Pause),
                Button::Stop => button(Press::Stop),
                Button::Next => button(Press::Next),
                _ => {}
            }
            Ok(())
        }))?;
        let seek = press.clone();
        controls.PlaybackPositionChangeRequested(&TypedEventHandler::<Controls, PlaybackPositionChangeRequestedEventArgs>::new(move |_, asked| {
            seek(Press::SeekTo(asked.ok()?.RequestedPlaybackPosition()?.ticks() / TimeSpan::TICKS_PER_MILLISECOND));
            Ok(())
        }))?;
        controls.SetIsPlayEnabled(true)?;
        controls.SetIsPauseEnabled(true)?;
        controls.SetIsStopEnabled(true)?;
        Ok((player, controls))
    }

    fn show(controls: &Controls, now: &Now, other: bool) -> Result<()> {
        if other {
            let display = controls.DisplayUpdater()?;
            display.ClearAll()?;
            // Not "video", because Windows only shows a second line for music.
            display.SetType(MediaPlaybackType::Music)?;
            let (title, beside) = names(&now.item);
            display.MusicProperties()?.SetTitle(&HSTRING::from(title))?;
            display.MusicProperties()?.SetArtist(&HSTRING::from(beside.unwrap_or_default()))?;
            display.Update()?;
        }
        controls.SetIsNextEnabled(now.has_next)?;
        controls.SetPlaybackStatus(if now.paused { MediaPlaybackStatus::Paused } else { MediaPlaybackStatus::Playing })?;
        controls.SetIsEnabled(true)?;
        place(controls, now)
    }

    fn place(controls: &Controls, now: &Now) -> Result<()> {
        let line = SystemMediaTransportControlsTimelineProperties::new()?;
        let end = TimeSpan::from_millis(now.duration_ms);
        line.SetEndTime(end)?;
        line.SetMaxSeekTime(end)?;
        line.SetPosition(TimeSpan::from_millis(now.position_ms.clamp(0, now.duration_ms.max(0))))?;
        controls.UpdateTimelineProperties(&line)
    }

    /// Gives Windows the picture itself, and not where it is.
    fn dress(controls: &Controls, picture: &[u8]) -> Result<()> {
        let (stream, writer) = (InMemoryRandomAccessStream::new()?, DataWriter::new()?);
        writer.WriteBytes(picture)?;
        stream.WriteAsync(&writer.DetachBuffer()?)?.join()?;
        stream.Seek(0)?;
        let display = controls.DisplayUpdater()?;
        display.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
        display.Update()
    }

    fn hide(controls: &Controls) -> Result<()> {
        controls.SetPlaybackStatus(MediaPlaybackStatus::Closed)?;
        let display = controls.DisplayUpdater()?;
        display.ClearAll()?;
        display.Update()?;
        controls.SetIsEnabled(false)
    }
}
