//! Media keys and the playback controls next to the volume, read and pressed the way Windows does.
#![cfg(windows)]
mod common;
use common::{Fake, TOKEN};
use serde_json::{Value, json};
use serenity_core::api::{App, Setup, Store};
use serenity_core::media::{Media, Now};
use serenity_core::types::Title;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Foundation::TimeSpan;
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Sessions, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};

fn until<T>(what: &str, check: impl Fn() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(Instant::now() < deadline, "still waiting: {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn windows_sees_and_controls_what_plays() {
    let server = Fake::start();
    let data = std::env::temp_dir().join(format!("serenity-media-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let events = Arc::new(Mutex::new(Vec::<(String, Value)>::new()));
    let seen = events.clone();
    let app = App::open(
        Setup { cache: data.join("cache"), data: data.clone(), mpv_options: vec![("vo", "null"), ("ao", "null")], mpv_log: None, store: Store::Missing, report_every: Duration::from_secs(1), media_keys: true, updates: None },
        Arc::new(move |name, details| seen.lock().unwrap().push((name.into(), details))),
    );
    let heard = |name: &str| events.lock().unwrap().iter().rev().find(|(each, _)| each == name).map(|(_, details)| details.clone());
    app.start_player().unwrap();
    app.playback().unwrap().surface_ready();
    app.call("sign-in", &json!({ "server": server.url, "user": "james", "password": "right" })).unwrap();

    // Nothing else plays on the PC that runs this.
    let sessions = Sessions::RequestAsync().unwrap().join().unwrap();
    let there = || -> Option<Session> { sessions.GetSessions().ok()?.into_iter().next() };
    let names = || there().and_then(|session| session.TryGetMediaPropertiesAsync().ok()?.join().ok()).map(|all| (all.Title().unwrap().to_string_lossy(), all.Artist().unwrap().to_string_lossy()));
    let status = || there().and_then(|session| session.GetPlaybackInfo().ok()?.PlaybackStatus().ok());
    let place = || there().and_then(|session| session.GetTimelineProperties().ok()?.Position().ok()).map_or(-1, |place| place.ticks() / TimeSpan::TICKS_PER_SECOND);
    let named = |title: &str, beside: &str| (names() == Some((title.into(), beside.into()))).then_some(());

    assert!(there().is_none(), "it's there before anything plays: {:?}", there().map(|session| session.SourceAppUserModelId()));
    let episode = json!({ "id": "ep1", "name": "ep1", "kind": "Episode", "showId": "show", "show": "Lantern Tide", "season": 1, "episode": 1, "runtimeMs": 30_000 });
    app.call("play", &json!({ "title": episode })).unwrap();
    until("the title", || named("S1 E1: ep1", "Lantern Tide"));
    for secret in [TOKEN, "127.0.0.1"] {
        assert!(!format!("{:?}", names()).contains(secret), "Windows can see {secret}");
    }
    until("it to play", || (status() == Some(Status::Playing)).then_some(()));
    until("the next episode", || there()?.GetPlaybackInfo().ok()?.Controls().ok()?.IsNextEnabled().ok()?.then_some(()));

    there().unwrap().TryPauseAsync().unwrap().join().unwrap();
    until("a pause", || (status() == Some(Status::Paused)).then_some(()));
    there().unwrap().TryTogglePlayPauseAsync().unwrap().join().unwrap();
    until("it to play again", || (status() == Some(Status::Playing)).then_some(()));
    there().unwrap().TryChangePlaybackPositionAsync(15 * TimeSpan::TICKS_PER_SECOND).unwrap().join().unwrap();
    until("the jump", || (15..20).contains(&place()).then_some(()));

    there().unwrap().TrySkipNextAsync().unwrap().join().unwrap();
    until("the second episode", || named("S1 E2: Part 2", "Lantern Tide"));
    assert_eq!(server.stops()[0].0, "ep1");

    // The window closes the player, and that ends it.
    there().unwrap().TryStopAsync().unwrap().join().unwrap();
    assert_eq!(until("the press", || heard("press"))["what"], "stop");
    app.call("stop", &json!({})).unwrap();
    until("the controls to go", || there().is_none().then_some(()));

    // A picture that takes too long is for a title that's already gone, and leaves the new one's alone.
    for (name, side) in [("first", 80), ("second", 120)] {
        image::RgbImage::from_pixel(side, side, image::Rgb([90, 120, 80])).save_with_format(data.join(name), image::ImageFormat::Jpeg).unwrap();
    }
    let slow = move |title: &Title| {
        std::thread::sleep(Duration::from_millis(if title.id == "first" { 600 } else { 0 }));
        Some(data.join(&title.id))
    };
    let media = Media::new(Arc::new(|_| {}), Arc::new(slow), 100.0);
    for id in ["first", "second"] {
        media.update(Some(Now { item: Title { id: id.into(), name: id.into(), ..Title::default() }, position_ms: 0, duration_ms: 30_000, paused: false, has_next: false }));
    }
    let picture = || {
        let stream = there()?.TryGetMediaPropertiesAsync().ok()?.join().ok()?.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
        let size = stream.Size().ok()? as u32;
        let read = stream.ReadAsync(&Buffer::Create(size).ok()?, size, InputStreamOptions::None).ok()?.join().ok()?;
        let mut bytes = vec![0; read.Length().ok()? as usize];
        DataReader::FromBuffer(&read).ok()?.ReadBytes(&mut bytes).ok()?;
        image::load_from_memory(&bytes).ok().map(|image| image.width())
    };
    until("the second picture", || (picture() == Some(120)).then_some(()));
    std::thread::sleep(Duration::from_millis(900));
    assert_eq!(picture(), Some(120));
}
