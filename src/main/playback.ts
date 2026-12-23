import { setTimeout as wait } from 'node:timers/promises'
import { chooseTracks, CODES, type Track, type TrackPicks } from '../shared/tracks'
import type { Languages, PlaybackUpdate, Title } from '../shared/types'
import type { Jellyfin, PlayInfo, Progress } from './jellyfin'
import type { Mpv, MpvEvent } from './mpv'
import type { Outbox } from './outbox'

interface Current {
  title: Title
  info: PlayInfo
  picks?: TrackPicks
  /** What to play from the file, when Jellyfin knows what's in it. */
  chosen?: { audio?: Track; subtitles?: Track }
  jellyfin: Jellyfin
  /** mpv's number for this file, so late events from the previous one are ignored. */
  entry?: number
  loaded: boolean
  positionMs: number
  durationMs: number
  paused: boolean
  /** Reports go out one at a time, so Jellyfin never sees them out of order. */
  queue: Promise<unknown>
}

export const PROGRESS_EVERY_MS = 10_000
/** The position is safe on disk by then, so a server that doesn't answer shouldn't hold anything up. */
const SAVE_WAIT_MS = 3000

/** Keeps mpv and Jellyfin in step while a title plays. */
export class Playback {
  private current?: Current
  private timer?: NodeJS.Timeout
  /** The file mpv last said it was working on. */
  private activeEntry?: number
  private activeLoaded = false
  private busy: Promise<unknown> = Promise.resolve()

  constructor(
    private readonly mpv: Mpv,
    private readonly outbox: Pick<Outbox, 'send'>,
    private readonly notify: (update: PlaybackUpdate) => void,
    private readonly progressEveryMs = PROGRESS_EVERY_MS,
  ) {
    mpv.on('event', (event) => this.onEvent(event))
    mpv.on('exit', ({ crashed }) => void this.finish(crashed ? 'mpv closed unexpectedly.' : undefined))
  }

  play(jellyfin: Jellyfin, title: Title, languages: Languages, startMs: number, picks?: TrackPicks): Promise<void> {
    return this.inTurn(async () => {
      const info = await jellyfin.playInfo(title.id)
      const { tracks } = info
      const chosen = tracks.some((track) => track.kind === 'audio') ? chooseTracks(tracks, languages, picks) : undefined
      await this.finish()
      await this.mpv.ensure()

      // Sent over the pipe so the token never shows in an address or a command line.
      await this.mpv.set('http-header-fields', [`Authorization: ${jellyfin.authorization}`])
      await this.mpv.set('start', startMs > 0 ? (startMs / 1000).toFixed(3) : 'none')
      await this.mpv.set('force-media-title', titleText(title))
      await this.mpv.set('alang', CODES[languages.audio] ?? [])
      await this.mpv.set('slang', CODES[languages.subtitles] ?? [])
      await this.mpv.set('aid', trackNumber(tracks, chosen?.audio) ?? 'auto')
      await this.mpv.set('sid', chosen ? (trackNumber(tracks, chosen.subtitles) ?? 'no') : languages.subtitles === 'off' ? 'no' : 'auto')
      await this.mpv.set('pause', false)

      const current: Current = {
        title, info, picks, chosen, jellyfin, loaded: false, positionMs: startMs, durationMs: title.runtimeMs, paused: false, queue: Promise.resolve(),
      }
      this.current = current
      const reply = (await this.mpv.command('loadfile', info.url, 'replace')) as { playlist_entry_id?: number } | null
      current.entry = reply?.playlist_entry_id
      this.checkLoaded()
    })
  }

  stop(): Promise<void> {
    return this.inTurn(async () => {
      await this.finish()
      await this.mpv.command('stop').catch(() => {})
    })
  }

  /** Saves the position, then closes mpv. Used when Serenity itself closes. */
  close(): Promise<void> {
    return this.inTurn(async () => {
      await this.finish()
      await this.mpv.quit()
    })
  }

  private inTurn<T>(task: () => Promise<T>): Promise<T> {
    const run = this.busy.then(task)
    this.busy = run.catch(() => {})
    return run
  }

  private onEvent(event: MpvEvent) {
    if (event.event === 'start-file') {
      this.activeEntry = event.playlist_entry_id
      this.activeLoaded = false
    } else if (event.event === 'file-loaded') {
      this.activeLoaded = true
      this.checkLoaded()
    } else if (event.event === 'end-file') {
      this.onEnd(event)
    } else if (event.event === 'playback-restart') {
      this.sendProgress() // fires after every seek
    } else if (event.event === 'property-change') {
      this.onProperty(event)
    }
  }

  private checkLoaded() {
    const current = this.current
    if (!current || current.loaded || !this.activeLoaded || current.entry !== this.activeEntry) return
    current.loaded = true
    this.report(current, 'reportStart')
    for (const subtitle of current.info.externalSubtitles) {
      this.mpv
        .command('sub-add', subtitle.url, subtitle.index === current.chosen?.subtitles?.index ? 'select' : 'auto', subtitle.title, subtitle.language)
        .catch(() => this.notify({ type: 'warning', message: `Couldn’t load the ${subtitle.title || 'separate'} subtitles.` }))
    }
    // Never silent because a file's tracks weren't what Jellyfin said.
    if (current.chosen) void this.mpv.command('get_property', 'aid').then((aid) => aid === false && this.mpv.set('aid', 'auto')).catch(() => {})
    this.timer = setInterval(() => this.sendProgress(), this.progressEveryMs)
    this.showNow(current)
  }

  private onProperty({ name, data }: MpvEvent) {
    const current = this.current
    if (!current?.loaded || current.entry !== this.activeEntry) return
    if (name === 'time-pos' && typeof data === 'number') {
      const second = Math.floor(current.positionMs / 1000)
      current.positionMs = data * 1000
      if (Math.floor(data) !== second) this.showNow(current)
    } else if (name === 'duration' && typeof data === 'number') {
      current.durationMs = data * 1000
    } else if (name === 'pause' && typeof data === 'boolean' && data !== current.paused) {
      current.paused = data
      this.sendProgress()
      this.showNow(current)
    } else if (name === 'aid' || name === 'sid') {
      this.sendProgress()
    }
  }

  private onEnd({ reason, playlist_entry_id }: MpvEvent) {
    const current = this.current
    if (!current || current.entry === undefined || current.entry !== playlist_entry_id) return
    if (reason === 'eof') {
      // mpv also says "end of file" when the server drops, so only trust it near the end.
      const nearEnd = current.durationMs > 0 && current.positionMs >= current.durationMs - 5000
      if (nearEnd) current.positionMs = current.durationMs
      void this.finish(nearEnd ? undefined : 'The connection to Jellyfin dropped.')
    } else if (reason === 'error') {
      void this.finish(current.loaded ? 'Playback stopped because of an error.' : 'mpv couldn’t open this file.')
    } else {
      void this.finish()
    }
  }

  private sendProgress() {
    if (this.current?.loaded) this.report(this.current, 'reportProgress')
  }

  /** Resolves to whether Jellyfin accepted the update. */
  private report(current: Current, kind: 'reportStart' | 'reportProgress'): Promise<boolean> {
    const progress = progressOf(current)
    // A missed update is fine while playing: the next one carries the newest position.
    const sent = current.queue.then(() => current.jellyfin[kind](progress)).then(
      () => true,
      () => false,
    )
    current.queue = sent
    return sent
  }

  /** Ends the current title once, however it ended. */
  private async finish(problem?: string) {
    const current = this.current
    if (!current) return
    this.current = undefined
    clearInterval(this.timer)
    const saved = current.loaded ? await Promise.race([this.outbox.send(current.jellyfin, progressOf(current), current.queue), wait(SAVE_WAIT_MS, false)]) : undefined
    const place = saved === false ? 'Your place is saved on this PC, and goes to Jellyfin when it’s back.' : problem && saved ? 'Your place was saved.' : ''
    this.notify({
      type: 'ended',
      problem: [problem, place].filter(Boolean).join(' ') || undefined,
      ...(problem && { retry: { title: { ...current.title, resumeMs: current.positionMs }, picks: current.picks } }),
    })
  }

  private showNow({ title, positionMs, durationMs, paused }: Current) {
    this.notify({ type: 'playing', now: { item: title, title: titleText(title), positionMs, durationMs, paused } })
  }
}

const progressOf = ({ title, info, positionMs, paused }: Current): Progress => ({ itemId: title.id, sourceId: info.sourceId, playSessionId: info.playSessionId, positionMs, paused })

/** mpv counts each kind of track in the file from 1. Separate subtitle files aren't in it. */
function trackNumber(tracks: Track[], track?: Track): number | undefined {
  if (!track || track.external) return undefined
  return tracks.filter(({ kind, external }) => kind === track.kind && !external).indexOf(track) + 1
}

export function titleText(title: Title): string {
  if (title.kind !== 'Episode') return title.year ? `${title.name} (${title.year})` : title.name
  const number = title.season !== undefined && title.episode !== undefined ? ` S${title.season} E${title.episode}` : ''
  return `${title.show}${number}: ${title.name}`
}
