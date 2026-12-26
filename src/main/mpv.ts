import { spawn, type ChildProcess } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { EventEmitter } from 'node:events'
import { connect, type Socket } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { StringDecoder } from 'node:string_decoder'
import { setTimeout as wait } from 'node:timers/promises'
import { FriendlyError } from './jellyfin'

/** On Linux the app's package puts its own folders first in these. mpv belongs to the system, so it shouldn't load from there. */
export function systemEnv(env: NodeJS.ProcessEnv = process.env): NodeJS.ProcessEnv {
  if (!env.APPDIR) return env
  const clean = { ...env }
  for (const name of ['PATH', 'LD_LIBRARY_PATH', 'XDG_DATA_DIRS', 'GSETTINGS_SCHEMA_DIR']) {
    const kept = env[name]?.split(':').filter((folder) => folder && folder !== env.APPDIR && !folder.startsWith(`${env.APPDIR}/`))
    if (kept?.length) clean[name] = kept.join(':')
    else delete clean[name]
  }
  return clean
}

export interface MpvEvent {
  event: string
  name?: string
  data?: unknown
  reason?: string
  file_error?: string
  playlist_entry_id?: number
  /** From a script message. */
  args?: string[]
}

export interface MpvOptions {
  path: string
  /** Use the person's own mpv.conf. */
  useConfig: boolean
  /** Multiplies mpv's own subtitle size. Changing it doesn't need a restart. */
  subtitleScale?: number
  extraArgs?: string[]
  /** Serenity's own script, which draws the button. */
  script?: string
}

const WATCHED = ['time-pos', 'duration', 'pause', 'aid', 'sid'] as const

/**
 * One mpv process, controlled over a local pipe.
 * Emits 'event' for everything mpv reports and 'exit' when the process ends.
 */
export class Mpv extends EventEmitter<{ event: [MpvEvent]; exit: [{ crashed: boolean }] }> {
  private process?: ChildProcess
  private socket?: Socket
  private starting?: Promise<void>
  private quitting?: Promise<void>
  /** The options mpv was started with. */
  private startedWith = ''
  /** It said it's closing. It still answers for a moment, but wouldn't play anything. */
  private closing = false
  /** The subtitle scale mpv started with, which mpv.conf can change. */
  private ownSubtitleScale = 1
  private nextId = 1
  private readonly waiting = new Map<number, { resolve: (value: unknown) => void; reject: (error: Error) => void }>()

  constructor(private readonly options: () => MpvOptions) {
    super()
  }

  /** Starts mpv, or starts it again if its options have changed. Call it between titles. */
  ensure(): Promise<void> {
    if (this.quitting) return this.quitting.then(() => this.ensure())
    const { subtitleScale: _, ...fixed } = this.options()
    const wanted = JSON.stringify(fixed)
    if (this.socket && !this.socket.destroyed && !this.closing && this.startedWith === wanted) return Promise.resolve()
    this.starting ??= this.quit()
      .then(() => this.start())
      .then(() => void (this.startedWith = wanted))
      .finally(() => (this.starting = undefined))
    return this.starting
  }

  command(...command: unknown[]): Promise<unknown> {
    return this.send(command)
  }

  /** Plays an address. The options are for this file only, so nothing else opened in mpv gets them. */
  load(url: string, options: Record<string, string>) {
    return this.send({ name: 'loadfile', url, flags: 'replace', options })
  }

  private async send(command: unknown[] | object): Promise<unknown> {
    const socket = this.socket
    if (!socket || socket.destroyed) throw new Error('mpv is not running')
    const id = this.nextId++
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject })
      socket.write(`${JSON.stringify({ command, request_id: id })}\n`)
    })
  }

  set(name: string, value: unknown) {
    return this.command('set_property', name, value)
  }

  /** Call after the setting changes. Not called between titles, so a size changed with mpv's own keys lasts until mpv closes. */
  async scaleSubtitles() {
    if (this.socket && !this.socket.destroyed) await this.set('sub-scale', this.ownSubtitleScale * (this.options().subtitleScale ?? 1))
  }

  /** Asks mpv to close, and ends the process if it doesn't. */
  quit(): Promise<void> {
    this.quitting ??= this.end().finally(() => (this.quitting = undefined))
    return this.quitting
  }

  private async end() {
    const running = this.process
    if (!running) return
    const gone = new Promise<void>((resolve) => running.once('close', () => resolve()))
    this.command('quit').catch(() => {})
    const closed = await Promise.race([gone.then(() => true), wait(3000, false)])
    if (!closed) {
      running.kill()
      await gone
    }
  }

  private async start() {
    const { path, useConfig, extraArgs = [], script } = this.options()
    // mpv's pipe has no password, so its name is unguessable and new every time.
    const name = `serenity-${randomBytes(16).toString('hex')}`
    const pipe = process.platform === 'win32' ? `\\\\.\\pipe\\${name}` : join(tmpdir(), name)

    const child = spawn(
      path,
      [
        ...(useConfig ? [] : ['--no-config']),
        ...extraArgs,
        '--idle=yes',
        '--force-window=no',
        '--keep-open=no',
        '--no-terminal',
        ...(script ? [`--script=${script}`] : []),
        // Between episodes the window stays open, and shouldn't ask for files.
        '--script-opts-append=osc-idlescreen=no',
        // Jellyfin remembers positions, so mpv's own memory must not compete.
        '--no-resume-playback',
        '--save-position-on-quit=no',
        `--input-ipc-server=${pipe}`,
      ],
      { stdio: 'ignore', windowsHide: false, env: systemEnv() },
    )
    this.process = child
    this.closing = false

    let failure: Error | undefined
    child.once('error', (error) => (failure = error))
    child.once('close', (code, signal) => {
      if (this.process !== child) return
      this.process = undefined
      this.drop()
      this.emit('exit', { crashed: code !== 0 || signal !== null })
    })

    const deadline = Date.now() + 10_000
    while (!this.socket) {
      if (failure || child.exitCode !== null) {
        this.process = undefined
        throw new FriendlyError('mpv couldn’t start. Choose it again in Settings, then retry.', 'mpv-missing')
      }
      const socket = await open(pipe)
      if (socket) this.attach(socket)
      else if (Date.now() > deadline) {
        child.kill()
        throw new FriendlyError('mpv started but didn’t respond. Try again.')
      } else await wait(50)
    }
    await Promise.all(WATCHED.map((property, index) => this.command('observe_property', index + 1, property)))
    this.ownSubtitleScale = Number(await this.command('get_property', 'sub-scale')) || 1
    await this.scaleSubtitles()
  }

  private attach(socket: Socket) {
    this.socket = socket
    const decoder = new StringDecoder('utf8')
    let buffer = ''
    socket.on('data', (chunk) => {
      buffer += decoder.write(chunk)
      const lines = buffer.split('\n')
      buffer = lines.pop() ?? ''
      for (const line of lines) if (line.trim()) this.receive(line)
    })
    socket.on('error', () => {})
    socket.on('close', () => {
      if (this.socket === socket) this.drop()
    })
  }

  private receive(line: string) {
    let message: MpvEvent & { request_id?: number; error?: string }
    try {
      message = JSON.parse(line)
    } catch {
      return // mpv can send a broken line when a file name isn't valid text.
    }
    if (message.event) {
      if (message.event === 'shutdown' || (message.event === 'end-file' && message.reason === 'quit')) this.closing = true
      this.emit('event', message)
      return
    }
    const waiting = this.waiting.get(message.request_id ?? 0)
    if (!waiting) return
    this.waiting.delete(message.request_id ?? 0)
    if (message.error === 'success') waiting.resolve(message.data)
    else waiting.reject(new Error(`mpv: ${message.error}`))
  }

  private drop() {
    this.socket?.destroy()
    this.socket = undefined
    for (const { reject } of this.waiting.values()) reject(new Error('mpv closed'))
    this.waiting.clear()
  }
}

function open(pipe: string): Promise<Socket | undefined> {
  return new Promise((resolve) => {
    const socket = connect(pipe)
    socket.once('connect', () => {
      socket.removeAllListeners('error')
      resolve(socket)
    })
    socket.once('error', () => {
      socket.destroy()
      resolve(undefined)
    })
  })
}
