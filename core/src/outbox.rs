//! Keeps your place on disk until Jellyfin has it, so a server that's down, or a crash, never costs you your place.
use crate::files::Kept;
use crate::jellyfin::{Jellyfin, Progress};
use crate::types::Code;
use crate::{lock, now_ms};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const MINUTE: i64 = 60_000;
/// Jellyfin ends a silent session by itself after a few minutes, and dates it then.
const JELLYFIN_GIVES_UP: i64 = 15 * MINUTE;
const KEEP: i64 = 30 * 24 * 60 * MINUTE;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    server: String,
    user_id: String,
    saved_at: i64,
    progress: Progress,
    /// Which time Serenity was open.
    run: String,
    /// Still playing. Only sent if that run never got to finish it.
    live: bool,
    number: u64,
}

pub struct Outbox {
    entries: Mutex<(Kept<Vec<Entry>>, u64)>,
    /// One delivery at a time, so an older position can never land after a newer one.
    sending: Mutex<()>,
    run: String,
}

impl Outbox {
    pub fn open(path: PathBuf, run: String) -> (Self, Option<String>) {
        let (kept, message) = Kept::<Vec<Entry>>::open(path);
        let next = kept.data.iter().map(|entry| entry.number + 1).max().unwrap_or(0);
        (Self { entries: Mutex::new((kept, next)), sending: Mutex::new(()), run }, message)
    }

    /// Remembers a position, replacing any older one for the title. Gives back whether it's really on disk.
    pub fn save(&self, jellyfin: &Jellyfin, progress: &Progress, live: bool) -> bool {
        let mut guard = lock(&self.entries);
        let (kept, next) = &mut *guard;
        let entry = Entry {
            server: jellyfin.session.server.clone(),
            user_id: jellyfin.session.user_id.clone(),
            saved_at: now_ms(),
            progress: progress.clone(),
            run: self.run.clone(),
            live,
            number: *next,
        };
        *next += 1;
        // The newest viewing is the only one that counts, even if it went backwards.
        kept.data.retain(|other| !(mine(other, jellyfin) && other.progress.item_id == progress.item_id));
        kept.data.push(entry);
        kept.save().is_ok()
    }

    /// Where a title was left, when Jellyfin doesn't know yet.
    pub fn place_of(&self, jellyfin: &Jellyfin, item_id: &str) -> Option<i64> {
        self.waiting(jellyfin).into_iter().find(|entry| entry.progress.item_id == item_id).map(|entry| entry.progress.position_ms)
    }

    pub fn is_empty(&self, jellyfin: &Jellyfin) -> bool {
        self.waiting(jellyfin).is_empty()
    }

    /// Sends the position that was just saved for a title. True once Jellyfin has it.
    fn deliver(&self, jellyfin: &Jellyfin, item_id: &str) -> bool {
        let _turn = lock(&self.sending);
        // Looked up only now: a newer position may have replaced it while this waited.
        let Some(entry) = self.waiting(jellyfin).into_iter().find(|entry| entry.progress.item_id == item_id) else { return true };
        let sent = jellyfin.report_stop(&entry.progress).is_ok();
        if sent {
            self.remove(entry.number);
        }
        sent
    }

    /// Tries everything that's waiting for this person. True when the server's positions may differ from what's on screen.
    pub fn flush(&self, jellyfin: &Jellyfin) -> bool {
        let _turn = lock(&self.sending);
        let mut settled = false;
        for entry in self.waiting(jellyfin) {
            let result = still_wanted(jellyfin, &entry).and_then(|wanted| if wanted { jellyfin.report_stop(&entry.progress) } else { Ok(()) });
            if let Err(error) = result
                && error.code != Some(Code::Missing)
                && now_ms() - entry.saved_at < KEEP
            {
                break; // Still down: keep the rest for later too.
            }
            self.remove(entry.number);
            // Also when something newer won: the card still shows the old place.
            settled = true;
        }
        settled
    }

    fn waiting(&self, jellyfin: &Jellyfin) -> Vec<Entry> {
        let guard = lock(&self.entries);
        guard.0.data.iter().filter(|entry| mine(entry, jellyfin) && (!entry.live || entry.run != self.run)).cloned().collect()
    }

    fn remove(&self, number: u64) {
        let kept = &mut lock(&self.entries).0;
        kept.data.retain(|entry| entry.number != number);
        let _ = kept.save();
    }
}

fn mine(entry: &Entry, jellyfin: &Jellyfin) -> bool {
    entry.server == jellyfin.session.server && entry.user_id == jellyfin.session.user_id
}

/// False when the title has been watched somewhere else since.
fn still_wanted(jellyfin: &Jellyfin, entry: &Entry) -> crate::types::Result<bool> {
    let title = jellyfin.title(&entry.progress.item_id)?;
    if title.last_played <= entry.saved_at {
        return Ok(true);
    }
    if title.last_played > entry.saved_at + JELLYFIN_GIVES_UP {
        return Ok(false);
    }
    // Probably Jellyfin's own guess for this same session, which can run a few minutes ahead.
    Ok(!title.watched && title.resume_ms < entry.progress.position_ms + 10 * MINUTE)
}

enum Job {
    Start(Arc<Jellyfin>, Progress),
    Progress(Arc<Jellyfin>, Progress),
    Stop(Arc<Jellyfin>, String, Sender<bool>),
    Ping(Sender<()>),
}

/// Sends reports one at a time, in order, without holding up playback.
#[derive(Clone)]
pub struct Reporter {
    jobs: Sender<Job>,
}

impl Reporter {
    pub fn new(outbox: Arc<Outbox>) -> Self {
        let (jobs, inbox) = channel();
        std::thread::Builder::new().name("reports".into()).spawn(move || work(&inbox, &outbox)).expect("a thread");
        Self { jobs }
    }
    pub fn start(&self, jellyfin: &Arc<Jellyfin>, progress: Progress) {
        let _ = self.jobs.send(Job::Start(jellyfin.clone(), progress));
    }
    pub fn progress(&self, jellyfin: &Arc<Jellyfin>, progress: Progress) {
        let _ = self.jobs.send(Job::Progress(jellyfin.clone(), progress));
    }
    /// The position must be in the outbox already. The answer is whether Jellyfin has it.
    pub fn stop(&self, jellyfin: &Arc<Jellyfin>, item_id: String) -> Receiver<bool> {
        let (done, answer) = channel();
        let _ = self.jobs.send(Job::Stop(jellyfin.clone(), item_id, done));
        answer
    }
    /// Waits for everything sent so far, but not forever.
    pub fn settle(&self, longest: Duration) -> bool {
        let (done, answer) = channel();
        let _ = self.jobs.send(Job::Ping(done));
        !matches!(answer.recv_timeout(longest), Err(RecvTimeoutError::Timeout))
    }
}

fn work(inbox: &Receiver<Job>, outbox: &Outbox) {
    let mut held = None;
    while let Some(job) = held.take().or_else(|| inbox.recv().ok()) {
        match job {
            Job::Start(jellyfin, progress) => drop(jellyfin.report_start(&progress)),
            Job::Progress(jellyfin, mut progress) => {
                // On a slow server only the newest is worth sending. A missed one is fine: the next carries the newest position.
                while let Ok(next) = inbox.try_recv() {
                    match next {
                        Job::Progress(_, newer) if newer.item_id == progress.item_id => progress = newer,
                        other => {
                            held = Some(other);
                            break;
                        }
                    }
                }
                let _ = jellyfin.report_progress(&progress);
            }
            Job::Stop(jellyfin, item_id, done) => drop(done.send(outbox.deliver(&jellyfin, &item_id))),
            Job::Ping(done) => drop(done.send(())),
        }
    }
}
