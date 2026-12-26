import type { Languages } from './types'

export interface Track {
  /** Jellyfin's number for it. */
  index: number
  kind: 'audio' | 'subtitles'
  /** Three-letter code, or empty when the file doesn't say. */
  language: string
  label: string
  /** A subtitle file stored next to the video. */
  external: boolean
  isDefault: boolean
  /** Subtitles with their own fonts, colors and places on screen (ASS). */
  styled: boolean
  /** Commentary, or subtitles that only cover signs, songs or a few lines. Never picked over a full track. */
  partial: boolean
}

export interface MediaFile {
  /** Such as "1080p, H.264, 3.8 GB". */
  quality: string
  tracks: Track[]
}

/** Tracks chosen by hand on the details page. Anything missing follows settings, and null means no subtitles. */
export interface TrackPicks {
  audio?: number
  subtitles?: number | null
}

/** Files name the same language in different ways. */
export const CODES: Record<string, string[]> = { eng: ['eng', 'en'], fre: ['fre', 'fra', 'fr'], jpn: ['jpn', 'ja'], kor: ['kor', 'ko'] }

export const speaks = (track: Track, language: string) => (CODES[language] ?? [language]).includes(track.language.split('-')[0]!)

/** The tracks to play. Subtitles come back undefined when they're off, or when the file has none that fit. */
export function chooseTracks(tracks: Track[], languages: Languages, picks: TrackPicks = {}): { audio?: Track; subtitles?: Track } {
  const audio = tracks.filter((track) => track.kind === 'audio')
  const subtitles = tracks.filter((track) => track.kind === 'subtitles')
  const picked = (list: Track[], index?: number | null) => list.find((track) => track.index === index)
  // Styled subtitles win over the file's default, because plain ones are often the default next to them.
  const best = (list: Track[]) => list.toSorted((a, b) => Number(a.partial) - Number(b.partial) || Number(b.styled) - Number(a.styled) || Number(b.isDefault) - Number(a.isDefault))[0]
  const matching = (list: Track[], language: string) => (language ? best(list.filter((track) => speaks(track, language))) : undefined)
  // A default track with no language is probably the one the file's maker meant.
  const unnamed = best(subtitles.filter((track) => !track.language && track.isDefault))
  return {
    audio: picked(audio, picks.audio) ?? matching(audio, languages.audio) ?? best(audio),
    subtitles: picks.subtitles === null || (picks.subtitles === undefined && languages.subtitles === 'off') ? undefined : (picked(subtitles, picks.subtitles) ?? matching(subtitles, languages.subtitles) ?? unnamed),
  }
}
