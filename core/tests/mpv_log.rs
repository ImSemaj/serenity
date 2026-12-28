//! mpv's log, which someone may share, never holds the sign-in. In a process of its own, because it brings its own mpv.conf.
mod common;
use common::{Fake, TOKEN};
use serde_json::json;
use serenity_core::api::{App, Setup, Store};
use std::fs::read_to_string;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn never_holds_the_sign_in() {
    let server = Fake::start();
    let data = std::env::temp_dir().join(format!("serenity-log-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    std::fs::create_dir_all(&data).unwrap();
    let (ours, theirs) = (data.join("ours.log"), data.join("theirs.log"));
    std::fs::write(data.join("mpv.conf"), format!("log-file={}\n", theirs.display())).unwrap();
    // Safe because nothing else is running in this process yet.
    unsafe { std::env::set_var("MPV_HOME", &data) };

    let app = App::open(
        Setup { cache: data.join("cache"), data, mpv_options: vec![("vo", "null"), ("ao", "null")], mpv_log: Some(ours.clone()), store: Store::Missing, report_every: Duration::from_secs(1), media_keys: false, updates: None },
        Arc::new(|_, _| {}),
    );
    app.start_player().unwrap();
    app.playback().unwrap().surface_ready();
    app.call("sign-in", &json!({ "server": server.url, "user": "james", "password": "right" })).unwrap();
    let play = |id: &str, name: &str, times: usize| {
        app.call("play", &json!({ "title": { "id": id, "name": name, "kind": "Movie", "runtimeMs": 30_000 } })).unwrap();
        let deadline = Instant::now() + Duration::from_secs(25);
        while read_to_string(&ours).unwrap().matches("playback restart complete").count() < times {
            assert!(Instant::now() < deadline, "{name} never played: {}", read_to_string(&ours).unwrap());
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    play("film", "Harrow Pass", 1);
    // The second one starts while mpv still has things to say about the first.
    play("other", "Copper Lanterns", 2);

    let ours = read_to_string(&ours).unwrap();
    assert!(ours.contains("http-header-fields"), "it doesn't show the settings: {ours}");
    assert!(theirs.exists(), "mpv.conf wasn't read");
    let theirs = read_to_string(&theirs).unwrap();
    for (name, log) in [("Serenity's log", &ours), ("The log from mpv.conf", &theirs)] {
        for secret in [TOKEN, "127.0.0.1", "Harrow Pass", "Copper Lanterns", "james"] {
            let told: Vec<_> = log.lines().filter(|line| line.contains(secret)).collect();
            assert!(told.is_empty(), "{name} has {secret}: {told:#?}");
        }
    }
    // The report only wants what went wrong.
    let report = app.call("diagnostics", &json!({})).unwrap().to_string();
    assert!(!report.contains("Set property"), "{report}");
}
