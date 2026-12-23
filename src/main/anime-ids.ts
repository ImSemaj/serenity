import { mkdir, readFile, rename, stat, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'
import type { Fetch } from './jellyfin'

/** Community list of which AniList entry each TheTVDB or TMDB season is. */
const LIST_URL = 'https://raw.githubusercontent.com/Fribb/anime-lists/master/anime-list-full.json'
const FRESH_MS = 7 * 86_400_000

type Provider = 'tvdb' | 'tmdb'

export interface AnimeEntry {
  anilist: number
  type: string
  tvdb?: number
  /** A show's ID, not a movie's. */
  tmdb?: number
  movies?: number[]
  imdb?: string[]
  season?: Partial<Record<Provider, number>>
  /** How many episodes of that season come before this entry. */
  offset?: Partial<Record<Provider, number>>
}

/** Something finished, with every way to look it up. */
export interface Watched {
  name: string
  kind: 'Movie' | 'Episode'
  /** When it was finished. */
  at: number
  anilist?: number
  tvdb?: number
  tmdb?: number
  imdb?: string
  season?: number
  /** Counted from the start of its season. */
  episode?: number
  /** Counted from the very first episode. */
  absolute?: number
}

export interface Candidate {
  anilist: number
  progress: number
}

/** The AniList entries this could be, best first. Anything unclear is left out, because a wrong update is worse than none. */
export function candidates(list: AnimeEntry[], watched: Watched): Candidate[] {
  if (watched.kind === 'Movie') {
    if (watched.anilist) return [{ anilist: watched.anilist, progress: 1 }]
    const found = list.filter(
      (entry) => (watched.tmdb && entry.movies?.includes(watched.tmdb)) || (watched.imdb && entry.type === 'MOVIE' && entry.imdb?.includes(watched.imdb)),
    )
    const ids = new Set(found.map((entry) => entry.anilist))
    return ids.size === 1 ? [{ anilist: found[0]!.anilist, progress: 1 }] : []
  }

  const { season, episode, absolute } = watched
  if (!season || !episode) return [] // Specials are numbered differently everywhere.
  const found: Candidate[] = []
  for (const provider of ['tvdb', 'tmdb'] as const) {
    const show = list.filter((entry) => entry.type !== 'MOVIE' && watched[provider] !== undefined && entry[provider] === watched[provider])
    const inSeason = show.filter((entry) => entry.season?.[provider] === season && offsetOf(entry, provider) < episode)
    if (inSeason.length) {
      const latest = Math.max(...inSeason.map((entry) => offsetOf(entry, provider)))
      const match = clearest(inSeason.filter((entry) => offsetOf(entry, provider) === latest))
      if (match) found.push({ anilist: match.anilist, progress: episode - latest })
    } else if (!show.some((entry) => entry.season?.[provider])) {
      // Long runners such as One Piece are a single AniList entry.
      const match = clearest(show)
      if (match && absolute) found.push({ anilist: match.anilist, progress: absolute })
    }
  }
  return found.filter((each, index) => found.findIndex((other) => other.anilist === each.anilist && other.progress === each.progress) === index)
}

const offsetOf = (entry: AnimeEntry, provider: Provider) => entry.offset?.[provider] ?? 0

/** The one entry of the most likely kind, unless there are several. */
function clearest(entries: AnimeEntry[]): AnimeEntry | undefined {
  for (const type of ['TV', 'ONA', 'OVA', 'SPECIAL']) {
    const ofType = entries.filter((entry) => entry.type === type)
    if (ofType.length) return new Set(ofType.map((entry) => entry.anilist)).size === 1 ? ofType[0] : undefined
  }
  return undefined
}

interface Listed {
  type?: string
  anilist_id?: number
  tvdb_id?: number
  themoviedb_id?: { tv?: number | number[]; movie?: number | number[] }
  imdb_id?: string | string[]
  season?: AnimeEntry['season']
  episode_offset?: AnimeEntry['offset']
}

/** Keeps a small copy of the list on disk, and fetches it again once a week. */
export class AnimeIds {
  private list?: AnimeEntry[]

  constructor(
    private readonly file: string,
    private readonly fetchFn: Fetch,
  ) {}

  async load(): Promise<AnimeEntry[]> {
    const age = await stat(this.file).then(({ mtimeMs }) => Date.now() - mtimeMs, () => Infinity)
    if (this.list && age < FRESH_MS) return this.list
    if (age < FRESH_MS) {
      const saved = await this.saved()
      if (saved) return (this.list = saved)
    }
    try {
      const response = await this.fetchFn(LIST_URL, { signal: AbortSignal.timeout(60_000) })
      if (!response.ok) throw new Error(String(response.status))
      this.list = shrink((await response.json()) as Listed[])
      await mkdir(dirname(this.file), { recursive: true })
      await writeFile(`${this.file}.new`, JSON.stringify(this.list))
      await rename(`${this.file}.new`, this.file)
      return this.list
    } catch (error) {
      // An older copy is nearly as good.
      const saved = this.list ?? (await this.saved())
      if (saved) return (this.list = saved)
      throw error
    }
  }

  private saved(): Promise<AnimeEntry[] | undefined> {
    return readFile(this.file, 'utf8').then((text) => JSON.parse(text) as AnimeEntry[], () => undefined).catch(() => undefined)
  }
}

export function shrink(listed: Listed[]): AnimeEntry[] {
  const all = <T>(value?: T | T[]) => (value === undefined ? [] : Array.isArray(value) ? value : [value])
  return listed.flatMap(({ type = '', anilist_id, tvdb_id, themoviedb_id, imdb_id, season, episode_offset }) => {
    if (!anilist_id || !(tvdb_id || themoviedb_id || imdb_id)) return []
    const movies = all(themoviedb_id?.movie)
    return [{ anilist: anilist_id, type, tvdb: tvdb_id, tmdb: all(themoviedb_id?.tv)[0], ...(movies.length && { movies }), ...(type === 'MOVIE' && { imdb: all(imdb_id) }), season, offset: episode_offset }]
  })
}
