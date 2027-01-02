//! Every way Serenity 1.6 could lose or misstate your place, against real mpv and a stand-in server.
mod common;
use common::{Fake, TOKEN};
use serde_json::{Value, json};
use serenity_core::anilist::{AniList, Ask, Trouble};
use serenity_core::anime_ids::Entry;
use serenity_core::api::{App, Setup};
use serenity_core::http::Http;
use serenity_core::jellyfin::{Jellyfin, Progress};
use serenity_core::now_ms;
use serenity_core::outbox::{Outbox, Reporter};
use serenity_core::playback::JellyfinId;
use serenity_core::types::{Library, Title};
use serenity_core::vault::{Store, Vault};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MIN: i64 = 60_000;

fn folder() -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let folder = std::env::temp_dir().join(format!("serenity-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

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

type Secrets = Arc<Mutex<HashMap<String, String>>>;
thread_local! {
    /// Each test has its own password store, which is still there after a restart.
    static SECRETS: Secrets = Secrets::default();
}
fn store() -> Store {
    Store::Pretend(SECRETS.with(Clone::clone))
}

struct Desk {
    app: Arc<App>,
    events: Arc<Mutex<Vec<(String, Value)>>>,
}

impl Desk {
    fn open(data: &PathBuf) -> Self {
        Self::open_with(data, store())
    }
    fn open_with(data: &PathBuf, store: Store) -> Self {
        let events = Arc::new(Mutex::new(Vec::new()));
        let seen = events.clone();
        let setup = Setup { data: data.clone(), cache: data.join("cache"), mpv_options: vec![("vo", "null"), ("ao", "null")], mpv_log: None, store, report_every: Duration::from_secs(1), media_keys: false, updates: None };
        let app = App::open(setup, Arc::new(move |name, details| seen.lock().unwrap().push((name.into(), details))));
        app.start_player().unwrap();
        app.playback().unwrap().surface_ready();
        Self { app, events }
    }
    fn signed_in(data: &PathBuf, server: &Fake) -> Self {
        let desk = Self::open(data);
        sign_in(&desk, server, "james");
        desk
    }
    fn call(&self, method: &str, args: Value) -> Value {
        self.app.call(method, &args).unwrap_or_else(|error| panic!("{method}: {}", error.message))
    }
    /// Plays from a card, with whatever position that card shows.
    fn play(&self, id: &str, card_ms: i64) {
        self.call("play", json!({ "title": card(id, card_ms) }));
    }
    fn last(&self, name: &str) -> Option<Value> {
        self.events.lock().unwrap().iter().rev().find(|(each, _)| each == name).map(|(_, details)| details.clone())
    }
    fn forget(&self) {
        self.events.lock().unwrap().clear();
    }
    fn at(&self, seconds: f64) {
        until(&format!("position {seconds}"), || self.last("time").filter(|time| time["positionMs"].as_f64().unwrap() >= seconds * 1000.0));
    }
    fn playing(&self, id: &str) -> Value {
        until(&format!("{id} playing"), || self.last("playing").filter(|now| now["item"]["id"] == id && now["loaded"] == true && !now["next"].is_null() == id.starts_with("ep") && id != "ep3" || now["item"]["id"] == id && now["loaded"] == true && (id == "ep3" || !id.starts_with("ep"))))
    }
}

fn card(id: &str, resume_ms: i64) -> Value {
    let mut card = json!({ "id": id, "name": id, "kind": "Movie", "resumeMs": resume_ms, "runtimeMs": 30_000 });
    if let Some(number) = id.strip_prefix("ep") {
        card["kind"] = json!("Episode");
        card["showId"] = json!("show");
        card["show"] = json!("Lantern Tide");
        card["season"] = json!(1);
        card["episode"] = json!(number.parse::<i64>().unwrap());
    }
    card
}

fn person(server: &Fake, user: &str) -> Arc<Jellyfin> {
    Arc::new(Jellyfin::sign_in(&server.url, user, "right", "install", Http::default()).unwrap())
}
fn at(ms: i64) -> Progress {
    Progress { item_id: "film".into(), source_id: "source".into(), play_session_id: None, position_ms: ms, paused: false }
}
fn outbox(data: &PathBuf, run: &str) -> Arc<Outbox> {
    Arc::new(Outbox::open(data.join("progress.json"), run.into()).0)
}

// 1. Resume can use stale progress after sync.

#[test]
fn resumes_from_what_was_waiting_here_and_not_from_the_card() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    server.state().user.insert("film".into(), (5_000, false, now_ms() - 60 * MIN));
    outbox_for(&desk, &data, &server, 20_000);
    let desk = Desk::open(&data);
    desk.play("film", 5_000);
    desk.at(20.0);
    assert_eq!(server.state().reports.iter().find(|report| report.kind == "start").unwrap().seconds.floor(), 20.0);
}

/// Leaves a position waiting on disk, as if the server had been down.
fn outbox_for(desk: &Desk, data: &PathBuf, server: &Fake, ms: i64) {
    desk.app.close();
    assert!(outbox(data, "before").save(&person(server, "james"), &at(ms), false));
}

#[test]
fn resumes_from_a_newer_viewing_on_another_device() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    outbox_for(&desk, &data, &server, 20_000);
    server.state().user.insert("film".into(), (22_000, false, now_ms() + 90 * MIN));
    let desk = Desk::open(&data);
    desk.play("film", 5_000);
    desk.at(22.0);
    assert!(server.stops().is_empty(), "the older position never reaches the server");
}

#[test]
fn respects_rewinds_start_over_and_finished_titles() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    server.state().user.insert("film".into(), (8_000, false, now_ms()));
    desk.play("film", 20_000);
    desk.at(8.0);
    assert!(desk.last("time").unwrap()["positionMs"].as_i64().unwrap() < 12_000);
    desk.call("play", json!({ "title": card("film", 20_000), "fromStart": true }));
    until("start over", || server.state().reports.iter().any(|report| report.kind == "start" && report.seconds < 1.0).then_some(()));
    desk.call("stop", json!({}));
    server.state().user.insert("film".into(), (0, true, now_ms() + MIN));
    server.state().reports.clear();
    desk.play("film", 20_000);
    until("finished title from the start", || server.state().reports.iter().any(|report| report.kind == "start" && report.seconds < 1.0).then_some(()));
}

#[test]
fn playing_the_same_title_again_carries_on_where_it_was() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    desk.play("film", 0);
    desk.at(0.5);
    desk.call("seek", json!({ "to": 20_000 }));
    desk.at(20.0);
    server.state().reports.clear();
    desk.forget();
    desk.play("film", 0); // The card on Home still shows the old place.
    desk.at(20.0);
    assert!(server.state().reports.iter().all(|report| report.seconds >= 20.0), "{:?}", server.state().reports);
}

#[test]
fn another_account_never_gets_someone_elses_place() {
    let (server, data) = (Fake::start(), folder());
    let (james, dad) = (person(&server, "james"), person(&server, "dad"));
    let outbox = outbox(&data, "a");
    outbox.save(&james, &at(20 * MIN), false);
    assert_eq!((outbox.place_of(&dad, "film"), outbox.flush(&dad)), (None, false));
    assert!(server.stops().is_empty());
    assert!(outbox.flush(&james));
    assert_eq!(server.stops(), [("film".into(), 1200.0)]);
}

#[test]
fn says_the_screen_is_out_of_date_even_when_the_server_wins() {
    let (server, data) = (Fake::start(), folder());
    let (james, outbox) = (person(&server, "james"), outbox(&data, "a"));
    outbox.save(&james, &at(20 * MIN), false);
    server.state().user.insert("film".into(), (22 * MIN, false, now_ms() + 90 * MIN));
    assert!(outbox.flush(&james));
    assert!(outbox.is_empty(&james) && server.stops().is_empty());
}

// 2. An older stop can arrive after a newer one.

#[test]
fn a_slow_older_stop_never_lands_last() {
    let (server, data) = (Fake::start(), folder());
    let (james, outbox) = (person(&server, "james"), outbox(&data, "a"));
    let reporter = Reporter::new(outbox.clone());
    server.state().slow_stop = Some(Duration::from_millis(600));
    outbox.save(&james, &at(19 * MIN), false);
    let first = reporter.stop(&james, "film".into());
    std::thread::sleep(Duration::from_millis(100));
    outbox.save(&james, &at(8 * MIN), false); // Rewound on purpose, so the smaller number is the newer one.
    let second = reporter.stop(&james, "film".into());
    assert!(first.recv().unwrap() && second.recv().unwrap());
    assert_eq!(server.stops().last().unwrap().1, 480.0);
    assert!(outbox.is_empty(&james));
}

#[test]
fn starting_over_waits_for_an_older_stop_that_is_on_its_way() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    outbox_for(&desk, &data, &server, 20_000);
    server.state().slow_stop = Some(Duration::from_secs(2));
    let desk = Desk::open(&data);
    until("catching up", || server.state().requests.iter().any(|request| request.ends_with("/Stopped")).then_some(()));
    desk.call("play", json!({ "title": card("film", 20_000), "fromStart": true }));
    let order = until("both", || Some(server.state().reports.iter().map(|report| report.kind).filter(|kind| *kind != "progress").collect::<Vec<_>>()).filter(|kinds| kinds.len() == 2));
    assert_eq!(order, ["stop", "start"]);
}

#[test]
fn the_newest_viewing_wins_across_a_restart() {
    let (server, data) = (Fake::start(), folder());
    let james = person(&server, "james");
    outbox(&data, "a").save(&james, &at(19 * MIN), false);
    let again = outbox(&data, "b");
    again.save(&james, &at(8 * MIN), false);
    again.flush(&james);
    assert_eq!(server.stops(), [("film".into(), 480.0)]);
}

// 3. The app can falsely confirm a local save.

#[test]
fn only_says_saved_when_it_is() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    let stop_with = |desk: &Desk| {
        desk.forget();
        desk.play("film", 0);
        desk.at(0.5);
        desk.call("stop", json!({}));
        until("a word about the save", || desk.last("saved"))["place"].clone()
    };
    assert_eq!(stop_with(&desk), "server");
    server.state().fail_reports = true;
    assert_eq!(stop_with(&desk), "pc");
    // Now the disk fails as well: the folder is replaced by something that can't hold files.
    std::fs::remove_file(data.join("progress.json")).unwrap();
    std::fs::create_dir(data.join("progress.new")).unwrap();
    assert_eq!(stop_with(&desk), "nowhere");
    // It's still held in memory, and arrives once the server is back.
    server.state().fail_reports = false;
    server.state().reports.clear();
    desk.call("watching", json!({}));
    assert_eq!(server.stops().len(), 1);
}

#[test]
fn a_crash_keeps_your_place() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    desk.play("film", 0);
    desk.at(0.5);
    server.state().fail_reports = true; // The server is gone, so only this PC knows.
    desk.call("seek", json!({ "to": 15_000 }));
    desk.at(17.0);
    let copy = folder(); // What a crash would leave behind.
    for name in ["settings.json", "progress.json"] {
        std::fs::copy(data.join(name), copy.join(name)).unwrap();
    }
    drop(desk);
    server.state().fail_reports = false;
    server.state().user.clear();
    server.state().reports.clear();
    let desk = Desk::open(&copy);
    desk.play("film", 0);
    desk.at(15.0);
    assert!(server.stops()[0].1 >= 15.0);
}

// 4. Next episode can mark an episode finished early.

#[test]
fn next_keeps_the_real_position() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    desk.play("ep1", 0);
    desk.playing("ep1");
    desk.at(1.0);
    desk.call("next", json!({}));
    desk.playing("ep2");
    let stops = server.stops();
    assert!(stops[0].0 == "ep1" && stops[0].1 < 5.0, "{stops:?}");
}

#[test]
fn next_during_the_credits_counts_as_finished_and_stays_in_the_player() {
    let (server, data) = (Fake::start(), folder());
    server.state().segments = vec![("Outro", 20, 30)];
    server.state().user.insert("ep1".into(), (21_000, false, 1));
    let desk = Desk::signed_in(&data, &server);
    std::fs::write(data.join("anilist.json"), "{}").unwrap();
    desk.play("ep1", 21_000);
    until("the button", || desk.last("playing").filter(|now| now["button"] == "Next episode"));
    desk.call("skip", json!({}));
    desk.playing("ep2");
    let ended = until("the end of the first", || desk.last("ended"));
    assert_eq!((ended["following"].clone(), ended["problem"].clone()), (json!(true), Value::Null));
}

#[test]
fn a_next_episode_that_will_not_open_says_so() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    desk.play("ep1", 0);
    desk.playing("ep1");
    desk.at(1.0);
    server.state().down = true;
    desk.call("next", json!({}));
    let ended = until("the failure", || desk.last("ended").filter(|ended| ended["following"] == false));
    assert!(!ended["problem"].as_str().unwrap().is_empty() && ended["retry"]["id"] == "ep2");
}

#[test]
fn plays_the_next_episode_when_one_ends() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    server.state().user.insert("ep1".into(), (28_000, false, 1));
    desk.play("ep1", 28_000);
    desk.playing("ep2");
    assert_eq!(server.stops()[0], ("ep1".to_string(), server.stops()[0].1));
    assert!(server.stops()[0].1 >= 29.9);
}

#[test]
fn a_dropped_connection_is_not_a_finished_title() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    server.state().cut_after = Some(include_bytes!("media/clip.mkv").len() / 3);
    desk.play("film", 0);
    let ended = until("the drop", || desk.last("ended").filter(|ended| ended["following"] == false && !ended["problem"].is_null()));
    assert_eq!(ended["problem"], "The connection to Jellyfin dropped.");
    assert_eq!(until("a word about the save", || desk.last("saved"))["place"], "pc");
    let place = ended["retry"]["resumeMs"].as_i64().unwrap();
    assert!(place > 1_000 && place < 25_000, "{place}");
    let mut state = server.state();
    (state.down, state.cut_after) = (false, None);
    drop(state);
    desk.call("watching", json!({}));
    assert_eq!((server.stops()[0].1 * 1000.0).round() as i64, place);
}

// 5. AniList can miss an offline completion, or give it to the wrong account.

struct FakeAniList {
    saves: Mutex<Vec<(String, i64)>>,
    refuse: Mutex<Option<String>>,
}
impl Ask for FakeAniList {
    fn ask(&self, token: &str, query: &str, variables: Value) -> Result<Value, Trouble> {
        if self.refuse.lock().unwrap().as_deref() == Some(token) {
            return Err(Trouble::Refused);
        }
        if query.contains("Viewer") {
            return Ok(json!({ "Viewer": { "name": format!("name-of-{token}") } }));
        }
        if query.starts_with("mutation") {
            self.saves.lock().unwrap().push((token.into(), variables["progress"].as_i64().unwrap()));
        }
        Ok(json!({ "Media": { "id": variables["id"], "episodes": 12, "mediaListEntry": null } }))
    }
}

struct Lists {
    fake: Arc<FakeAniList>,
    data: PathBuf,
}
impl Lists {
    fn new() -> Self {
        Self { fake: Arc::new(FakeAniList { saves: Mutex::default(), refuse: Mutex::default() }), data: folder() }
    }
    fn open(&self) -> AniList {
        self.open_with(store())
    }
    fn open_with(&self, store: Store) -> AniList {
        let entry: Entry = serde_json::from_value(json!({ "anilist": 1, "type": "TV", "tvdb": 7, "season": { "tvdb": 1 } })).unwrap();
        AniList::open(self.data.join("anilist.json"), Arc::new(Vault::new(store, self.data.clone())), self.fake.clone(), Arc::new(move || Ok(vec![entry.clone()])), Arc::new(|_| {})).0
    }
    fn saves(&self) -> Vec<(String, i64)> {
        self.fake.saves.lock().unwrap().clone()
    }
}
fn allow(name: &'static str) -> Arc<dyn Fn(&Library) -> bool + Send + Sync> {
    Arc::new(move |library| library.name == name)
}
fn episode(id: &str) -> Title {
    serde_json::from_value(card(id, 0)).unwrap()
}
fn who(jellyfin: &Jellyfin) -> JellyfinId {
    JellyfinId { server: jellyfin.session.server.clone(), user_id: jellyfin.session.user_id.clone() }
}

#[test]
fn finishing_offline_updates_the_list_once_after_a_restart() {
    let (server, lists) = (Fake::start(), Lists::new());
    let james = person(&server, "james");
    let list = lists.open();
    list.connect("a").unwrap();
    server.state().down = true;
    list.finished(&episode("ep2"), &who(&james));
    list.sync(Some(&james), &allow("Anime"));
    assert!(lists.saves().is_empty());
    drop(list);
    server.state().down = false;
    let list = lists.open();
    list.sync(Some(&james), &allow("Anime"));
    list.sync(Some(&james), &allow("Anime"));
    assert_eq!(lists.saves(), [("a".to_string(), 2)]);
    assert_eq!(list.status()["waiting"], 0);
}

#[test]
fn an_excluded_library_is_never_sent() {
    let (server, lists) = (Fake::start(), Lists::new());
    let james = person(&server, "james");
    let list = lists.open();
    list.connect("a").unwrap();
    list.finished(&episode("ep2"), &who(&james));
    list.sync(Some(&james), &allow("Movies"));
    assert_eq!((lists.saves().len(), list.status()["waiting"].clone()), (0, json!(0)));
}

#[test]
fn a_different_anilist_account_never_gets_the_queue() {
    let (server, lists) = (Fake::start(), Lists::new());
    let james = person(&server, "james");
    let list = lists.open();
    list.connect("a").unwrap();
    *lists.fake.refuse.lock().unwrap() = Some("a".into()); // The sign-in ran out.
    list.finished(&episode("ep1"), &who(&james));
    list.sync(Some(&james), &allow("Anime"));
    list.finished(&episode("ep2"), &who(&james)); // Finished while signed out, so it still waits.
    list.connect("b").unwrap();
    list.sync(Some(&james), &allow("Anime"));
    assert!(lists.saves().is_empty());
    *lists.fake.refuse.lock().unwrap() = None;
    list.connect("a").unwrap();
    list.sync(Some(&james), &allow("Anime"));
    assert_eq!(lists.saves(), [("a".to_string(), 1), ("a".to_string(), 2)]);
}

#[test]
fn someone_elses_jellyfin_never_answers_for_it() {
    let (server, lists) = (Fake::start(), Lists::new());
    let list = lists.open();
    list.connect("a").unwrap();
    list.finished(&episode("ep2"), &who(&person(&server, "james")));
    list.sync(Some(&person(&server, "dad")), &allow("Anime"));
    assert_eq!((lists.saves().len(), list.status()["waiting"].clone()), (0, json!(1)));
}

// Tracks, privacy and the home screen.

#[test]
fn remembers_a_picked_track_for_the_show_and_ignores_one_that_fails() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    desk.play("ep1", 0);
    let now = desk.playing("ep1");
    assert_eq!((now["audioIndex"].clone(), now["subtitlesIndex"].clone()), (json!(2), json!(3)));
    server.state().fail_subtitles = true;
    desk.call("pick-track", json!({ "kind": "subtitles", "index": 4 }));
    until("the warning", || desk.last("warning"));
    assert_eq!(desk.call("details", json!({ "id": "show" }))["remembered"], false);
    server.state().fail_subtitles = false;
    desk.call("pick-track", json!({ "kind": "subtitles", "index": 4 }));
    desk.call("pick-track", json!({ "kind": "audio", "index": 1 }));
    until("both picked", || desk.last("playing").filter(|now| now["audioIndex"] == 1 && now["subtitlesIndex"] == 4));
    desk.call("next", json!({}));
    until("the same in the next one", || desk.last("playing").filter(|now| now["item"]["id"] == "ep2" && now["audioIndex"] == 1 && now["subtitlesIndex"] == 4));
    desk.call("forget-tracks", json!({ "show": "show" }));
    assert_eq!(desk.call("details", json!({ "id": "show" }))["remembered"], false);
}

#[test]
fn a_subtitle_file_that_loads_late_never_replaces_a_newer_choice() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    desk.play("ep1", 0);
    desk.playing("ep1");
    server.state().slow_subtitles = Some(Duration::from_secs(1));
    desk.call("pick-track", json!({ "kind": "subtitles", "index": 4 }));
    until("the file", || server.state().requests.iter().any(|request| request.contains("/Subtitles/")).then_some(()));
    desk.call("pick-track", json!({ "kind": "subtitles", "index": -1 }));
    let mpv = &desk.app.playback().unwrap().mpv;
    until("the file in mpv", || mpv.get("track-list").filter(|tracks| tracks.contains("Signs & Songs")));
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!((mpv.get("sid").unwrap().as_str(), &desk.last("playing").unwrap()["subtitlesIndex"]), ("no", &json!(-1)));
    desk.call("next", json!({}));
    until("none in the next one either", || desk.last("playing").filter(|now| now["item"]["id"] == "ep2" && now["loaded"] == true && now["subtitlesIndex"] == -1));
}

#[test]
fn keeps_the_token_out_of_addresses_and_reports() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    desk.play("ep1", 0);
    desk.at(1.0);
    let report = desk.call("diagnostics", json!({}))["now"].clone();
    assert!(report["live"] == true && report["width"].as_f64().unwrap() > 0.0, "{report}");
    let secrets = [TOKEN, "127.0.0.1", "Lantern", "james", "ep1"];
    assert!(secrets.iter().all(|secret| !report.to_string().contains(secret)), "{report}");
    desk.call("stop", json!({}));
    let after = desk.call("diagnostics", json!({}));
    assert!(after["now"].is_null() && after["failed"].is_null() && after["last"]["how"] == "Stopped by you" && after["last"]["video"] == "H.264", "{after}");
    assert!(secrets.iter().all(|secret| !after.to_string().contains(secret)), "{after}");
    assert!(!server.state().requests.join("\n").contains(TOKEN));
    assert!(!std::fs::read_to_string(data.join("settings.json")).unwrap().contains(TOKEN));
}

#[test]
fn a_failed_session_keeps_its_numbers_and_says_why() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    server.state().cut_after = Some(include_bytes!("media/clip.mkv").len() / 3);
    desk.play("film", 0);
    until("the drop", || desk.last("ended").filter(|ended| !ended["problem"].is_null()));
    let failed = desk.call("diagnostics", json!({}))["failed"].clone();
    assert_eq!((failed["problem"].as_str(), failed["video"].as_str(), failed["width"].as_f64()), (Some("The connection to Jellyfin dropped."), Some("H.264"), Some(320.0)), "{failed}");
    assert!(failed["positionMs"].as_i64().unwrap() > 1000);
    let hidden = |report: &Value| [TOKEN, "127.0.0.1", "http://", "Harrow", "james", "James-Server"].iter().all(|secret| !report.to_string().contains(secret));
    assert!(hidden(&failed), "{failed}");
    // One that works afterwards doesn't replace it.
    let mut state = server.state();
    (state.down, state.cut_after) = (false, None);
    drop(state);
    desk.forget();
    desk.play("other", 0);
    desk.at(0.5);
    desk.call("stop", json!({}));
    let after = desk.call("diagnostics", json!({}));
    assert_eq!((after["failed"]["problem"].clone(), after["last"]["problem"].clone()), (failed["problem"].clone(), Value::Null));
}

#[test]
fn a_title_that_never_starts_leaves_a_report_too() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    server.state().down = true;
    assert!(desk.app.call("play", &json!({ "title": card("film", 0) })).is_err());
    let failed = desk.call("diagnostics", json!({}))["failed"].clone();
    assert!(failed["problem"].as_str().unwrap().contains("503") && failed["video"].is_null() && failed["mpv"].is_string(), "{failed}");
}

#[test]
fn hiding_lasts_until_it_is_played_again() {
    let (server, data) = (Fake::start(), folder());
    server.state().user.extend([("ep1".into(), (0, true, now_ms() - MIN)), ("film".into(), (5_000, false, now_ms() - 2 * MIN))]);
    let desk = Desk::signed_in(&data, &server);
    let shown = || desk.call("watching", json!({}))["shown"].as_array().unwrap().iter().map(|title| title["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(shown(), ["ep2", "film"]);
    desk.call("change-shelf", json!({ "id": "show", "action": "hide", "name": "Lantern Tide" }));
    assert_eq!(shown(), ["film"]);
    assert_eq!(desk.call("watching", json!({}))["all"].as_array().unwrap().len(), 2);
    assert_eq!(desk.call("hidden", json!({}))[0]["name"], "Lantern Tide");
    desk.play("ep2", 0);
    desk.at(1.0);
    desk.call("stop", json!({}));
    until("saved", || desk.last("saved"));
    assert_eq!(shown(), ["ep2", "film"]);
}

#[test]
fn skips_an_intro_once() {
    let (server, data) = (Fake::start(), folder());
    server.state().segments = vec![("Intro", 1, 15)];
    let desk = Desk::signed_in(&data, &server);
    let mut settings = desk.call("settings", json!({}));
    settings["intros"] = json!("skip");
    desk.call("save-settings", json!({ "settings": settings }));
    desk.play("ep1", 0);
    desk.at(15.0);
    desk.call("seek", json!({ "to": 5_000 })); // Going back to watch it.
    std::thread::sleep(Duration::from_millis(1500));
    assert!(desk.last("time").unwrap()["positionMs"].as_i64().unwrap() < 9_000);
}

#[test]
fn suggests_only_what_fits() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    // Everything here is 30 seconds long but has no picture, so nothing is suggested, and nothing breaks.
    assert_eq!(desk.call("suggest", json!({ "minutes": 30 })), json!([]));
}

#[test]
fn suggests_from_a_collection_or_from_what_you_saw_long_ago() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    server.state().pictures = true;
    let suggest = |minutes: i64, among: Value| {
        let mut found: Vec<(String, String)> = desk.call("suggest", json!({ "minutes": minutes, "among": among })).as_array().unwrap().iter().map(|each| (each["title"]["id"].as_str().unwrap().into(), each["why"].as_str().unwrap().into())).collect();
        found.sort();
        found
    };
    let titles = |all: &[(&str, &str)]| all.iter().map(|(id, why)| (id.to_string(), why.to_string())).collect::<Vec<_>>();
    let watched = |id: &str, days: i64| {
        server.state().user.insert(id.into(), (0, true, now_ms() - days * 24 * 60 * MIN));
    };

    assert_eq!(desk.call("all-collections", json!({})), json!([{ "id": "set", "name": "Harrow Collection" }]));
    let set = json!({ "collection": "set" });
    assert_eq!(suggest(0, set.clone()), titles(&[("film", "new"), ("other", "new")]));
    server.state().user.insert("other".into(), (10_000, false, now_ms()));
    watched("film", 10);
    assert_eq!(suggest(0, set.clone()), titles(&[("other", "started")]));
    // All of it seen, so then it's about seeing it again.
    watched("other", 10);
    assert_eq!(suggest(1, set), titles(&[("film", "again"), ("other", "again")]));

    assert!(suggest(0, json!("again")).is_empty());
    watched("film", 400);
    server.state().user.insert("show".into(), (0, true, 0)); // Jellyfin has no date for a whole show.
    watched("ep1", 400);
    assert_eq!(suggest(0, json!("again")), titles(&[("film", "again"), ("show", "again")]));
    assert_eq!(suggest(30, json!("again")), titles(&[("film", "again")]));
    watched("ep3", 5);
    assert_eq!(suggest(0, json!("again")), titles(&[("film", "again")]));
}

#[test]
fn opens_with_the_libraries_from_last_time() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    let names = |desk: &Desk, again: bool| desk.call("settings", json!({ "again": again }))["libraries"].as_array().unwrap().iter().map(|library| library["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&desk, true), ["Movies", "Anime"]);
    drop(desk);
    server.state().requests.clear();
    server.state().down = true;
    let desk = Desk::open(&data);
    assert_eq!(names(&desk, false), ["Movies", "Anime"]);
    assert!(server.state().requests.iter().all(|url| !url.contains("UserViews")), "it asked the server first");
    // Asking a server that's down doesn't take them away.
    assert_eq!(names(&desk, true), ["Movies", "Anime"]);
    // They belong to whoever was signed in.
    desk.call("sign-out", json!({}));
    assert!(names(&desk, true).is_empty());
}

// Sign-ins are encrypted by the system, or not saved at all.

fn sign_in(desk: &Desk, server: &Fake, user: &str) {
    desk.call("sign-in", json!({ "server": server.url, "user": user, "password": "right" }));
}
/// Every file Serenity wrote that has this in it.
fn files_with(folder: &std::path::Path, secret: &str) -> Vec<PathBuf> {
    let files = std::fs::read_dir(folder).unwrap().flatten().map(|entry| entry.path());
    files.flat_map(|path| if path.is_dir() { files_with(&path, secret) } else if String::from_utf8_lossy(&std::fs::read(&path).unwrap()).contains(secret) { vec![path] } else { vec![] }).collect()
}

#[test]
fn without_a_password_store_the_sign_in_is_never_written_down() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::open_with(&data, Store::Missing);
    sign_in(&desk, &server, "james");
    assert!(desk.last("warning").unwrap()["message"].as_str().unwrap().contains("sign in again next time"));
    desk.call("watching", json!({})); // It works until Serenity closes.
    desk.app.close();
    drop(desk);
    assert_eq!(files_with(&data, TOKEN), Vec::<PathBuf>::new());
    let desk = Desk::open_with(&data, Store::Missing);
    assert!(desk.call("account", json!({})).is_null());
    assert_eq!(desk.call("last-account", json!({})), json!({ "server": server.url, "user": "james" }));
}

#[test]
fn a_sign_in_left_in_a_plain_file_moves_to_the_store() {
    let (server, data) = (Fake::start(), folder());
    let desk = Desk::signed_in(&data, &server);
    desk.app.close();
    drop(desk);
    SECRETS.with(|secrets| secrets.lock().unwrap().clear());
    std::fs::write(data.join("jellyfin.secret"), TOKEN).unwrap();
    for _ in 0..2 {
        assert!(!Desk::open(&data).call("account", json!({})).is_null());
        assert_eq!(files_with(&data, TOKEN), Vec::<PathBuf>::new());
    }
    // With nowhere to move it, it still works this once.
    std::fs::write(data.join("jellyfin.secret"), TOKEN).unwrap();
    assert!(!Desk::open_with(&data, Store::Missing).call("account", json!({})).is_null());
    assert_eq!(files_with(&data, TOKEN), Vec::<PathBuf>::new());
    assert!(Desk::open_with(&data, Store::Missing).call("account", json!({})).is_null());
}

#[test]
fn an_older_sign_in_in_the_store_is_never_used_for_someone_else() {
    let (server, data) = (Fake::start(), folder());
    sign_in(&Desk::open(&data), &server, "james");
    // The store doesn't answer while someone else signs in, and is back the next time.
    sign_in(&Desk::open_with(&data, Store::Missing), &server, "dad");
    let desk = Desk::open(&data);
    assert!(desk.call("account", json!({})).is_null());
    sign_in(&desk, &server, "dad");
    drop(desk);
    assert_eq!(Desk::open(&data).call("account", json!({}))["userName"], "dad");
}

#[test]
fn anilist_asks_to_be_connected_again_and_keeps_the_queue() {
    let (server, lists) = (Fake::start(), Lists::new());
    let james = person(&server, "james");
    let list = lists.open_with(Store::Missing);
    list.connect("a").unwrap();
    drop(list);
    let list = lists.open_with(Store::Missing);
    assert_eq!((list.status()["name"].clone(), list.status()["expired"].clone()), (Value::Null, json!(true)));
    list.finished(&episode("ep1"), &who(&james));
    list.sync(Some(&james), &allow("Anime"));
    assert!(lists.saves().is_empty());
    list.connect("a").unwrap();
    list.sync(Some(&james), &allow("Anime"));
    assert_eq!(lists.saves(), [("a".to_string(), 1)]);
}
