//! Media keys and the desktop's playback controls, over a D-Bus of its own. In a process of its own too, because that's where the bus is found.
#![cfg(target_os = "linux")]
mod common;
use common::{Fake, TOKEN};
use dbus::arg::{PropMap, RefArg, prop_cast};
use dbus::blocking::stdintf::org_freedesktop_dbus::Properties;
use dbus::blocking::{Connection, Proxy};
use dbus::{Message, Path};
use serde_json::{Value, json};
use serenity_core::api::{App, Setup, Store};
use serenity_core::media::{Media, Now};
use serenity_core::types::Title;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NAME: &str = "org.mpris.MediaPlayer2.serenity";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

fn until<T>(what: &str, check: impl Fn() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(Instant::now() < deadline, "still waiting: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Goes away with the test, also when that fails.
struct Bus(Child);
impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn the_desktop_sees_and_controls_what_plays() {
    let mut bus = Bus(Command::new("dbus-daemon").args(["--session", "--nofork", "--print-address=1"]).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().expect("dbus-daemon"));
    let mut address = String::new();
    BufReader::new(bus.0.stdout.take().unwrap()).read_line(&mut address).unwrap();
    // Safe because nothing else is running in this process yet.
    unsafe { std::env::set_var("DBUS_SESSION_BUS_ADDRESS", address.trim()) };

    let server = Fake::start();
    let data = std::env::temp_dir().join(format!("serenity-media-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let events = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
    let seen = events.clone();
    let app = App::open(
        Setup { cache: data.join("cache"), data, mpv_options: vec![("vo", "null"), ("ao", "null")], mpv_log: None, store: Store::Missing, report_every: Duration::from_secs(1), media_keys: true, updates: None },
        Arc::new(move |name, details| seen.lock().unwrap().push((name.into(), details))),
    );
    let heard = |name: &str| events.lock().unwrap().iter().rev().find(|(each, _)| each == name).map(|(_, details)| details.clone());
    app.start_player().unwrap();
    app.playback().unwrap().surface_ready();
    app.call("sign-in", &json!({ "server": server.url, "user": "james", "password": "right" })).unwrap();

    let desk = Connection::new_session().unwrap();
    let there = || -> bool { desk.with_proxy("org.freedesktop.DBus", "/", Duration::from_secs(2)).method_call("org.freedesktop.DBus", "NameHasOwner", (NAME,)).map(|(there,): (bool,)| there).unwrap() };
    let serenity: Proxy<&Connection> = desk.with_proxy(NAME, "/org/mpris/MediaPlayer2", Duration::from_secs(2));
    let press = |what: &str| -> Result<(), dbus::Error> { serenity.method_call(PLAYER, what, ()) };
    let status = || serenity.get::<String>(PLAYER, "PlaybackStatus").unwrap();
    let title = || serenity.get::<PropMap>(PLAYER, "Metadata").ok().and_then(|all| prop_cast::<String>(&all, "xesam:title").cloned());

    assert!(!there(), "it's there before anything plays");
    let episode = json!({ "id": "ep1", "name": "ep1", "kind": "Episode", "showId": "show", "show": "Lantern Tide", "season": 1, "episode": 1, "runtimeMs": 30_000 });
    app.call("play", &json!({ "title": episode })).unwrap();
    until("the player", || there().then_some(()));
    let all = serenity.get_all(PLAYER).unwrap();
    assert_eq!(title().as_deref(), Some("S1 E1: ep1"));
    let facts: PropMap = serenity.get(PLAYER, "Metadata").unwrap();
    assert!(format!("{:?}", facts["xesam:artist"]).contains("Lantern Tide"));
    assert_eq!(serenity.get::<String>("org.mpris.MediaPlayer2", "DesktopEntry").unwrap(), "serenity-rust");
    for secret in [TOKEN, "127.0.0.1"] {
        assert!(!format!("{all:?}").contains(secret), "the desktop can see {secret}");
    }

    // Changes are announced, because desktops don't keep asking.
    let told = Arc::new(Mutex::new(Vec::<Message>::new()));
    let keep = told.clone();
    desk.add_match(dbus::message::MatchRule::new().with_path("/org/mpris/MediaPlayer2"), move |(): (), _, message| {
        keep.lock().unwrap().push(message.duplicate().unwrap());
        true
    })
    .unwrap();
    let hears = |what: &str| until(what, || {
        while desk.process(Duration::from_millis(20)).unwrap() {}
        told.lock().unwrap().iter().any(|message| format!("{:?} {:?}", message.member(), message.iter_init().map(|value| format!("{value:?}")).collect::<Vec<_>>()).contains(what)).then_some(())
    });
    until("the next episode", || serenity.get::<bool>(PLAYER, "CanGoNext").unwrap().then_some(()));
    press("Pause").unwrap();
    until("a pause", || (status() == "Paused").then_some(()));
    hears("Paused");
    press("Pause").unwrap(); // Still paused, unlike a toggle.
    press("PlayPause").unwrap();
    until("it to play", || (status() == "Playing").then_some(()));

    let id = |facts: &PropMap| Path::new(facts["mpris:trackid"].0.as_str().unwrap().to_string()).unwrap();
    let jump = |id: Path<'static>, us: i64| -> Result<(), dbus::Error> { serenity.method_call(PLAYER, "SetPosition", (id, us)) };
    let place = || serenity.get::<i64>(PLAYER, "Position").unwrap() / 1_000_000;
    jump(Path::from("/serenity/title/other"), 20_000_000).unwrap();
    jump(id(&facts), 900_000_000).unwrap();
    std::thread::sleep(Duration::from_millis(400));
    assert!(place() < 10, "it jumped for another title");
    jump(id(&facts), 12_000_000).unwrap();
    until("the jump", || (12..16).contains(&place()).then_some(()));
    hears("Seeked");

    serenity.set(PLAYER, "Volume", 0.4).unwrap();
    assert_eq!(until("the volume", || heard("volume"))["level"], 40.0);
    assert_eq!(app.settings().volume, 40.0);
    assert!((serenity.get::<f64>(PLAYER, "Volume").unwrap() - 0.4).abs() < 0.001);

    press("Next").unwrap();
    until("the second episode", || (title().as_deref() == Some("S1 E2: Part 2")).then_some(()));
    assert_eq!(server.stops()[0].0, "ep1");

    // Another title that won't open. The last one has already made way for it, so nothing plays.
    let film = json!({ "title": { "id": "film", "name": "Harrow Pass", "kind": "Movie", "runtimeMs": 30_000 } });
    server.state().down = true;
    assert!(app.call("play", &film).is_err());
    until("the player to go after a failure", || (!there()).then_some(()));
    server.state().down = false;
    app.call("play", &film).unwrap();
    until("the film", || (there() && title().as_deref() == Some("Harrow Pass")).then_some(()));

    // The window closes the player, and that ends it.
    press("Stop").unwrap();
    assert_eq!(until("the press", || heard("press"))["what"], "stop");
    app.call("stop", &json!({})).unwrap();
    until("the player to go", || (!there()).then_some(()));

    // A picture that takes too long is for a title that's already gone, and leaves the new one's alone.
    let slow = |title: &Title| {
        std::thread::sleep(Duration::from_millis(if title.id == "first" { 600 } else { 0 }));
        Some(PathBuf::from(format!("/{}", title.id)))
    };
    let media = Media::new(Arc::new(|_| {}), Arc::new(slow), 100.0);
    for id in ["first", "second"] {
        media.update(Some(Now { item: Title { id: id.into(), ..Title::default() }, position_ms: 0, duration_ms: 30_000, paused: false, has_next: false }));
    }
    let picture = || serenity.get::<PropMap>(PLAYER, "Metadata").ok().and_then(|all| prop_cast::<String>(&all, "mpris:artUrl").cloned());
    until("the second picture", || (picture().as_deref() == Some("file:///second")).then_some(()));
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(picture().as_deref(), Some("file:///second"));
}
