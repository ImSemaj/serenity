import { setTimeout as wait } from 'node:timers/promises'
import { chooseTracks, CODES, type Track, type TrackPicks } from '../shared/tracks'
import type { Languages, PlaybackEvent, Title } from '../shared/types'
import type { Settings } from '../shared/settings'
import { isFinished, languagesAfter, type Segment, segmentAt } from './follow'
import { FriendlyError, type Jellyfin, type PlayInfo, type Progress } from './jellyfin'
import type { Mpv, MpvEvent } from './mpv'
import type { Outbox } from './outbox'

interface Current {
  title: Title
  info: PlayInfo
  picks?: TrackPicks
  languages: Languages
  /** What to play from the file, when Jellyfin knows what's in it. */
  chosen?: { audio?: Track; subtitles?: Track }
  jellyfin: Jellyfin
  /** mpv's number for this file, so late events from the previous one are ignored. */
  entry?: number
  loaded: boolean
  positionMs: number
  durationMs: number
  paused: boolean
  /** mpv's track numbers right now, or false when off. */
  aid?: unknown
  sid?: unknown
  /** Subtitles have been on. Until then, having none may only mean that a separate file hasn't loaded. */
  subtitled: boolean
  next?: Title
  segments: Segment[]
  /** The segment playing now, and those already skipped, so going back to watch an intro works. */
  segment?: Segment
  skipped: Set<Segment>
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
  /** Goes up whenever someone plays or stops something, so autoplay never overrules them. */
  private asks = 0
  private windowKept = false

  constructor(
    private readonly mpv: Mpv,
    private readonly outbox: Pick<Outbox, 'send'>,
    private readonly notify: (update: PlaybackEvent) => void,
    private readonly settings: () => Pick<Settings, 'autoplay' | 'intros'>,
    private readonly progressEveryMs = PROGRESS_EVERY_MS,
  ) {
    mpv.on('event', (event) => this.onEvent(event))
    mpv.on('exit', ({ crashed }) => void this.finish({ problem: crashed ? 'mpv closed unexpectedly.' : undefined }))
  }

  play(jellyfin: Jellyfin, title: Title, languages: Languages, startMs: number, picks?: TrackPicks, onStart?: () => void): Promise<void> {
    this.asks++
    return this.inTurn(async () => {
      const info = await jellyfin.playInfo(title.id)
      const { tracks } = info
      const chosen = tracks.some((track) => track.kind === 'audio') ? chooseTracks(tracks, languages, picks) : undefined
      await this.finish({ following: true })
      onStart?.()
      const start = async () => {
        await this.mpv.ensure()

        await this.mpv.set('start', startMs > 0 ? (startMs / 1000).toFixed(3) : 'none')
        await this.mpv.set('force-media-title', titleText(title))
        await this.mpv.set('alang', CODES[languages.audio] ?? [])
        await this.mpv.set('slang', CODES[languages.subtitles] ?? [])
        await this.mpv.set('aid', trackNumber(tracks, chosen?.audio) ?? 'auto')
        await this.mpv.set('sid', chosen ? (trackNumber(tracks, chosen.subtitles) ?? 'no') : languages.subtitles === 'off' ? 'no' : 'auto')
        await this.mpv.set('pause', false)

        const current: Current = {
          title, info, picks, languages, chosen, subtitled: chosen?.subtitles?.external === false, segments: [], skipped: new Set(), jellyfin, loaded: false, positionMs: startMs, durationMs: title.runtimeMs, paused: false, queue: Promise.resolve(),
        }
        this.current = current
        // Sent over the pipe so the token never shows in an address or a command line. mpv splits lists at commas, unless they're escaped.
        const reply = (await this.mpv.load(info.url, { 'http-header-fields': `Authorization: ${jellyfin.authorization}`.replaceAll(',', '\\,') })) as { playlist_entry_id?: number } | null
        current.entry = reply?.playlist_entry_id
        this.checkLoaded()
      }
      // An mpv that was just closed can still look open for a moment, so it gets one more try with a new one.
      await start().catch((error) => {
        if (error instanceof FriendlyError) throw error
        return start()
      })
    })
  }

  /** Marks this episode finished and starts the next one. */
  async playNext(): Promise<void> {
    const current = this.current
    if (!current?.next) return
    if (current.durationMs > 0) current.positionMs = current.durationMs
    await this.play(current.jellyfin, current.next, this.languagesNow(current), current.next.resumeMs)
  }

  stop(): Promise<void> {
    this.asks++
    return this.inTurn(async () => {
      await this.finish()
      await this.mpv.command('stop').catch(() => {})
    })
  }

  /** Saves the position, then closes mpv. Used when Serenity itself closes. */
  close(): Promise<void> {
    this.asks++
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
    } else if (event.event === 'client-message' && event.args?.[0] === 'serenity-press') {
      this.onPress()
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
    void this.lookAhead(current)
    this.showNow(current)
  }

  private onProperty({ name, data }: MpvEvent) {
    const current = this.current
    if (!current?.loaded || current.entry !== this.activeEntry) return
    if (name === 'time-pos' && typeof data === 'number') {
      const second = Math.floor(current.positionMs / 1000)
      current.positionMs = data * 1000
      this.checkSegment(current)
      if (Math.floor(data) !== second) this.showNow(current)
    } else if (name === 'duration' && typeof data === 'number') {
      current.durationMs = data * 1000
    } else if (name === 'pause' && typeof data === 'boolean' && data !== current.paused) {
      current.paused = data
      this.sendProgress()
      this.showNow(current)
    } else if (name === 'aid' || name === 'sid') {
      current[name] = data
      if (name === 'sid' && typeof data === 'number') current.subtitled = true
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
      void (nearEnd ? this.finishAndFollow(current) : this.finish({ problem: 'The connection to Jellyfin dropped.' }))
    } else if (reason === 'error') {
      void this.finish({ problem: current.loaded ? 'Playback stopped because of an error.' : 'mpv couldn’t open this file.' })
    } else {
      void this.finish()
    }
  }

  /** Finds the next episode and the parts worth skipping. Playback is fine without either. */
  private async lookAhead(current: Current) {
    const { jellyfin, title } = current
    const [next, segments] = await Promise.all([jellyfin.episodeAfter(title).catch(() => undefined), jellyfin.segments(title.id).catch(() => [])])
    current.next = next
    current.segments = segments
    if (this.current !== current) return
    // Keeps the window, and fullscreen, between episodes.
    await this.keepWindow(next !== undefined && this.settings().autoplay)
    if (this.current !== current) return
    this.checkSegment(current)
    this.showNow(current)
  }

  private checkSegment(current: Current) {
    const segment = segmentAt(current.segments, current.positionMs)
    if (segment === current.segment) return
    current.segment = segment
    const { intros } = this.settings()
    const opening = segment !== undefined && segment.kind !== 'credits'
    if (opening && intros === 'skip' && !current.skipped.has(segment)) return this.skip(current, segment)
    this.showButton(
      opening ? (intros === 'play' ? '' : segment.kind === 'intro' ? 'Skip intro' : 'Skip recap')
      : segment && current.next ? 'Next episode'
      : '',
    )
  }

  private skip(current: Current, segment: Segment) {
    current.skipped.add(segment)
    void this.mpv.command('seek', segment.endMs / 1000, 'absolute+exact').catch(() => {})
  }

  private onPress() {
    const current = this.current
    if (!current?.segment) return
    if (current.segment.kind === 'credits') void this.playNext().catch((error) => this.cannotPlay(current.next!, error))
    else this.skip(current, current.segment)
  }

  private showButton(label: string) {
    void this.mpv.command('script-message-to', 'serenity', 'serenity-button', label).catch(() => {})
  }

  private keepWindow(keep: boolean) {
    this.windowKept = keep
    return this.mpv.set('force-window', keep ? 'yes' : 'no').catch(() => {})
  }

  /** An empty window that was told to stay only goes away with mpv itself. */
  private closeWindow() {
    if (!this.windowKept) return
    this.windowKept = false
    void this.mpv.quit()
  }

  private async finishAndFollow(current: Current) {
    const next = this.settings().autoplay ? current.next : undefined
    const asks = this.asks
    await this.finish({ following: next !== undefined })
    if (!next || asks !== this.asks) return
    await this.play(current.jellyfin, next, this.languagesNow(current), next.resumeMs).catch((error) => {
      this.closeWindow()
      this.cannotPlay(next, error)
    })
  }

  private cannotPlay(title: Title, error: unknown) {
    this.notify({ type: 'ended', problem: error instanceof FriendlyError ? error.message : `Couldn’t start ${titleText(title)}.`, retry: { title } })
  }

  /** The languages in use, counting any track changed inside mpv. */
  private languagesNow({ info: { tracks }, languages, chosen, aid, sid, subtitled }: Current): Languages {
    if (!chosen) return languages
    const usual = chooseTracks(tracks, languages)
    const now = (kind: Track['kind'], id: unknown, before?: Track) => {
      if (id === false) return kind === 'audio' || !subtitled ? before : undefined
      const list = tracks.filter((track) => track.kind === kind)
      return typeof id === 'number' ? (list[id - 1] ?? before) : before
    }
    // Compared with what settings would have picked, so a choice made by hand carries over too.
    return languagesAfter(languages, usual, { audio: now('audio', aid, chosen.audio), subtitles: now('subtitles', sid, chosen.subtitles) })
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
  private async finish({ problem, following = false }: { problem?: string; following?: boolean } = {}) {
    const current = this.current
    if (!current) return
    this.current = undefined
    clearInterval(this.timer)
    this.showButton('')
    const { showId } = current.title
    const languages = this.languagesNow(current)
    if (current.loaded && showId && (languages.audio !== current.languages.audio || languages.subtitles !== current.languages.subtitles)) this.notify({ type: 'languages', showId, languages })
    if (current.loaded && isFinished(current.positionMs, current.durationMs, current.segments)) this.notify({ type: 'finished', title: current.title })
    if (!following) this.closeWindow()
    const saved = current.loaded ? await Promise.race([this.outbox.send(current.jellyfin, progressOf(current), current.queue), wait(SAVE_WAIT_MS, false)]) : undefined
    const place = saved === false ? 'Your place is saved on this PC, and goes to Jellyfin when it’s back.' : problem && saved ? 'Your place was saved.' : ''
    this.notify({
      type: 'ended',
      problem: [problem, place].filter(Boolean).join(' ') || undefined,
      ...(problem && { retry: { title: { ...current.title, resumeMs: current.positionMs }, picks: current.picks } }),
    })
  }

  private showNow({ title, next, positionMs, durationMs, paused }: Current) {
    this.notify({ type: 'playing', now: { item: title, title: titleText(title), next: next && titleText(next), positionMs, durationMs, paused } })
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
