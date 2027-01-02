//! What a report says after a real failure. In a process of its own, because FFmpeg only explains itself to the first mpv in one.
mod common;
use common::{Fake, TOKEN};
use serde_json::{Value, json};
use serenity_core::api::{App, Setup, Store};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[test]
fn says_what_mpv_said_without_saying_where() {
    let server = Fake::start();
    let data = std::env::temp_dir().join(format!("serenity-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let app = App::open(Setup { cache: data.join("cache"), data, mpv_options: vec![("vo", "null"), ("ao", "null")], mpv_log: None, store: Store::Missing, report_every: Duration::from_secs(1), media_keys: false, updates: None }, Arc::new(|_, _| {}));
    app.start_player().unwrap();
    app.playback().unwrap().surface_ready();
    app.call("sign-in", &json!({ "server": server.url, "user": "james", "password": "right" })).unwrap();
    let title = json!({ "id": "film", "name": "Harrow Pass", "kind": "Movie", "runtimeMs": 30_000 });
    let failed = |part: &str| -> Value {
        let deadline = Instant::now() + Duration::from_secs(25);
        loop {
            let failed = app.call("diagnostics", &json!({})).unwrap()["failed"].clone();
            if failed["log"].to_string().contains(part) {
                return failed;
            }
            assert!(Instant::now() < deadline, "never said {part}: {failed}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let hidden = |report: &Value| {
        for secret in [TOKEN, "127.0.0.1", "://", "Harrow", "james", "James-Server"] {
            assert!(!report.to_string().contains(secret), "{secret} is in {report:#}");
        }
    };

    server.state().cut_after = Some(200_000);
    app.call("play", &json!({ "title": title })).unwrap();
    let dropped = failed("503");
    println!("{dropped:#}");
    hidden(&dropped);
    assert_eq!((dropped["video"].as_str(), dropped["problem"].as_str()), (Some("H.264"), Some("The connection to Jellyfin dropped.")));

    // A file that isn't a video, and never plays at all.
    let mut state = server.state();
    (state.down, state.cut_after, state.broken_file) = (false, None, true);
    drop(state);
    app.call("play", &json!({ "title": title })).unwrap();
    let broken = failed("recognize file format");
    println!("{broken:#}");
    hidden(&broken);
    assert_eq!(broken["problem"], "mpv couldn’t open this file.");
    assert!(broken["video"].is_null() && !broken["reason"].is_null());
}
