import { FriendlyError, type Jellyfin, type Progress } from './jellyfin'

/** A final position that Jellyfin hasn't accepted yet. */
export interface Unsent {
  server: string
  userId: string
  savedAt: number
  progress: Progress
}

export interface OutboxFile {
  read(): Unsent[]
  write(unsent: Unsent[]): Promise<void>
}

const MINUTE = 60_000
/** Jellyfin ends a silent session by itself after a few minutes, and dates it then. */
const JELLYFIN_GIVES_UP_MS = 15 * MINUTE
const KEEP_MS = 30 * 24 * 60 * MINUTE

/** Keeps every final position on disk until Jellyfin has it, so a server that's down never costs you your place. */
export class Outbox {
  private readonly sending = new Set<Unsent>()
  private flushing?: Promise<void>
  private timer?: NodeJS.Timeout

  constructor(
    private readonly file: OutboxFile,
    /** Whoever is signed in now. */
    private readonly signedIn: () => Jellyfin | undefined,
    /** Called after a late position arrives. */
    private readonly onSent: () => void,
    private readonly retryMs = 15_000,
  ) {
    this.wake()
  }

  /** Writes the position down first, then sends it once `ready`. Resolves to whether Jellyfin has it. */
  async send(jellyfin: Jellyfin, progress: Progress, ready: Promise<unknown>): Promise<boolean> {
    const unsent: Unsent = { server: jellyfin.session.server, userId: jellyfin.session.userId, savedAt: Date.now(), progress }
    this.sending.add(unsent)
    // The newest position is the only one that counts.
    await this.file.write([...this.file.read().filter((other) => !same(other, unsent)), unsent]).catch(() => {})
    try {
      await ready
      await jellyfin.reportStop(progress)
      await this.remove(unsent)
      return true
    } catch {
      return false
    } finally {
      this.sending.delete(unsent)
      this.wake()
    }
  }

  /** Tries everything that's waiting for this person. Never throws. */
  flush(jellyfin: Jellyfin): Promise<void> {
    this.flushing ??= this.sendAll(jellyfin)
      .catch(() => {})
      .finally(() => (this.flushing = undefined))
    return this.flushing
  }

  /** Where a title was left, when Jellyfin doesn't know yet. */
  placeOf(jellyfin: Jellyfin, itemId: string): number | undefined {
    return this.mine(jellyfin).find((unsent) => unsent.progress.itemId === itemId)?.progress.positionMs
  }

  close() {
    clearInterval(this.timer)
  }

  private mine({ session }: Jellyfin) {
    return this.file.read().filter((unsent) => unsent.server === session.server && unsent.userId === session.userId)
  }

  private async sendAll(jellyfin: Jellyfin) {
    let sent = false
    for (const unsent of this.mine(jellyfin)) {
      if (this.sending.has(unsent)) continue
      try {
        if (await this.stillWanted(jellyfin, unsent)) {
          await jellyfin.reportStop(unsent.progress)
          sent = true
        }
      } catch (error) {
        const deleted = error instanceof FriendlyError && error.code === 'missing'
        if (!deleted && Date.now() - unsent.savedAt < KEEP_MS) break // Still down: keep the rest for later too.
      }
      await this.remove(unsent)
    }
    if (sent) this.onSent()
  }

  /** False when the title has been watched further somewhere else since. */
  private async stillWanted(jellyfin: Jellyfin, { savedAt, progress }: Unsent): Promise<boolean> {
    const { lastPlayed, resumeMs, watched } = await jellyfin.title(progress.itemId)
    if (lastPlayed <= savedAt) return true
    if (lastPlayed > savedAt + JELLYFIN_GIVES_UP_MS) return false
    // Probably Jellyfin's own guess for this same session, which can run a few minutes ahead.
    return !watched && resumeMs < progress.positionMs + 10 * MINUTE
  }

  private async remove(unsent: Unsent) {
    await this.file.write(this.file.read().filter((other) => other !== unsent)).catch(() => {})
  }

  /** Keeps trying in the background for as long as something is waiting. */
  private wake() {
    clearInterval(this.timer)
    if (!this.file.read().length) return
    this.timer = setInterval(() => {
      const jellyfin = this.signedIn()
      if (!this.file.read().length) clearInterval(this.timer)
      else if (jellyfin) void this.flush(jellyfin)
    }, this.retryMs)
  }
}

const same = (a: Unsent, b: Unsent) => a.server === b.server && a.userId === b.userId && a.progress.itemId === b.progress.itemId
