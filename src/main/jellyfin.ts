import { createHash } from 'node:crypto'
import { type Genre, mergeGenres } from '../shared/genres'
import type { Settings, SortBy } from '../shared/settings'
import type { Browse, Collection, Details, ErrorCode, Home, LibraryInfo, Page, Person, Title } from '../shared/types'
import type { Track } from '../shared/tracks'
import { artUrl, imagesFor, type ItemImages } from './art'
import type { Watched } from './anime-ids'
import { countEpisodes, nextEpisode, type Segment } from './follow'
import { fileFrom, type SourceDto } from './media-file'

export type Fetch = (url: string, init?: RequestInit) => Promise<Response>

export interface Session {
  server: string
  serverName: string
  userId: string
  userName: string
  deviceId: string
  token: string
}

/** What mpv needs to play a title, and what Jellyfin needs to track it. */
export interface PlayInfo {
  url: string
  sourceId: string
  playSessionId?: string
  tracks: Track[]
  externalSubtitles: { index: number; url: string; title: string; language: string }[]
}

export interface Progress {
  itemId: string
  sourceId: string
  playSessionId?: string
  positionMs: number
  paused: boolean
}

/** An error whose message is written for the person using the app. */
export class FriendlyError extends Error {
  constructor(
    message: string,
    readonly code?: ErrorCode,
  ) {
    super(message)
  }
}

const TICKS_PER_MS = 10_000
export const toTicks = (ms: number) => Math.max(0, Math.round(ms)) * TICKS_PER_MS
export const toMs = (ticks?: number | null) => Math.round((ticks ?? 0) / TICKS_PER_MS)

/** Accepts what people paste: no scheme, a trailing slash, or the web client's address. */
export function cleanServer(input: string): string {
  const text = input.trim()
  if (!text) throw new FriendlyError('Enter your Jellyfin address.')
  let url: URL
  try {
    url = new URL(/^https?:\/\//i.test(text) ? text : `http://${text}`)
  } catch {
    throw new FriendlyError('That address doesn’t look right. Try something like 192.168.1.10:8096.')
  }
  return (url.origin + url.pathname).replace(/\/web(\/.*)?$/i, '').replace(/\/+$/, '')
}

/** An address inside the home or a private network, where plain http is normal. */
function isLocal(host: string): boolean {
  if (host.startsWith('[')) return host === '[::1]' || /^\[(f[cd]|fe[89ab])/.test(host)
  const [a = 0, b = 0] = host.split('.').map(Number)
  if (/^\d+(\.\d+){3}$/.test(host)) return a === 10 || a === 127 || (a === 192 && b === 168) || (a === 172 && b >= 16 && b < 32) || (a === 169 && b === 254) || (a === 100 && b >= 64 && b < 128)
  return !host.includes('.') || /\.(local|localhost|localdomain|lan|home|internal|home\.arpa)$/.test(host)
}

/** The addresses to try, best first. https always comes first, and plain http to the internet has to be typed out. */
export function addressesFor(input: string): string[] {
  const typed = /^(https?):\/\//i.exec(input.trim())?.[1]?.toLowerCase()
  const address = cleanServer(input)
  if (typed === 'https') return [address]
  const secure = address.replace(/^http:/, 'https:')
  return typed === 'http' || isLocal(new URL(address).hostname) ? [secure, address] : [secure]
}

/** Finds Jellyfin at one of these addresses, before anything private is sent there. */
async function findServer(addresses: string[], fetchFn: Fetch): Promise<{ server: string; name: string }> {
  let answered = false
  for (const server of addresses) {
    const info = await request(fetchFn, `${server}/System/Info/Public`).catch(() => undefined)
    if (!info) continue
    answered = true
    const about = (await info.json().catch(() => null)) as { ServerName?: string; Version?: string } | null
    if (info.ok && about?.Version) return { server, name: about.ServerName ?? 'Jellyfin' }
  }
  if (answered) throw new FriendlyError('Something answered at that address, but it isn’t Jellyfin.')
  if (addresses.every((address) => address.startsWith('https:'))) throw new FriendlyError('Can’t reach Jellyfin securely at that address. Check it, or start it with http:// to connect without encryption.')
  throw new FriendlyError(UNREACHABLE)
}

/** Jellyfin allows one sign-in per device ID, so each user on this PC gets their own. */
export const deviceIdFor = (installId: string, userName: string) =>
  createHash('sha256').update(`${installId}:${userName.toLowerCase()}`).digest('hex').slice(0, 32)

export function authHeader(deviceId: string, version: string, token?: string): string {
  const parts = { Client: 'Serenity', Device: 'Serenity Desktop', DeviceId: deviceId, Version: version, ...(token && { Token: token }) }
  return `MediaBrowser ${Object.entries(parts)
    .map(([key, value]) => `${key}="${encodeURIComponent(value)}"`)
    .join(', ')}`
}

export class Jellyfin {
  constructor(
    readonly session: Session,
    private readonly version: string,
    private readonly fetchFn: Fetch,
  ) {}

  static async signIn(address: string, userName: string, password: string, installId: string, version: string, fetchFn: Fetch): Promise<Jellyfin> {
    const addresses = addressesFor(address)
    if (!userName.trim()) throw new FriendlyError('Enter your Jellyfin username.')
    const { server, name } = await findServer(addresses, fetchFn)

    const deviceId = deviceIdFor(installId, userName.trim())
    const response = await request(fetchFn, `${server}/Users/AuthenticateByName`, {
      method: 'POST',
      headers: { Authorization: authHeader(deviceId, version), 'Content-Type': 'application/json' },
      body: JSON.stringify({ Username: userName.trim(), Pw: password }),
    })
    if (response.status === 401) throw new FriendlyError('That username or password is wrong.')
    if (!response.ok) throw new FriendlyError(`Jellyfin couldn’t sign you in (error ${response.status}).`)

    const body = (await response.json()) as { AccessToken: string; User: { Id: string; Name: string } }
    return new Jellyfin(
      { server, serverName: name, userId: body.User.Id, userName: body.User.Name, deviceId, token: body.AccessToken },
      version,
      fetchFn,
    )
  }

  get authorization() {
    return authHeader(this.session.deviceId, this.version, this.session.token)
  }

  async signOut() {
    await this.call('/Sessions/Logout', { method: 'POST' })
  }

  /** Everything the home screen shows, asked for in one go. */
  async home({ libraries, source }: Pick<Settings, 'libraries' | 'source'>): Promise<Home> {
    const used = libraries.filter((library) => library.used)
    /** Titles from the libraries in use. One request covers them all, unless some are left out. */
    const pool = async (query: Record<string, string>) => {
      const places = used.length === libraries.length ? [{}] : used.map(({ id }) => ({ parentId: id }))
      return (await Promise.all(places.map((place) => this.optional(this.titles('/Items', { ...TITLES, ...place, ...query }))))).flat()
    }
    const [watching, picks, featured, ...shelves] = await Promise.all([
      this.optional(this.continueWatching()),
      pool({ sortBy: 'Random', isPlayed: 'false', limit: '12' }).then(shuffle),
      source === 'random' ? pool({ sortBy: 'Random', limit: '40' }).then(shuffle)
      : source === 'unwatched' ? pool({ sortBy: 'DateCreated', sortOrder: 'Descending', isPlayed: 'false', limit: '40' }).then(newestFirst)
      : [],
      ...libraries.map(async ({ id, name }) => ({ id, name, titles: await this.optional(this.newest(id)) })),
    ])
    const newest = newestFirst(shelves.filter(({ id }) => used.some((library) => library.id === id)).flatMap((shelf) => shelf.titles))
    const hasBackdrop = (title: Title) => title.images.backdrop
    const chosen = featured.filter(hasBackdrop)
    return {
      featured: (chosen.length ? chosen : newest.filter(hasBackdrop)).slice(0, 15),
      watching,
      recent: newest.slice(0, 20),
      picks: picks.filter(hasBackdrop).slice(0, 12),
      shelves,
    }
  }

  async libraries(): Promise<LibraryInfo[]> {
    const { Items } = await this.json<{ Items?: { Id: string; Name: string; CollectionType?: string }[] }>(`/UserViews?userId=${this.session.userId}`)
    return (Items ?? [])
      .filter(({ CollectionType }) => !CollectionType || CollectionType === 'movies' || CollectionType === 'tvshows')
      .map(({ Id, Name }) => ({ id: Id, name: Name }))
  }

  /** What's half watched and the next episode of shows in progress, mixed by when you last watched. One card per show. */
  async continueWatching(): Promise<Title[]> {
    const since = new Date(Date.now() - 365 * 86_400_000).toISOString()
    const [resume, next, watched] = await Promise.all([
      this.titles('/UserItems/Resume', { mediaTypes: 'Video', limit: '20' }),
      this.optional(this.titles('/Shows/NextUp', { limit: '20', enableResumable: 'false', nextUpDateCutoff: since })),
      // Jellyfin doesn't say when a next episode's show was last watched, so its latest watched episode has to.
      this.optional(this.titles('/Items', { recursive: 'true', includeItemTypes: 'Episode', isPlayed: 'true', sortBy: 'DatePlayed', sortOrder: 'Descending', limit: '200', fields: 'DateCreated', enableImages: 'false' })),
    ])
    const oldest = watched.at(-1)?.lastPlayed ?? 0
    const dated = next.map((title) => ({ ...title, lastPlayed: watched.find((episode) => episode.showId === title.showId)?.lastPlayed ?? oldest }))
    const seen = new Set<string>()
    return [...resume, ...dated].sort((a, b) => b.lastPlayed - a.lastPlayed).filter((title) => {
      const id = title.showId ?? title.id
      return !seen.has(id) && seen.add(id)
    })
  }

  private newest(libraryId: string) {
    return this.titles('/Items', { ...TITLES, parentId: libraryId, sortBy: 'DateLastContentAdded,DateCreated', sortOrder: 'Descending', limit: '20' })
  }

  async browse({ library, sort, genre, unwatched }: Browse, start: number): Promise<Page> {
    const keys = SORT_KEYS[sort.by]
    const direction = sort.descending ? 'Descending' : 'Ascending'
    return this.page('/Items', {
      ...TITLES,
      ...(library && { parentId: library }),
      ...(genre && { genreIds: genre }),
      ...(unwatched && { isPlayed: 'false' }),
      // Titles that tie are in name order.
      sortBy: sort.by === 'name' ? 'SortName' : [...keys, 'SortName'].join(),
      sortOrder: sort.by === 'name' ? direction : [...keys.map(() => direction), 'Ascending'].join(),
      startIndex: String(start),
      limit: '60',
    })
  }

  /** The genres found in one library, or in all of them. */
  async genres(library?: string): Promise<Genre[]> {
    const params = new URLSearchParams({ userId: this.session.userId, includeItemTypes: 'Movie,Series', sortBy: 'SortName', enableImages: 'false', ...(library && { parentId: library }) })
    const { Items } = await this.json<{ Items?: { Id: string; Name: string }[] }>(`/Genres?${params}`)
    return mergeGenres((Items ?? []).map(({ Id, Name }) => ({ id: Id, name: Name })))
  }

  async search(term: string): Promise<Title[]> {
    return this.titles('/Items', { ...TITLES, searchTerm: term, limit: '60' })
  }

  async details(id: string): Promise<Details> {
    const item = await this.item(id)
    const title = toTitle(item)
    const [episodes, library] = await Promise.all([
      title.kind === 'Series' ? this.episodes(id) : [],
      this.libraryOf(title).catch(() => undefined),
    ])
    const next = title.kind === 'Series' ? upNext(episodes) : title
    const source = next && (next.id === title.id ? item : await this.item(next.id).catch(() => undefined))?.MediaSources?.[0]
    const people = item.People ?? []
    const credit = (label: string, names: (string | undefined)[]) => ({ label, names: [...new Set(names)].filter((name) => name !== undefined).slice(0, 4) })
    return {
      title,
      episodes,
      next,
      file: source && fileFrom(source),
      library,
      certificate: item.OfficialRating ?? '',
      genres: item.Genres ?? [],
      score: item.CommunityRating,
      critics: item.CriticRating,
      cast: people.filter(({ Type }) => Type === 'Actor').slice(0, 24).map((person): Person => ({
        id: person.Id,
        name: person.Name,
        role: person.Role ?? '',
        photo: person.PrimaryImageTag && artUrl(person.Id, 'Primary', person.PrimaryImageTag),
      })),
      credits: [
        credit('Created by', people.filter(({ Type }) => Type === 'Creator').map(({ Name }) => Name)),
        credit('Director', people.filter(({ Type }) => Type === 'Director').map(({ Name }) => Name)),
        credit('Writer', people.filter(({ Type }) => Type === 'Writer').map(({ Name }) => Name)),
        credit('Studio', (item.Studios ?? []).map(({ Name }) => Name)),
      ].filter(({ names }) => names.length > 0),
    }
  }

  /** Titles in your own library that Jellyfin thinks are alike. */
  async similar(id: string): Promise<Title[]> {
    const titles = await this.titles(`/Items/${encodeURIComponent(id)}/Similar`, { limit: '20' })
    return titles.filter(({ kind }) => kind === 'Movie' || kind === 'Series')
  }

  /** The collections a title is in, oldest title first. Ones with nothing else to show are left out. */
  async collections(id: string): Promise<Collection[]> {
    const { Items } = await this.json<{ Items?: { Id: string; Name: string }[] }>(`/Items/${encodeURIComponent(id)}/Collections?userId=${this.session.userId}&limit=4`)
    const found = await Promise.all((Items ?? []).map(async ({ Id, Name }) => ({
      id: Id,
      name: Name,
      titles: (await this.optional(this.titles('/Items', { parentId: Id, collapseBoxSetItems: 'false', sortBy: 'PremiereDate,ProductionYear,SortName', sortOrder: 'Ascending' })))
        .filter((title) => title.id !== id && (title.kind === 'Movie' || title.kind === 'Series')),
    })))
    return found.filter(({ titles }) => titles.length > 0)
  }

  async title(id: string): Promise<Title> {
    return toTitle(await this.item(id))
  }

  private item(id: string) {
    return this.json<FullItemDto>(`/Items/${encodeURIComponent(id)}?userId=${this.session.userId}`)
  }

  async episodeAfter(title: Title): Promise<Title | undefined> {
    if (title.kind !== 'Episode' || !title.showId) return undefined
    return nextEpisode(await this.episodes(title.showId), title)
  }

  private episodes(showId: string) {
    return this.titles(`/Shows/${encodeURIComponent(showId)}/Episodes`, { isMissing: 'false' })
  }

  /** Where the intro, recap and credits are. The Intro Skipper plugin finds them. */
  async segments(id: string): Promise<Segment[]> {
    const { Items } = await this.json<{ Items?: { Type: string; StartTicks: number; EndTicks: number }[] }>(`/MediaSegments/${encodeURIComponent(id)}`)
    const kinds: Record<string, Segment['kind']> = { Intro: 'intro', Recap: 'recap', Outro: 'credits' }
    return (Items ?? []).flatMap(({ Type, StartTicks, EndTicks }) => (kinds[Type] ? [{ kind: kinds[Type], startMs: toMs(StartTicks), endMs: toMs(EndTicks) }] : []))
  }

  /** Everything needed to find a title on AniList. */
  async describe(title: Title, at: number): Promise<Watched> {
    const [item, episodes] = await Promise.all([this.item(title.showId ?? title.id), title.showId ? this.episodes(title.showId) : []])
    const ids = Object.fromEntries(Object.entries(item.ProviderIds ?? {}).map(([provider, id]) => [provider.toLowerCase(), id]))
    const number = (id?: string | null) => Number(id) || undefined
    return {
      name: title.kind === 'Episode' ? `${title.show}${title.season ? ` S${title.season}` : ''} E${title.episode}` : title.name,
      kind: title.kind === 'Episode' ? 'Episode' : 'Movie',
      at,
      anilist: number(ids.anilist),
      tvdb: number(ids.tvdb),
      tmdb: number(ids.tmdb),
      imdb: ids.imdb ?? undefined,
      season: title.season,
      ...countEpisodes(episodes, title),
    }
  }

  async setWatched(id: string, watched: boolean) {
    await this.call(`/UserPlayedItems/${encodeURIComponent(id)}?userId=${this.session.userId}`, { method: watched ? 'POST' : 'DELETE' })
  }

  /** The library a title belongs to, for its audio and subtitle languages. */
  async libraryOf(title: Title): Promise<LibraryInfo | undefined> {
    const id = encodeURIComponent(title.showId ?? title.id)
    const parents = await this.json<{ Id: string; Name: string; Type?: string }[]>(`/Items/${id}/Ancestors?userId=${this.session.userId}`)
    const library = parents.find((parent) => parent.Type === 'CollectionFolder')
    return library && { id: library.Id, name: library.Name }
  }

  /** A picture, by its Jellyfin path. */
  picture(path: string): Promise<Response> {
    return this.call(path)
  }

  async playInfo(itemId: string): Promise<PlayInfo> {
    const { server, userId, deviceId } = this.session
    const info = await this.json<PlaybackInfoDto>(`/Items/${encodeURIComponent(itemId)}/PlaybackInfo?userId=${userId}`, {
      method: 'POST',
      // mpv plays everything, so ask for the original file and never a conversion.
      body: { UserId: userId, EnableDirectPlay: true, EnableDirectStream: true, EnableTranscoding: false, DeviceProfile: { DirectPlayProfiles: [{ Type: 'Video' }] } },
    })
    const source = info.MediaSources?.[0]
    if (!source) throw new FriendlyError('Jellyfin has no playable file for this title.')

    const query = new URLSearchParams({ static: 'true', mediaSourceId: source.Id, deviceId })
    if (info.PlaySessionId) query.set('playSessionId', info.PlaySessionId)
    return {
      url: `${server}/Videos/${encodeURIComponent(itemId)}/stream?${query}`,
      sourceId: source.Id,
      playSessionId: info.PlaySessionId,
      tracks: fileFrom(source).tracks,
      externalSubtitles: (source.MediaStreams ?? [])
        .filter((stream) => stream.Type === 'Subtitle' && stream.IsExternal)
        .map((stream) => ({
          index: stream.Index,
          url: `${server}/Videos/${encodeURIComponent(itemId)}/${encodeURIComponent(source.Id)}/Subtitles/${stream.Index}/0/Stream.${subtitleExtension(stream.Codec)}`,
          title: stream.DisplayTitle ?? stream.Title ?? '',
          language: stream.Language ?? '',
        })),
    }
  }

  /**
   * A poster's public address, from TMDB or whichever source the library uses.
   * Discord needs a picture anyone can load, and this avoids showing people the server's own address.
   */
  async publicPoster(title: Title): Promise<string | undefined> {
    const id = encodeURIComponent(title.showId ?? title.id)
    const { Images } = await this.json<{ Images?: { Url?: string }[] }>(`/Items/${id}/RemoteImages?type=Primary&limit=1`)
    const url = Images?.[0]?.Url
    return url?.startsWith('https://') && url.length <= 256 && !url.startsWith(this.session.server) ? url : undefined
  }

  reportStart = (progress: Progress) => this.report('/Sessions/Playing', progress)
  reportProgress = (progress: Progress) => this.report('/Sessions/Playing/Progress', progress)
  reportStop = (progress: Progress) => this.report('/Sessions/Playing/Stopped', progress)

  private async report(path: string, progress: Progress) {
    await this.call(path, {
      method: 'POST',
      body: {
        ItemId: progress.itemId,
        MediaSourceId: progress.sourceId,
        PlaySessionId: progress.playSessionId,
        PositionTicks: toTicks(progress.positionMs),
        IsPaused: progress.paused,
        IsMuted: false,
        CanSeek: true,
        PlayMethod: 'DirectPlay',
        RepeatMode: 'RepeatNone',
        PlaybackOrder: 'Default',
      },
    })
  }

  private async page(path: string, query: Record<string, string>): Promise<Page> {
    const params = new URLSearchParams({ userId: this.session.userId, enableUserData: 'true', imageTypeLimit: '1', fields: 'Overview,DateCreated,DateLastMediaAdded', ...query })
    const { Items, TotalRecordCount } = await this.json<{ Items?: ItemDto[]; TotalRecordCount?: number }>(`${path}?${params}`)
    return { titles: (Items ?? []).map(toTitle), total: TotalRecordCount ?? 0 }
  }

  private async titles(path: string, query: Record<string, string>): Promise<Title[]> {
    return (await this.page(path, query)).titles
  }

  /** One row failing shouldn't empty the whole screen. */
  private optional(titles: Promise<Title[]>): Promise<Title[]> {
    return titles.catch((error) => {
      if (error instanceof FriendlyError && error.code === 'signed-out') throw error
      return []
    })
  }

  private async json<T>(path: string, options?: CallOptions): Promise<T> {
    return (await this.call(path, options)).json() as Promise<T>
  }

  private async call(path: string, { method = 'GET', body }: CallOptions = {}): Promise<Response> {
    const response = await request(this.fetchFn, this.session.server + path, {
      method,
      headers: { Authorization: this.authorization, ...(body !== undefined && { 'Content-Type': 'application/json' }) },
      ...(body !== undefined && { body: JSON.stringify(body) }),
    })
    if (response.status === 401) throw new FriendlyError('Jellyfin signed you out. Sign in again.', 'signed-out')
    if (response.status === 404) throw new FriendlyError('Jellyfin can’t find that. It may have been deleted.', 'missing')
    if (!response.ok) throw new FriendlyError(`Jellyfin returned an error (${response.status}).`)
    return response
  }
}

const newestFirst = (titles: Title[]) => titles.sort((a, b) => b.added - a.added)
const shuffle = (titles: Title[]) => titles.map((title) => ({ title, at: Math.random() })).sort((a, b) => a.at - b.at).map(({ title }) => title)

const SORT_KEYS: Record<SortBy, string[]> = { name: [], added: ['DateLastContentAdded', 'DateCreated'], year: ['ProductionYear', 'PremiereDate'], rating: ['CommunityRating'], runtime: ['Runtime'] }

/** Jellyfin 12 only looks inside folders when the item types are named. */
const TITLES = { recursive: 'true', includeItemTypes: 'Movie,Series' }

interface CallOptions {
  method?: string
  body?: unknown
}

interface ItemDto extends ItemImages {
  Type: Title['kind']
  Name: string
  SeriesName?: string
  Overview?: string
  DateCreated?: string
  DateLastMediaAdded?: string
  ParentIndexNumber?: number
  IndexNumber?: number
  ProductionYear?: number
  RunTimeTicks?: number
  UserData?: { PlaybackPositionTicks?: number; Played?: boolean; LastPlayedDate?: string }
}

interface FullItemDto extends ItemDto {
  OfficialRating?: string
  CommunityRating?: number
  CriticRating?: number
  Genres?: string[]
  ProviderIds?: Record<string, string | null>
  Studios?: { Name?: string }[]
  People?: { Id: string; Name: string; Role?: string; Type?: string; PrimaryImageTag?: string }[]
  MediaSources?: SourceDto[]
}

interface PlaybackInfoDto {
  PlaySessionId?: string
  MediaSources?: SourceDto[]
}

const toTitle = (item: ItemDto): Title => ({
  id: item.Id,
  kind: item.Type,
  name: item.Name,
  show: item.SeriesName ?? '',
  showId: item.SeriesId,
  season: item.ParentIndexNumber,
  episode: item.IndexNumber,
  year: item.ProductionYear,
  runtimeMs: toMs(item.RunTimeTicks),
  resumeMs: toMs(item.UserData?.PlaybackPositionTicks),
  watched: item.UserData?.Played ?? false,
  overview: item.Overview ?? '',
  lastPlayed: Date.parse(item.UserData?.LastPlayedDate ?? '') || 0,
  added: Date.parse(item.DateLastMediaAdded ?? item.DateCreated ?? '') || 0,
  images: imagesFor(item),
})

/** Carries on from the episode played most recently. Specials don't count. */
export function upNext(episodes: Title[]): Title | undefined {
  const regular = episodes.filter((episode) => episode.season !== 0)
  const list = regular.length ? regular : episodes
  const latest = list.reduce<Title | undefined>((best, episode) => (episode.lastPlayed > 0 && episode.lastPlayed >= (best?.lastPlayed ?? 0) ? episode : best), undefined)
  if (latest) {
    if (latest.resumeMs > 0 || !latest.watched) return latest
    const next = list.slice(list.indexOf(latest) + 1).find((episode) => !episode.watched)
    if (next) return next
  }
  const started = list.findLast((episode) => episode.resumeMs > 0)
  if (started) return started
  const last = list.findLastIndex((episode) => episode.watched)
  return list[last + 1] ?? list[0]
}

function subtitleExtension(codec?: string) {
  const name = (codec ?? 'srt').toLowerCase()
  if (name === 'subrip') return 'srt'
  if (name === 'webvtt') return 'vtt'
  return name
}

const UNREACHABLE = 'Can’t reach Jellyfin. Check the address and that the server is running.'

async function request(fetchFn: Fetch, url: string, init: RequestInit = {}): Promise<Response> {
  try {
    // Electron would send the password or token on to wherever a redirect points, so none are followed.
    return await fetchFn(url, { ...init, redirect: 'error', signal: AbortSignal.timeout(10_000) })
  } catch {
    // The original error can hold the address and headers, so it is not passed on.
    throw new FriendlyError(UNREACHABLE)
  }
}
