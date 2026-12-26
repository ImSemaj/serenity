import type { Genre } from './genres'
import type { Settings, Sort } from './settings'
import type { MediaFile, TrackPicks } from './tracks'

export interface Account {
  server: string
  serverName: string
  userName: string
}

/** Addresses the page can load. Add `?w=` and a width in pixels. */
export interface Images {
  poster?: string
  backdrop?: string
  logo?: string
  /** A wide picture, for cards when there is no backdrop. */
  still?: string
}

export interface Title {
  id: string
  kind: 'Movie' | 'Series' | 'Episode'
  name: string
  /** Show name for an episode, otherwise empty. */
  show: string
  showId?: string
  season?: number
  episode?: number
  year?: number
  runtimeMs: number
  resumeMs: number
  watched: boolean
  overview: string
  /** When it was last played, or 0. */
  lastPlayed: number
  /** When it, or its newest episode, was added. */
  added: number
  images: Images
}

export interface LibraryInfo {
  id: string
  name: string
}

export interface Home {
  featured: Title[]
  watching: Title[]
  recent: Title[]
  picks: Title[]
  /** The newest titles of every library, shown or not. */
  shelves: (LibraryInfo & { titles: Title[] })[]
}

export interface Details {
  title: Title
  episodes: Title[]
  /** What the main button plays: the movie, or the episode you're up to. */
  next?: Title
  /** What's in the file the main button plays. */
  file?: MediaFile
  /** Decides which languages it plays in. */
  library?: LibraryInfo
  /** Languages kept from when a track was changed in this show. They replace the library's. */
  remembered?: Languages
  /** Such as "PG-13". */
  certificate: string
  genres: string[]
  /** Out of 10. */
  score?: number
  /** Out of 100. */
  critics?: number
  cast: Person[]
  credits: { label: string; names: string[] }[]
}

/** A set of titles that belong together, such as a film series. */
export interface Collection {
  id: string
  name: string
  titles: Title[]
}

export interface Person {
  id: string
  name: string
  role: string
  photo?: string
}

/** Which titles a library page shows. */
export interface Browse {
  /** Every library when missing. */
  library?: string
  sort: Sort
  /** A genre's ID, as `genres` gives it. */
  genre?: string
  unwatched: boolean
}

export interface Page {
  titles: Title[]
  total: number
}

export interface Languages {
  /** Three-letter code. An empty string leaves the choice to the file. */
  audio: string
  /** Three-letter code, or 'off'. */
  subtitles: string
}

export interface NowPlaying {
  item: Title
  title: string
  /** The episode after this one. */
  next?: string
  positionMs: number
  durationMs: number
  paused: boolean
}

export interface UpdateStatus {
  /** Whether this copy of Serenity can replace itself. */
  supported: boolean
  /** The repo is private, so updates need a key. */
  locked: boolean
  hasKey: boolean
  state: 'idle' | 'checking' | 'current' | 'available' | 'downloading' | 'ready' | 'failed'
  version?: string
  problem?: string
}

/** What to play again, from where it stopped. */
export interface Retry {
  title: Title
  picks?: TrackPicks
}

export type PlaybackUpdate =
  | { type: 'playing'; now: NowPlaying }
  | { type: 'ended'; problem?: string; retry?: Retry }
  /** A position from earlier has reached Jellyfin. */
  | { type: 'caught-up' }
  | { type: 'update'; status: UpdateStatus }
  | { type: 'warning'; message: string }

/** What playback tells the main process. The page doesn't need to hear about finished titles. */
export type PlaybackEvent = PlaybackUpdate | { type: 'finished'; title: Title } | { type: 'languages'; showId: string; languages: Languages }

export interface About {
  version: string
  /** Empty when mpv isn't found. */
  mpvPath: string
  /** Where the mpv that came with Serenity is. Only Windows has one. */
  includedMpv?: string
}

export type ErrorCode = 'mpv-missing' | 'signed-out' | 'missing'
export type Result<T> = { ok: true; value: T } | { ok: false; message: string; code?: ErrorCode }

export interface SerenityApi {
  account(): Promise<Result<Account | null>>
  signIn(server: string, user: string, password: string): Promise<Result<Account>>
  signOut(): Promise<Result<null>>
  settings(): Promise<Result<Settings>>
  saveSettings(settings: Settings): Promise<Result<null>>
  about(): Promise<Result<About>>
  home(): Promise<Result<Home>>
  /** One screenful at a time, from the given place on. */
  browse(browse: Browse, start: number): Promise<Result<Page>>
  genres(library?: string): Promise<Result<Genre[]>>
  search(term: string): Promise<Result<Title[]>>
  details(id: string): Promise<Result<Details>>
  similar(id: string): Promise<Result<Title[]>>
  /** The collections a title is in, without the title itself. */
  collections(id: string): Promise<Result<Collection[]>>
  /** Goes back to the library's languages for this show. */
  forgetLanguages(showId: string): Promise<Result<null>>
  setWatched(id: string, watched: boolean): Promise<Result<null>>
  /** A deep shade taken from a picture, or null to use the default. */
  shade(image: string): Promise<Result<string | null>>
  play(title: Title, fromStart: boolean, picks?: TrackPicks): Promise<Result<null>>
  /** Marks this episode finished and starts the next. */
  playNext(): Promise<Result<null>>
  stop(): Promise<Result<null>>
  /** The AniList account in use, what it last recorded, and how much is waiting to be sent. */
  aniList(): Promise<Result<{ name?: string; last?: string; waiting: number }>>
  /** Opens AniList's approval page in the browser. */
  openAniList(): Promise<Result<null>>
  /** Takes the code from that page. */
  connectAniList(code: string): Promise<Result<string>>
  disconnectAniList(): Promise<Result<null>>
  updates(): Promise<Result<UpdateStatus>>
  /** Opens GitHub's page for making a read-only key. */
  openUpdateKeyPage(): Promise<Result<null>>
  saveUpdateKey(key: string): Promise<Result<null>>
  forgetUpdateKey(): Promise<Result<null>>
  checkForUpdates(): Promise<Result<null>>
  downloadUpdate(): Promise<Result<null>>
  /** Closes Serenity and opens the new version. */
  installUpdate(): Promise<Result<null>>
  chooseMpv(): Promise<Result<string | null>>
  /** Goes back to the mpv that came with Serenity. */
  useIncludedMpv(): Promise<Result<null>>
  onPlayback(listener: (update: PlaybackUpdate) => void): () => void
}
