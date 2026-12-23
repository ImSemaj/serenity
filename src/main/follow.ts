import { speaks, type Track } from '../shared/tracks'
import type { Languages, Title } from '../shared/types'

/** A marked part of an episode or movie. */
export interface Segment {
  kind: 'intro' | 'recap' | 'credits'
  startMs: number
  endMs: number
}

/** The episode after this one. Specials only follow specials. */
export function nextEpisode(episodes: Title[], current: Title): Title | undefined {
  const special = (episode: Title) => episode.season === 0
  const list = episodes.filter((episode) => special(episode) === special(current))
  const at = list.findIndex((episode) => episode.id === current.id)
  return at < 0 ? undefined : list[at + 1]
}

/** An episode's number within its season and within the whole show. Some shows never restart their numbering. */
export function countEpisodes(episodes: Title[], { season, episode }: Title): { episode?: number; absolute?: number } {
  if (!season || !episode) return { episode }
  const numbers = (wanted: number) => episodes.filter((each) => each.season === wanted && each.episode).map((each) => each.episode!)
  const before = season > 1 ? Math.max(0, ...numbers(season - 1)) : 0
  if (before && Math.min(...numbers(season)) === before + 1) return { episode: episode - before, absolute: episode }
  let absolute = episode
  for (let earlier = 1; earlier < season; earlier++) {
    const count = Math.max(0, ...numbers(earlier))
    if (!count) return { episode } // A missing season makes the total a guess.
    absolute += count
  }
  return { episode, absolute }
}

/** Far enough in to count, the same as Jellyfin's own rule, or into the credits. */
export const isFinished = (positionMs: number, durationMs: number, segments: Segment[]) =>
  durationMs > 0 && (positionMs >= durationMs * 0.9 || segments.some(({ kind, startMs }) => kind === 'credits' && startMs > durationMs / 2 && positionMs >= startMs))

/** Skipping the last second of a segment isn't worth a button. */
export const segmentAt = (segments: Segment[], positionMs: number) => segments.find(({ startMs, endMs }) => positionMs >= startMs && positionMs < endMs - 1000)

/** Languages for the next episode, following any track changed along the way. */
export function languagesAfter(languages: Languages, started: { audio?: Track; subtitles?: Track }, ended: { audio?: Track; subtitles?: Track }): Languages {
  const code = (track: Track) => ['eng', 'fre', 'jpn', 'kor'].find((language) => speaks(track, language)) ?? track.language
  return {
    audio: ended.audio && ended.audio !== started.audio ? code(ended.audio) : languages.audio,
    subtitles: ended.subtitles === started.subtitles ? languages.subtitles : ended.subtitles ? code(ended.subtitles) : 'off',
  }
}
