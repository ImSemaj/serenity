import { DEFAULTS, languagesFor, plain } from './defaults'
import type { Languages, LibraryInfo } from './types'

export type TopRow = 'watching' | 'recent' | 'pick'
export type Source = 'recent' | 'unwatched' | 'random'
export type Size = 'small' | 'medium' | 'large'

export interface LibrarySettings extends LibraryInfo {
  /** Has its own row on the home screen. */
  shown: boolean
  /** Feeds the media bar, Recently added and Can't decide? */
  used: boolean
  languages: Languages
}

export interface Settings {
  topRows: { id: TopRow; shown: boolean }[]
  /** Every library on the server, in home screen order. */
  libraries: LibrarySettings[]
  source: Source
  /** 0 keeps the media bar still. */
  rotateSeconds: number
  matchColors: boolean
  size: Size
  useMpvConfig: boolean
  discord: boolean
}

export const SCALES: Record<Size, number> = { small: 0.82, medium: 1, large: 1.2 }
export const ROTATIONS = [6, 9, 15, 0]
const TOP_ROWS: TopRow[] = ['watching', 'recent', 'pick']
const SOURCES: Source[] = ['recent', 'unwatched', 'random']

/**
 * What was saved, with anything missing or damaged replaced by its default.
 * Pass the server's libraries when they're known: new ones are added, and removed ones dropped.
 */
export function settingsFrom(saved: Partial<Settings> = {}, libraries?: LibraryInfo[]): Settings {
  const flag = (value: unknown, usual: boolean) => (typeof value === 'boolean' ? value : usual)
  const topRows = (Array.isArray(saved.topRows) ? saved.topRows : []).filter((row, index, rows) => TOP_ROWS.includes(row?.id) && rows.findIndex((other) => other?.id === row.id) === index)
  return {
    topRows: [...topRows.map(({ id, shown }) => ({ id, shown: flag(shown, true) })), ...TOP_ROWS.filter((id) => !topRows.some((row) => row.id === id)).map((id) => ({ id, shown: true }))],
    libraries: librariesFrom(Array.isArray(saved.libraries) ? saved.libraries : [], libraries),
    source: SOURCES.includes(saved.source!) ? saved.source! : 'recent',
    rotateSeconds: ROTATIONS.includes(saved.rotateSeconds!) ? saved.rotateSeconds! : DEFAULTS.rotateSeconds,
    matchColors: flag(saved.matchColors, true),
    size: Object.hasOwn(SCALES, saved.size ?? '') ? saved.size! : 'medium',
    useMpvConfig: flag(saved.useMpvConfig, true),
    discord: flag(saved.discord, true),
  }
}

function librariesFrom(saved: LibrarySettings[], libraries?: LibraryInfo[]): LibrarySettings[] {
  if (!libraries) return saved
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
          id: library.id,
          name: library.name,
        },
      }
    })
    .sort((a, b) => a.place - b.place || a.setting.name.localeCompare(b.setting.name))
    .map(({ setting }) => setting)
}
