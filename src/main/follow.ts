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
