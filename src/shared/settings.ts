import { DEFAULTS, languagesFor, plain, syncsAniList } from './defaults'
import type { Languages, LibraryInfo } from './types'

export type TopRow = 'watching' | 'recent' | 'pick'
export type Source = 'recent' | 'unwatched' | 'random'
/** What happens when an intro or recap starts. */
export type Intros = 'skip' | 'button' | 'play'
export type Background = 'artwork' | 'dark' | 'black'
export type Size = 'small' | 'medium' | 'large'

export type SortBy = 'name' | 'added' | 'year' | 'rating' | 'runtime'
export interface Sort {
  by: SortBy
  descending: boolean
}

export interface LibrarySettings extends LibraryInfo {
  /** Has its own row on the home screen. */
  shown: boolean
  /** Feeds the media bar, Recently added and Can't decide? */
  used: boolean
  languages: Languages
  /** How its page is sorted, as last chosen there. */
  sort: Sort
  /** Finishing something here updates AniList. */
  anilist: boolean
}

export interface Settings {
  topRows: { id: TopRow; shown: boolean }[]
  /** Every library on the server, in home screen order. */
  libraries: LibrarySettings[]
  source: Source
  /** 0 keeps the media bar still. */
  rotateSeconds: number
  background: Background
  /** How the page with every library is sorted. */
  sort: Sort
  size: Size
  /** How big subtitles are in mpv. */
  subtitleSize: Size
  useMpvConfig: boolean
  /** Start the next episode when one ends. */
  autoplay: boolean
  intros: Intros
  discord: boolean
  /** Install new versions of Serenity when it closes. */
  updates: boolean
}

export const SCALES: Record<Size, number> = { small: 0.82, medium: 1, large: 1.2 }
/** Multiplies the size from mpv, or from the person's mpv.conf, so large is the size mpv would draw anyway. */
export const SUBTITLE_SCALES: Record<Size, number> = { small: 0.65, medium: 0.8, large: 1 }
/** 'artwork' takes a deep shade from the picture instead. */
export const GROUNDS: Record<Background, string | undefined> = { artwork: undefined, dark: '#0b0c0e', black: '#000000' }
export const ROTATIONS = [6, 9, 15, 0]
const TOP_ROWS: TopRow[] = ['watching', 'recent', 'pick']
/** Each way to sort, and what its two directions are called. */
export const SORTS: Record<SortBy, { name: string; up: string; down: string }> = {
  name: { name: 'Name', up: 'A to Z', down: 'Z to A' },
  added: { name: 'Date added', up: 'Oldest first', down: 'Newest first' },
  year: { name: 'Release year', up: 'Oldest first', down: 'Newest first' },
  rating: { name: 'Rating', up: 'Lowest first', down: 'Highest first' },
  runtime: { name: 'Length', up: 'Shortest first', down: 'Longest first' },
}
const INTROS: Intros[] = ['skip', 'button', 'play']
const SOURCES: Source[] = ['recent', 'unwatched', 'random']

/**
 * What was saved, with anything missing or damaged replaced by its default.
 * Pass the server's libraries when they're known: new ones are added, and removed ones dropped.
 */
export function settingsFrom(saved: Partial<Settings> & { matchColors?: boolean } = {}, libraries?: LibraryInfo[]): Settings {
  const flag = (value: unknown, usual: boolean) => (typeof value === 'boolean' ? value : usual)
  const topRows = (Array.isArray(saved.topRows) ? saved.topRows : []).filter((row, index, rows) => TOP_ROWS.includes(row?.id) && rows.findIndex((other) => other?.id === row.id) === index)
  return {
    topRows: [...topRows.map(({ id, shown }) => ({ id, shown: flag(shown, true) })), ...TOP_ROWS.filter((id) => !topRows.some((row) => row.id === id)).map((id) => ({ id, shown: true }))],
    libraries: librariesFrom(Array.isArray(saved.libraries) ? saved.libraries : [], libraries),
    source: SOURCES.includes(saved.source!) ? saved.source! : 'recent',
    rotateSeconds: ROTATIONS.includes(saved.rotateSeconds!) ? saved.rotateSeconds! : DEFAULTS.rotateSeconds,
    // Before 0.4 this was a switch called matchColors.
    background: Object.hasOwn(GROUNDS, saved.background ?? '') ? saved.background! : saved.matchColors === false ? 'dark' : 'artwork',
    sort: sortFrom(saved.sort),
    size: Object.hasOwn(SCALES, saved.size ?? '') ? saved.size! : 'medium',
    autoplay: flag(saved.autoplay, true),
    intros: INTROS.includes(saved.intros!) ? saved.intros! : 'button',
    subtitleSize: Object.hasOwn(SUBTITLE_SCALES, saved.subtitleSize ?? '') ? saved.subtitleSize! : 'medium',
    useMpvConfig: flag(saved.useMpvConfig, true),
    discord: flag(saved.discord, true),
    updates: flag(saved.updates, true),
  }
}

const sortFrom = (saved?: Sort): Sort => (saved && Object.hasOwn(SORTS, saved.by) ? { by: saved.by, descending: saved.descending === true } : { by: 'name', descending: false })

function librariesFrom(saved: LibrarySettings[], libraries?: LibraryInfo[]): LibrarySettings[] {
  if (!libraries) return saved.map((library) => ({ ...library, sort: sortFrom(library.sort), anilist: library.anilist ?? syncsAniList(library.name) }))
  // A library that was deleted and made again has a new ID but the same name.
  const match = (library: LibraryInfo) => saved.find(({ id }) => id === library.id) ?? saved.find(({ name }) => plain(name) === plain(library.name))
  const usual = (library: LibraryInfo) => {
    const place = DEFAULTS.rows.findIndex((name) => plain(name) === plain(library.name))
    return place < 0 ? DEFAULTS.rows.length : place
  }
  return libraries
    .map((library) => {
      const before = match(library)
      return {
        place: before ? saved.indexOf(before) : saved.length + usual(library),
        setting: {
          shown: before?.shown ?? usual(library) < DEFAULTS.rows.length,
          used: before?.used ?? true,
          languages: before?.languages ?? languagesFor(library.name),
          sort: sortFrom(before?.sort),
          anilist: before?.anilist ?? syncsAniList(library.name),
          id: library.id,
          name: library.name,
        },
      }
    })
    .sort((a, b) => a.place - b.place || a.setting.name.localeCompare(b.setting.name))
    .map(({ setting }) => setting)
}
