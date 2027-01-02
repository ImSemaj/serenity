//! What happened during playback, safe to show to someone else.
use crate::lock;
use crate::playback::Start;
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};

/// The most lines from mpv worth keeping. The first ones usually say what went wrong.
const MOST: usize = 10;

/// What mpv complained about during one session. Lines can still arrive just after it ends.
#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<(String, u32)>>>);

impl Log {
    pub fn add(&self, line: String) {
        let mut lines = lock(&self.0);
        if let Some((_, count)) = lines.iter_mut().find(|(each, _)| *each == line) {
            *count += 1;
        } else if lines.len() < MOST {
            lines.push((line, 1));
        }
    }
    fn lines(&self) -> Vec<String> {
        lock(&self.0).iter().map(|(line, count)| if *count > 1 { format!("{line} ({count} times)") } else { line.clone() }).collect()
    }
}

#[derive(Clone)]
pub struct Session {
    pub numbers: Value,
    pub log: Log,
}

impl Session {
    pub fn show(&self) -> Value {
        let mut all = self.numbers.clone();
        all["log"] = json!(self.log.lines());
        all
    }
}

/// Kept until Serenity closes. A session that worked never replaces one that didn't.
#[derive(Default)]
pub struct Sessions {
    pub last: Option<Session>,
    pub failed: Option<Session>,
}

/// Words that must never be in a report, from what's playing.
pub fn secrets(start: &Start) -> Vec<String> {
    let session = &start.jellyfin.session;
    let address = session.server.split("://").nth(1).unwrap_or_default();
    let host = address.split(['/', ':']).next().unwrap_or_default();
    let title = &start.title;
    longest_first([
        &title.name, &title.show, &title.id, title.show_id.as_ref().unwrap_or(&title.id), &start.info.source_id, start.info.play_session_id.as_ref().unwrap_or(&title.id),
        &session.token, &session.server_name, &session.user_name, &session.user_id, &session.device_id, &address.to_string(), &host.to_string(),
    ]
    .into_iter()
    .chain(start.info.external_subtitles.iter().map(|subtitle| &subtitle.title))
    .filter(|word| word.chars().count() > 1)
    .cloned())
}

/// Longer ones first, so part of a name can't be left behind.
pub fn longest_first(words: impl Iterator<Item = String>) -> Vec<String> {
    let mut all: Vec<String> = words.collect();
    all.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    all.dedup();
    all
}

/// Takes out addresses, file paths, long IDs and anything in `secrets`.
pub fn clean(line: &str, secrets: &[String]) -> String {
    let mut line = line.trim().to_string();
    for secret in secrets {
        line = without(&line, secret);
    }
    line.split_whitespace()
        .map(|word| {
            let inside = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '/' && c != '\\' && c != '~');
            let digits = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_digit());
            let host = inside.split(':').next().unwrap_or_default();
            let ip = host.split('.').count() == 4 && host.split('.').all(digits);
            let path = inside.starts_with(['/', '~']) || inside.contains(":\\") || inside.matches('/').count() > 1;
            let id = inside.len() >= 16 && inside.chars().all(|c| c.is_ascii_hexdigit() || c == '-') && inside.chars().any(|c| c.is_ascii_digit()) && !digits(inside);
            // Something like jellyfin.example.com, but not a number, a version or a file's extension.
            let domain = host.contains('.') && host.split('.').all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')) && host.rsplit('.').next().is_some_and(|end| end.len() > 1 && end.chars().all(|c| c.is_ascii_alphabetic()));
            if word.contains("://") || ip || path || id || domain { "[removed]" } else { word }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Replaces a word or name, whatever its capitals.
fn without(line: &str, secret: &str) -> String {
    let lower = |text: &str| text.chars().map(|c| c.to_lowercase().next().unwrap_or(c)).collect::<Vec<char>>();
    let (chars, plain, wanted) = (line.chars().collect::<Vec<char>>(), lower(line), lower(secret));
    let edge = |at: Option<&char>| at.is_none_or(|c| !c.is_alphanumeric());
    let (mut out, mut at) = (String::new(), 0);
    while at < chars.len() {
        let end = at + wanted.len();
        // Short names such as "It" are only removed as whole words, or the report would be unreadable.
        if plain[at..].starts_with(&wanted) && (wanted.len() > 5 || edge(at.checked_sub(1).and_then(|before| plain.get(before))) && edge(plain.get(end))) {
            out += "[removed]";
            at = end;
        } else {
            out.push(chars[at]);
            at += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn cleaned(line: &str) -> String {
        clean(line, &["Lantern Tide".into(), "James-Server".into(), "nas".into(), "It".into()])
    }
    #[test]
    fn takes_out_anything_that_says_where_or_what() {
        assert_eq!(cleaned("Failed to open http://192.168.1.10:8096/Videos/1/stream?static=true."), "Failed to open [removed]");
        assert_eq!(cleaned("Failed to resolve hostname jellyfin.example.com: Name or service not known"), "Failed to resolve hostname [removed] Name or service not known");
        assert_eq!(cleaned("connect to 192.168.1.10:8096 failed, nas is down"), "connect to [removed] failed, [removed] is down");
        assert_eq!(cleaned("Playing lantern tide S1 from james-server"), "Playing [removed] S1 from [removed]");
        assert_eq!(cleaned("cannot read /home/james/.config/mpv/shader.glsl or C:\\Users\\james\\x"), "cannot read [removed] or [removed]");
        assert_eq!(cleaned("item 3f2a9c1be77d4d0f9a1c22b0aa55e1f3 is gone"), "item [removed] is gone");
    }
    #[test]
    fn leaves_the_useful_part_alone() {
        for line in ["HTTP error 503 Service Unavailable", "Stream ends prematurely at 214648, should be 18446744073709551615", "Could not open codec 'hevc'.", "libmpv 0.42.0 with ffmpeg 7.1", "Audio/Video desynchronisation detected!"] {
            assert_eq!(cleaned(line), line);
        }
        assert_eq!(cleaned("It failed with bitrate 3"), "[removed] failed with bitrate 3");
    }
    #[test]
    fn counts_repeats_and_stops_at_a_few() {
        let log = Log::default();
        (0..30).for_each(|n| log.add(format!("line {}", n % 15)));
        assert_eq!((log.lines().len(), log.lines()[0].as_str()), (MOST, "line 0 (2 times)"));
    }
}
