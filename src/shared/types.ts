export interface Account {
  server: string
  serverName: string
  userName: string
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
}

export interface Languages {
  /** Three-letter codes. An empty string leaves the choice to the file. */
  audio: string
  /** 'off' hides subtitles. */
  subtitles: string
}

export interface NowPlaying {
  item: Title
  title: string
  positionMs: number
  durationMs: number
  paused: boolean
}

export type PlaybackUpdate =
  | { type: 'playing'; now: NowPlaying }
  | { type: 'ended'; problem?: string }
  | { type: 'warning'; message: string }

export type Result<T> = { ok: true; value: T } | { ok: false; message: string; code?: 'mpv-missing' | 'signed-out' }

export interface SerenityApi {
  account(): Promise<Result<Account | null>>
  signIn(server: string, user: string, password: string): Promise<Result<Account>>
  signOut(): Promise<Result<null>>
  continueWatching(): Promise<Result<Title[]>>
  search(term: string): Promise<Result<Title[]>>
  episodes(seriesId: string): Promise<Result<Title[]>>
  play(title: Title, languages: Languages, fromStart: boolean): Promise<Result<null>>
  stop(): Promise<Result<null>>
  chooseMpv(): Promise<Result<string | null>>
  onPlayback(listener: (update: PlaybackUpdate) => void): () => void
}
