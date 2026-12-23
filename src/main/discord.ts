import { randomUUID } from 'node:crypto'
import { connect, type Socket } from 'node:net'
import { join } from 'node:path'
import type { NowPlaying, Title } from '../shared/types'

/**
 * The Discord application Serenity shows up as. It isn't a secret: Discord sends it to everyone who sees the status.
 * Leave it empty to turn the feature off.
 */
export const DISCORD_APP_ID = process.env.SERENITY_DISCORD_APP_ID ?? '1585298974271873116'

const enum Op { Handshake, Frame, Close, Ping, Pong }

/** Discord ignores updates sent faster than this. */
const SEND_EVERY_MS = 4000
const RETRY_MS = 15_000

/** Shows what's playing on the person's Discord profile, through the Discord app on this PC. */
export class Discord {
  private socket?: Socket
  private ready = false
  private connecting = false
  private retry?: NodeJS.Timeout
  private pending?: NodeJS.Timeout
  private lastSent = 0
  private shown = ''
  private startedAt = 0
  private now?: NowPlaying
  private readonly posters = new Map<string, Promise<string | undefined>>()

  constructor(
    private readonly appId: string,
    private readonly findPoster: (title: Title) => Promise<string | undefined>,
    private readonly sendEveryMs = SEND_EVERY_MS,
    private readonly pipes = pipeNames(),
  ) {}

  /** Call as often as you like: only real changes reach Discord. */
  update(now: NowPlaying | undefined) {
    if (!this.appId) return
    this.now = now
    if (this.ready) this.schedule()
    else if (now) void this.connect()
  }

  close() {
    this.now = undefined
    clearTimeout(this.retry)
    clearTimeout(this.pending)
    this.retry = this.pending = undefined
    this.socket?.destroy() // Discord clears the status when the connection ends.
    this.reset()
  }

  private schedule() {
    if (this.pending || !this.changed()) return
    const wait = Math.max(0, this.lastSent + this.sendEveryMs - Date.now())
    this.pending = setTimeout(() => {
      this.pending = undefined
      void this.send()
    }, wait)
  }

  /** A new title, a pause, or a jump. Time simply passing is not a change. */
  private changed() {
    const { now } = this
    if (!now) return this.shown !== ''
    if (this.shown !== key(now)) return true
    return !now.paused && Math.abs(Date.now() - now.positionMs - this.startedAt) > 3000
  }

  private async send() {
    const { now, socket } = this
    if (!socket || !this.ready || !this.changed()) return
    this.lastSent = Date.now()
    this.shown = now ? key(now) : ''
    let activity: object | null = null
    if (now) {
      this.startedAt = Date.now() - now.positionMs
      const { startedAt } = this
      activity = activityFor(now, startedAt, await this.poster(now.item))
      if (this.now?.item.id !== now.item.id) return this.schedule() // It changed while the poster loaded.
    }
    write(socket, Op.Frame, { cmd: 'SET_ACTIVITY', args: { pid: process.pid, activity }, nonce: randomUUID() })
  }

  private poster(title: Title) {
    const id = title.showId ?? title.id
    let poster = this.posters.get(id)
    if (!poster) {
      poster = this.findPoster(title).catch(() => undefined)
      this.posters.set(id, poster)
    }
    return poster
  }

  private async connect() {
    if (this.connecting || this.socket || this.retry) return
    this.connecting = true
    const socket = await firstOpen(this.pipes)
    this.connecting = false
    if (!socket) return this.tryLater() // Discord isn't open yet.
    if (!this.now) return void socket.destroy()

    this.socket = socket
    let buffer = Buffer.alloc(0)
    socket.on('data', (chunk) => {
      buffer = Buffer.concat([buffer, chunk])
      while (buffer.length >= 8) {
        const op = buffer.readInt32LE(0)
        const length = buffer.readInt32LE(4)
        if (buffer.length < 8 + length) break
        this.receive(socket, op, buffer.subarray(8, 8 + length).toString())
        buffer = buffer.subarray(8 + length)
      }
    })
    socket.on('error', () => {})
    socket.on('close', () => {
      if (this.socket !== socket) return
      this.reset()
      this.tryLater()
    })
    write(socket, Op.Handshake, { v: 1, client_id: this.appId })
  }

  private receive(socket: Socket, op: number, text: string) {
    if (op === Op.Ping) return void frame(socket, Op.Pong, text)
    if (op === Op.Close) return void socket.destroy()
    try {
      if (JSON.parse(text).evt !== 'READY') return
    } catch {
      return
    }
    this.ready = true
    this.schedule()
  }

  private tryLater() {
    if (!this.now) return
    this.retry ??= setTimeout(() => {
      this.retry = undefined
      if (this.now) void this.connect()
    }, RETRY_MS)
  }

  private reset() {
    this.socket = undefined
    this.ready = false
    this.shown = ''
  }
}

const key = (now: NowPlaying) => `${now.item.id}:${now.paused}`

export function activityFor(now: NowPlaying, startedAt: number, poster?: string) {
  const { item, paused, durationMs } = now
  const isEpisode = item.kind === 'Episode'
  const place = item.season !== undefined && item.episode !== undefined ? `Season ${item.season}, episode ${item.episode}` : ''
  const line = isEpisode ? [place, item.name].filter(Boolean).join(': ') : item.year ? String(item.year) : ''
  const second = paused ? ['Paused', line].filter(Boolean).join(', ') : line
  return {
    type: 3, // "Watching"
    status_display_type: 2, // Names the show in the member list, not the app.
    details: clip(isEpisode && item.show ? item.show : item.name),
    ...(second && { state: clip(second) }),
    ...(!paused && { timestamps: { start: Math.round(startedAt), ...(durationMs > 0 && { end: Math.round(startedAt + durationMs) }) } }),
    ...(poster && { assets: { large_image: poster, large_text: clip(isEpisode && item.show ? item.show : item.name) } }),
  }
}

/** Discord rejects text under 2 or over 128 characters. */
const clip = (text: string) => (text.length > 128 ? `${text.slice(0, 127)}…` : text.padEnd(2, '\u200b'))

function pipeNames(): string[] {
  const folder = process.env.XDG_RUNTIME_DIR ?? process.env.TMPDIR ?? '/tmp'
  const names = Array.from({ length: 10 }, (_, n) => `discord-ipc-${n}`)
  if (process.platform === 'win32') return names.map((name) => `\\\\?\\pipe\\${name}`)
  // Discord from Flatpak keeps its socket in a folder of its own.
  return ['', 'app/com.discordapp.Discord'].flatMap((inside) => names.map((name) => join(folder, inside, name)))
}

async function firstOpen(pipes: string[]): Promise<Socket | undefined> {
  for (const pipe of pipes) {
    const socket = await new Promise<Socket | undefined>((resolve) => {
      const attempt = connect(pipe)
      attempt.once('connect', () => {
        attempt.removeAllListeners('error')
        resolve(attempt)
      })
      attempt.once('error', () => resolve(undefined))
    })
    if (socket) return socket
  }
  return undefined
}

const write = (socket: Socket, op: Op, body: object) => frame(socket, op, JSON.stringify(body))

function frame(socket: Socket, op: Op, text: string) {
  const body = Buffer.from(text)
  const head = Buffer.alloc(8)
  head.writeInt32LE(op, 0)
  head.writeInt32LE(body.length, 4)
  socket.write(Buffer.concat([head, body]))
}
