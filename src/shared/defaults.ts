import type { Languages } from './types'

/** Used until the settings page exists. Libraries are matched by name, whatever the case. */
export const DEFAULTS = {
  /** Library rows on the home screen, in order. Every other library starts hidden. */
  rows: ['Movies', 'TV Shows', 'Anime', 'Anime Movies'],
  rotateSeconds: 9,
}

const JAPANESE: Languages = { audio: 'jpn', subtitles: 'eng' }
const KOREAN: Languages = { audio: 'kor', subtitles: 'eng' }
const FRENCH: Languages = { audio: 'fre', subtitles: 'fre' }
const ENGLISH: Languages = { audio: 'eng', subtitles: 'off' }

const LANGUAGES: Record<string, Languages> = {
  anime: JAPANESE,
  'anime movies': JAPANESE,
  'japan movies': JAPANESE,
  'korean movies': KOREAN,
  'korean tv shows': KOREAN,
  'film francais': FRENCH,
  'series francaises': FRENCH,
  movies: ENGLISH,
  'tv shows': ENGLISH,
}

/** An unknown library keeps the file's own audio, with English subtitles. */
export const languagesFor = (library?: string): Languages => LANGUAGES[plain(library ?? '')] ?? { audio: '', subtitles: 'eng' }

/** Lower case and without accents, so "Séries Françaises" matches "Series Francaises". */
export const plain = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').trim().toLowerCase()
