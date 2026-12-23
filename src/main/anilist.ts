import { type AnimeIds, candidates, type Watched } from './anime-ids'
import { type Fetch, FriendlyError } from './jellyfin'

/** Serenity's AniList client. It isn't a secret: AniList puts it in the address of the approval page. */
const CLIENT_ID = '61266'
export const APPROVE_URL = `https://anilist.co/api/v2/oauth/authorize?client_id=${CLIENT_ID}&response_type=token`

const RETRY_MS = 5 * 60_000
const KEEP_MS = 30 * 86_400_000

interface Day {
  year?: number | null
  month?: number | null
  day?: number | null
}

interface ListEntry {
  status: string
  progress: number
  repeat: number
  startedAt: Day
  completedAt: Day
}

export interface Media {
  id: number
  /** Missing while nobody knows how long a show will be. */
  episodes?: number | null
  nextAiringEpisode?: { episode: number } | null
  mediaListEntry?: ListEntry | null
}

export interface AniListState {
  account?: { name: string; token: string }
  pending: Watched[]
  /** The last thing that reached the list, for the settings page. */
  last?: string
}

export interface AniListFile {
  read(): Promise<AniListState>
  write(state: Partial<AniListState>): Promise<void>
}

/** AniList said no in a way that trying again won't fix. */
class Refused extends Error {}

/** Only as many episodes as exist, so a bad match is caught before it reaches the list. */
export const fits = ({ episodes, nextAiringEpisode }: Media, progress: number) => progress <= (episodes ?? Infinity) && (!nextAiringEpisode || progress < nextAiringEpisode.episode)

/** What to change on the list, or undefined when it's already right. Progress never goes down. */
export function changeFor({ id, episodes, mediaListEntry: entry }: Media, progress: number, at: number): Record<string, unknown> | undefined {
  const done = episodes != null && progress >= episodes
  const repeating = entry?.status === 'REPEATING'
  if (entry?.status === 'COMPLETED') return undefined // Watching a finished show again doesn't restart it.
  if (entry && entry.progress >= progress && !done && (entry.status === 'CURRENT' || repeating)) return undefined
  const date = new Date(at)
  const today = { year: date.getFullYear(), month: date.getMonth() + 1, day: date.getDate() }
  return {
    mediaId: id,
    progress: Math.max(progress, entry?.progress ?? 0),
    status: done ? 'COMPLETED' : repeating ? 'REPEATING' : 'CURRENT',
    ...(progress === 1 && !entry?.startedAt?.year && { startedAt: today }),
    ...(done && !entry?.completedAt?.year && { completedAt: today }),
    ...(done && repeating && { repeat: entry.repeat + 1 }),
  }
}

/** Updates the person's AniList when they finish something. Anything that can't be sent waits its turn. */
export class AniList {
  private working?: Promise<void>
  private timer?: NodeJS.Timeout

  constructor(
    private readonly file: AniListFile,
    private readonly ids: Pick<AnimeIds, 'load'>,
    private readonly fetchFn: Fetch,
    private readonly tell: (message: string) => void,
    private readonly retryMs = RETRY_MS,
  ) {}

  async status() {
    const { account, pending, last } = await this.file.read()
    return { name: account?.name, last, waiting: account ? pending.length : 0 }
  }

  /** Checks the code from AniList's page, then keeps it. */
  async connect(code: string): Promise<string> {
    const token = code.trim()
    if (!token) throw new FriendlyError('Paste the code from AniList first.')
    const problem = 'AniList didn’t accept that code. Copy all of it and try again.'
    const { Viewer } = await this.ask<{ Viewer?: { name: string } }>(token, 'query { Viewer { name } }').catch((error) => {
      throw new FriendlyError(error instanceof Refused ? problem : 'Can’t reach AniList. Try again in a minute.')
    })
    if (!Viewer) throw new FriendlyError(problem)
    await this.file.write({ account: { name: Viewer.name, token } })
    void this.sync() // Anything left over from being signed out.
    return Viewer.name
  }

  async disconnect() {
    clearTimeout(this.timer)
    await this.file.write({ account: undefined, pending: [], last: undefined })
  }

  async watched(watched: Watched) {
    const { account, pending } = await this.file.read()
    if (!account) return
    await this.file.write({ pending: [...pending, watched] })
    await this.sync()
  }

  /** Sends everything that's waiting, oldest first. Never throws. */
  sync(): Promise<void> {
    // One more round afterwards, for anything that arrived while this one was running.
    const before = this.working ?? Promise.resolve()
    const run = before.then(() => this.sendAll()).catch(() => {})
    this.working = run
    return run
  }

  close() {
    clearTimeout(this.timer)
  }

  private async sendAll() {
    clearTimeout(this.timer)
    for (;;) {
      const { account, pending } = await this.file.read()
      const watched = pending[0]
      if (!account || !watched) return
      try {
        const sent = await this.send(account.token, watched)
        if (sent) await this.file.write({ last: watched.name })
      } catch (error) {
        if (error instanceof Refused) {
          await this.file.write({ account: undefined })
          this.tell('AniList signed you out. Connect it again in Settings, under Accounts.')
          return
        }
        if (Date.now() - watched.at < KEEP_MS) {
          this.timer = setTimeout(() => void this.sync(), this.retryMs)
          return
        }
      }
      const { pending: now } = await this.file.read()
      await this.file.write({ pending: now.slice(1) })
    }
  }

  /** Resolves to whether the list now has it. */
  private async send(token: string, watched: Watched): Promise<boolean> {
    for (const { anilist, progress } of candidates(await this.ids.load(), watched)) {
      const { Media } = await this.ask<{ Media?: Media | null }>(
        token,
        `query ($id: Int) { Media(id: $id, type: ANIME) {
          id episodes nextAiringEpisode { episode }
          mediaListEntry { status progress repeat startedAt { year } completedAt { year } }
        } }`,
        { id: anilist },
      )
      if (!Media || !fits(Media, progress)) continue
      const change = changeFor(Media, progress, watched.at)
      if (change) {
        await this.ask(
          token,
          `mutation ($mediaId: Int, $progress: Int, $status: MediaListStatus, $repeat: Int, $startedAt: FuzzyDateInput, $completedAt: FuzzyDateInput) {
            SaveMediaListEntry(mediaId: $mediaId, progress: $progress, status: $status, repeat: $repeat, startedAt: $startedAt, completedAt: $completedAt) { id }
          }`,
          change,
        )
      }
      return true
    }
    this.tell(`Couldn’t match ${watched.name} on AniList, so your list wasn’t changed.`)
    return false
  }

  private async ask<T>(token: string, query: string, variables: Record<string, unknown> = {}): Promise<T> {
    const response = await this.fetchFn('https://graphql.anilist.co', {
      method: 'POST',
      headers: { Authorization: `Bearer ${token}`, 'Content-Type': 'application/json', Accept: 'application/json' },
      body: JSON.stringify({ query, variables }),
      signal: AbortSignal.timeout(20_000),
    })
    const body = (await response.json().catch(() => ({}))) as { data?: T; errors?: { message?: string }[] }
    if (response.status === 401 || body.errors?.some(({ message }) => /invalid token|unauthorized/i.test(message ?? ''))) throw new Refused()
    if (response.status === 404) return { Media: null } as T // A removed entry.
    if (!response.ok || !body.data) throw new Error(`AniList answered ${response.status}`)
    return body.data
  }
}
