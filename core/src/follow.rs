//! What comes next, and what counts as finished.
use crate::types::Title;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    Intro,
    Recap,
    Credits,
}

/// A marked part of an episode or movie.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub kind: Part,
    pub start_ms: i64,
    pub end_ms: i64,
}

/// The episode after this one. Specials only follow specials.
pub fn next_episode(episodes: &[Title], current: &Title) -> Option<Title> {
    let special = |episode: &Title| episode.season == Some(0);
    let mut list = episodes.iter().filter(|episode| special(episode) == special(current));
    list.find(|episode| episode.id == current.id)?;
    list.next().cloned()
}

/// An episode's number within its season and within the whole show. Some shows never restart their numbering.
pub fn count_episodes(episodes: &[Title], title: &Title) -> (Option<i64>, Option<i64>) {
    let (Some(season @ 1..), Some(episode @ 1..)) = (title.season, title.episode) else { return (title.episode, None) };
    let numbers = |wanted: i64| episodes.iter().filter(move |each| each.season == Some(wanted)).filter_map(|each| each.episode).filter(|number| *number > 0);
    let highest = |wanted: i64| numbers(wanted).max().unwrap_or(0);
    let before = if season > 1 { highest(season - 1) } else { 0 };
    if before > 0 && numbers(season).min() == Some(before + 1) {
        return (Some(episode - before), Some(episode));
    }
    let mut absolute = episode;
    for earlier in 1..season {
        match highest(earlier) {
            0 => return (Some(episode), None), // A missing season makes the total a guess.
            count => absolute += count,
        }
    }
    (Some(episode), Some(absolute))
}

/// Far enough in to count, the same as Jellyfin's own rule, or into the credits.
pub fn is_finished(position_ms: i64, duration_ms: i64, segments: &[Segment]) -> bool {
    duration_ms > 0
        && (position_ms * 10 >= duration_ms * 9 || segments.iter().any(|part| part.kind == Part::Credits && part.start_ms > duration_ms / 2 && position_ms >= part.start_ms))
}

/// Skipping the last second of a segment isn't worth a button.
pub fn segment_at(segments: &[Segment], position_ms: i64) -> Option<Segment> {
    segments.iter().copied().find(|part| position_ms >= part.start_ms && position_ms < part.end_ms - 1000)
}

/// Carries on from the episode played most recently. Specials don't count.
pub fn up_next(episodes: &[Title]) -> Option<Title> {
    let regular: Vec<&Title> = episodes.iter().filter(|episode| episode.season != Some(0)).collect();
    let list = if regular.is_empty() { episodes.iter().collect() } else { regular };
    let latest = list.iter().enumerate().filter(|(_, episode)| episode.last_played > 0).max_by_key(|(at, episode)| (episode.last_played, *at));
    if let Some((at, latest)) = latest {
        if latest.resume_ms > 0 || !latest.watched {
            return Some((*latest).clone());
        }
        if let Some(next) = list[at + 1..].iter().find(|episode| !episode.watched) {
            return Some((*next).clone());
        }
    }
    if let Some(started) = list.iter().rfind(|episode| episode.resume_ms > 0) {
        return Some((*started).clone());
    }
    let after = list.iter().rposition(|episode| episode.watched).map_or(0, |last| last + 1);
    list.get(after).or(list.first()).map(|episode| (*episode).clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn episode(season: i64, number: i64) -> Title {
        Title { id: format!("{season}-{number}"), season: Some(season), episode: Some(number), ..Title::default() }
    }
    fn show() -> Vec<Title> {
        [(0, 1), (0, 2), (1, 1), (1, 2), (2, 1)].map(|(s, e)| episode(s, e)).to_vec()
    }
    #[test]
    fn goes_on_to_the_next_season_and_never_into_the_specials() {
        let next = |s, e| next_episode(&show(), &episode(s, e)).map(|t| t.id);
        assert_eq!([next(1, 1), next(1, 2), next(2, 1), next(0, 1), next(0, 2)], [Some("1-2".into()), Some("2-1".into()), None, Some("0-2".into()), None]);
    }
    #[test]
    fn counts_episodes_across_seasons_unless_one_is_missing() {
        assert_eq!(count_episodes(&show(), &episode(2, 1)), (Some(1), Some(3)));
        assert_eq!(count_episodes(&show(), &episode(1, 2)), (Some(2), Some(2)));
        assert_eq!(count_episodes(&[episode(2, 1)], &episode(2, 1)), (Some(1), None));
        assert_eq!(count_episodes(&[episode(1, 1), episode(1, 12), episode(2, 13)], &episode(2, 13)), (Some(1), Some(13)));
    }
    #[test]
    fn counts_as_finished_near_the_end_or_in_the_credits() {
        let credits = [Segment { kind: Part::Credits, start_ms: 80, end_ms: 99 }];
        assert_eq!([is_finished(89, 100, &[]), is_finished(90, 100, &[]), is_finished(80, 100, &credits), is_finished(79, 100, &credits), is_finished(5, 0, &[])], [false, true, true, false, false]);
    }
    #[test]
    fn works_out_what_to_play_next() {
        let with = |id: (i64, i64), watched, resume_ms, last_played| Title { watched, resume_ms, last_played, ..episode(id.0, id.1) };
        let id = |list: &[Title]| up_next(list).unwrap().id;
        assert_eq!(id(&show()), "1-1");
        assert_eq!(id(&[with((1, 1), true, 0, 5), with((1, 2), false, 0, 0)]), "1-2");
        assert_eq!(id(&[with((1, 1), true, 0, 5), with((1, 2), false, 40, 9), with((1, 3), false, 0, 0)]), "1-2");
        assert_eq!(id(&[with((1, 1), true, 0, 5), with((1, 2), true, 0, 6)]), "1-1");
    }
}
