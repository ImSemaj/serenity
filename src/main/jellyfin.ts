import { createHash } from 'node:crypto'
import type { Title } from '../shared/types'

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
  externalSubtitles: { url: string; title: string; language: string }[]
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
    readonly code?: 'mpv-missing' | 'signed-out',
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
    const server = cleanServer(address)
    if (!userName.trim()) throw new FriendlyError('Enter your Jellyfin username.')

    const info = await request(fetchFn, `${server}/System/Info/Public`)
    const about = (await info.json().catch(() => null)) as { ServerName?: string; Version?: string } | null
    if (!info.ok || !about?.Version) throw new FriendlyError('Something answered at that address, but it isn’t Jellyfin.')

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
      { server, serverName: about.ServerName ?? 'Jellyfin', userId: body.User.Id, userName: body.User.Name, deviceId, token: body.AccessToken },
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

  async continueWatching(): Promise<Title[]> {
    return this.titles('/UserItems/Resume', { mediaTypes: 'Video', limit: '12' })
  }

  async search(term: string): Promise<Title[]> {
    // Jellyfin 12 only looks inside folders when the item types are named.
    return this.titles('/Items', { searchTerm: term, recursive: 'true', includeItemTypes: 'Movie,Series,Episode', limit: '30' })
  }

  async episodes(seriesId: string): Promise<Title[]> {
    return this.titles(`/Shows/${encodeURIComponent(seriesId)}/Episodes`, { isMissing: 'false' })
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
      externalSubtitles: (source.MediaStreams ?? [])
        .filter((stream) => stream.Type === 'Subtitle' && stream.IsExternal)
        .map((stream) => ({
          url: `${server}/Videos/${encodeURIComponent(itemId)}/${encodeURIComponent(source.Id)}/Subtitles/${stream.Index}/0/Stream.${subtitleExtension(stream.Codec)}`,
          title: stream.DisplayTitle ?? '',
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

  private async titles(path: string, query: Record<string, string>): Promise<Title[]> {
    const params = new URLSearchParams({ userId: this.session.userId, enableUserData: 'true', ...query })
    const { Items } = await this.json<{ Items?: ItemDto[] }>(`${path}?${params}`)
    return (Items ?? []).map(toTitle)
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
    if (!response.ok) throw new FriendlyError(`Jellyfin returned an error (${response.status}).`)
    return response
  }
}

interface CallOptions {
  method?: string
  body?: unknown
}

interface ItemDto {
  Id: string
  Type: Title['kind']
  Name: string
  SeriesName?: string
  SeriesId?: string
  ParentIndexNumber?: number
  IndexNumber?: number
  ProductionYear?: number
  RunTimeTicks?: number
  UserData?: { PlaybackPositionTicks?: number; Played?: boolean }
}

interface PlaybackInfoDto {
  PlaySessionId?: string
  MediaSources?: {
    Id: string
    MediaStreams?: { Type: string; Index: number; Codec?: string; Language?: string; DisplayTitle?: string; IsExternal?: boolean }[]
  }[]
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
})

function subtitleExtension(codec?: string) {
  const name = (codec ?? 'srt').toLowerCase()
  if (name === 'subrip') return 'srt'
  if (name === 'webvtt') return 'vtt'
  return name
}

async function request(fetchFn: Fetch, url: string, init: RequestInit = {}): Promise<Response> {
  try {
    return await fetchFn(url, { ...init, signal: AbortSignal.timeout(10_000) })
  } catch {
    // The original error can hold the address and headers, so it is not passed on.
    throw new FriendlyError('Can’t reach Jellyfin. Check the address and that the server is running.')
  }
}
