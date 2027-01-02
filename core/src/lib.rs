//! Everything behind Serenity's screens. Nothing in here knows about Qt.

pub mod anilist;
pub mod anime_ids;
pub mod api;
pub mod art;
pub mod discord;
pub mod files;
pub mod follow;
pub mod genres;
pub mod home;
pub mod http;
pub mod jellyfin;
pub mod media;
pub mod media_file;
pub mod mpv;
pub mod outbox;
pub mod playback;
pub mod report;
pub mod settings;
pub mod shade;
pub mod tracks;
pub mod types;
pub mod updates;
pub mod vault;

use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// Milliseconds since 1970.
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|time| time.as_millis() as i64).unwrap_or(0)
}

/// A panic elsewhere shouldn't take saving your place down with it.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
