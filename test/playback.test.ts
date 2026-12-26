import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { join } from 'node:path'
import type { Settings } from '../src/shared/settings'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { findMpv } from '../src/main/find-mpv'
import { Jellyfin } from '../src/main/jellyfin'
import { Mpv } from '../src/main/mpv'
import { Outbox, type Unsent } from '../src/main/outbox'
import { Playback } from '../src/main/playback'
import type { Languages, PlaybackEvent, Title } from '../src/shared/types'
import { fakeJellyfin, TOKEN } from './fake-jellyfin'

// These run against the real mpv, because staying in step with it is the whole point.
const path = process.env.MPV_PATH ?? (await findMpv())
if (!path && process.env.CI) throw new Error('mpv is missing, so playback would go untested')

const episode: Title = { id: 'episode', kind: 'Episode', name: 'The river turns', show: 'Lantern Tide', showId: 'lantern', season: 1, episode: 7, runtimeMs: 30_000, resumeMs: 12_000, watched: false, overview: '', added: 0, lastPlayed: 0, images: {} }
const movie: Title = { id: 'movie', kind: 'Movie', name: 'Harrow Pass', show: '', year: 2024, runtimeMs: 30_000, resumeMs: 0, watched: false, overview: '', added: 0, lastPlayed: 0, images: {} }
const anime: Languages = { audio: 'jpn', subtitles: 'eng' }

describe.skipIf(!path)('playback with real mpv', { timeout: 40_000 }, () => {
  let server: Awaited<ReturnType<typeof fakeJellyfin>>
  let jellyfin: Jellyfin
  let mpv: Mpv
  let playback: Playback
  let updates: PlaybackEvent[]
  let outbox: Outbox
  let unsent: Unsent[]
  let useConfig: boolean
  let subtitleScale: number
  let extraArgs: string[]
  let settings: Pick<Settings, 'autoplay' | 'intros'>

  const until = (check: () => unknown, timeout = 15_000) => vi.waitFor(() => { if (!check()) throw new Error('still waiting') }, { timeout, interval: 25 })
  const kinds = () => server.reports.map((report) => report.kind)
  const last = () => server.reports.at(-1)!
  const ended = () => updates.find((update) => update.type === 'ended')
  const position = () => {
    const now = updates.findLast((update) => update.type === 'playing')
    return now?.type === 'playing' ? now.now.positionMs / 1000 : -1
  }

  beforeEach(async () => {
    server = await fakeJellyfin()
    jellyfin = await Jellyfin.signIn(server.url, 'james', 'right', 'install', '0.1.0', fetch)
    updates = []
    useConfig = false
    subtitleScale = 0.8
    extraArgs = []
    settings = { autoplay: false, intros: 'button' }
    mpv = new Mpv(() => ({ path: path!, useConfig, subtitleScale, script: join(import.meta.dirname, '../resources/serenity.lua'), extraArgs: ['--vo=null', '--ao=null', ...extraArgs] }))
    unsent = []
    outbox = new Outbox({ read: () => unsent, write: async (list) => void (unsent = list) }, () => jellyfin, () => updates.push({ type: 'caught-up' }), 300)
    playback = new Playback(mpv, outbox, (update) => updates.push(update), () => settings, 1000)
  })
  afterEach(async () => {
    await playback.close()
    outbox.close()
    await server.close()
  })

  it('resumes where it stopped, with the chosen languages', async () => {
    await playback.play(jellyfin, episode, anime, 12_000)
    await until(() => position() >= 13)
    expect(server.reports[0]).toMatchObject({ kind: 'start', itemId: 'episode', seconds: 12 })

    const tracks = (await mpv.command('get_property', 'track-list')) as { type: string; lang: string; selected: boolean; codec: string }[]
    expect(tracks.find((track) => track.type === 'audio' && track.selected)?.lang).toBe('jpn')
    expect(tracks.find((track) => track.type === 'sub' && track.selected)).toMatchObject({ lang: 'eng', codec: 'ass' })
  })

  it('starts mpv again for the next title when its options change', async () => {
    await playback.play(jellyfin, movie, anime, 0)
    await until(() => position() >= 1)
    expect(await mpv.command('get_property', 'config')).toBe(false)
    useConfig = true
    await playback.play(jellyfin, episode, anime, 12_000)
    await until(() => position() >= 13)
    expect(await mpv.command('get_property', 'config')).toBe(true)
    expect(kinds().filter((kind) => kind !== 'progress')).toEqual(['start', 'stop', 'start'])
    expect(updates.filter((update) => update.type === 'ended')).toEqual([{ type: 'ended', problem: undefined }])
  })

  it('sizes subtitles from mpv’s own size, without starting mpv again', async () => {
    extraArgs = ['--sub-scale=1.5'] // As if from mpv.conf.
    const scale = () => mpv.command('get_property', 'sub-scale')
    await playback.play(jellyfin, movie, anime, 0)
    await until(() => position() >= 0)
    expect(await scale()).toBeCloseTo(1.2)
    const pid = await mpv.command('get_property', 'pid')
    subtitleScale = 1
    await mpv.scaleSubtitles()
    expect(await scale()).toBeCloseTo(1.5)
    await mpv.set('sub-scale', 1.7) // With mpv's own keys.
    await playback.play(jellyfin, episode, anime, 12_000)
    await until(() => position() >= 13)
    expect(await scale()).toBeCloseTo(1.7)
    expect(await mpv.command('get_property', 'pid')).toBe(pid)
  })

  const selected = async (type: string) => ((await mpv.command('get_property', 'track-list')) as { type: string; lang?: string; selected: boolean; external: boolean }[]).find((track) => track.type === type && track.selected)

  it('plays the tracks picked by hand', async () => {
    await playback.play(jellyfin, episode, anime, 0, { audio: 1, subtitles: null })
    await until(() => position() >= 0)
    expect(await selected('audio')).toMatchObject({ lang: 'eng' })
    expect(await selected('sub')).toBeUndefined()

    updates.length = 0
    await playback.play(jellyfin, movie, { audio: 'eng', subtitles: 'off' }, 0, { subtitles: 4 }) // The separate file.
    await until(() => position() >= 1)
    await vi.waitFor(async () => expect(await selected('sub')).toMatchObject({ external: true }), { timeout: 5000 })
  })

  it('leaves the choice to mpv when Jellyfin doesn’t list the tracks', async () => {
    server.state.unknownTracks = true
    await playback.play(jellyfin, episode, anime, 0)
    await until(() => position() >= 0)
    expect(await selected('audio')).toMatchObject({ lang: 'jpn' })
    expect(await selected('sub')).toMatchObject({ lang: 'eng' })
  })

  it('keeps the sign-in away from anything else opened in mpv', async () => {
    const sent: unknown[] = []
    const other = createServer((request, response) => void (sent.push(request.headers.authorization), response.writeHead(404).end())).listen(0)
    await playback.play(jellyfin, movie, { audio: '', subtitles: 'eng' }, 0)
    await until(() => position() >= 0)
    expect(await mpv.command('get_property', 'http-header-fields')).toEqual([`Authorization: ${jellyfin.authorization}`]) // In one piece.
    await mpv.command('loadfile', `http://127.0.0.1:${(other.address() as AddressInfo).port}/link.mp4`)
    await until(() => sent.length > 0)
    expect(sent.every((header) => header === undefined)).toBe(true)
    expect(await mpv.command('get_property', 'http-header-fields')).toEqual([])
    other.close()
  })

  it('turns subtitles off when asked', async () => {
    await playback.play(jellyfin, episode, { audio: 'eng', subtitles: 'off' }, 0)
    await until(() => position() >= 0)
    expect(await mpv.command('get_property', 'sid')).toBe(false)
  })

  it('adds subtitles that are separate files', async () => {
    await playback.play(jellyfin, movie, { audio: '', subtitles: 'eng' }, 0)
    await until(() => server.requests.some((request) => request.includes('/Subtitles/')))
    await vi.waitFor(async () => {
      const tracks = (await mpv.command('get_property', 'track-list')) as { external: boolean }[]
      expect(tracks.some((track) => track.external)).toBe(true)
    })
  })

  it('reports as it plays, and at once on pause and seek', async () => {
    await playback.play(jellyfin, episode, anime, 0)
    await until(() => kinds().filter((kind) => kind === 'progress').length >= 3)

    await mpv.set('pause', true)
    await until(() => last().paused)
    await mpv.command('seek', 20, 'absolute+exact')
    await until(() => Math.abs(last().seconds - 20) < 0.5)
  })

  it('saves the last position when mpv is closed by hand', async () => {
    await playback.play(jellyfin, episode, anime, 5000)
    await until(() => position() >= 7)
    await mpv.command('quit').catch(() => {})
    await until(ended)
    expect(last().kind).toBe('stop')
    expect(last().seconds).toBeGreaterThanOrEqual(6.9)
    expect(ended()).toEqual({ type: 'ended', problem: undefined })
    expect(updates.some((update) => update.type === 'finished')).toBe(false)
  })

  it('saves the last position when mpv crashes, then plays again', async () => {
    await playback.play(jellyfin, episode, anime, 5000)
    await until(() => position() >= 6)
    const pid = (await mpv.command('get_property', 'pid')) as number
    process.kill(pid, 'SIGKILL')
    await until(ended)
    expect(last()).toMatchObject({ kind: 'stop', itemId: 'episode' })
    expect(last().seconds).toBeGreaterThanOrEqual(5.9)
    expect(ended()).toMatchObject({ problem: 'mpv closed unexpectedly. Your place was saved.', retry: { title: { id: 'episode' } } })
    const update = ended()
    expect(update?.type === 'ended' && update.retry!.title.resumeMs).toBeGreaterThanOrEqual(5900)

    await playback.play(jellyfin, movie, anime, 0)
    await until(() => last().itemId === 'movie' && last().kind !== 'stop')
  })

  it('stops the first title before starting the second', async () => {
    await playback.play(jellyfin, episode, anime, 5000)
    await until(() => position() >= 6)
    await playback.play(jellyfin, movie, anime, 0)
    await until(() => server.reports.some((report) => report.itemId === 'movie' && report.kind === 'progress'))

    const switched = server.reports.findIndex((report) => report.itemId === 'movie')
    expect(server.reports[switched - 1]).toMatchObject({ kind: 'stop', itemId: 'episode' })
    expect(server.reports[switched]).toMatchObject({ kind: 'start', seconds: 0 })
    expect(server.reports.slice(switched).every((report) => report.itemId === 'movie' && report.seconds < 5)).toBe(true)
  })

  it('reports the full length when a title plays to the end', async () => {
    await playback.play(jellyfin, episode, anime, 28_000)
    await until(ended)
    expect(last()).toMatchObject({ kind: 'stop' })
    expect(last().seconds).toBeGreaterThanOrEqual(29.9)
    expect(server.reports.filter((report) => report.kind === 'stop')).toHaveLength(1)
    expect(updates.filter((update) => update.type === 'finished')).toMatchObject([{ title: { id: 'episode' } }])
  })

  it('carries on by itself after a brief drop', async () => {
    server.state.cutStreamAfter = 400_000
    await playback.play(jellyfin, movie, anime, 20_000)
    await until(ended, 20_000)
    expect(last().seconds).toBeGreaterThanOrEqual(29.9)
  })

  it('never marks a title finished because the server went down', async () => {
    server.state.cutStreamAfter = 150_000
    server.state.staysDown = true
    await playback.play(jellyfin, movie, anime, 0)
    await until(ended, 35_000)
    expect(last().kind).toBe('stop')
    expect(last().seconds).toBeLessThan(25)
    expect(ended()).toMatchObject({ problem: expect.stringContaining('dropped') })
  })

  it('keeps the position on the PC until Jellyfin is back', async () => {
    await playback.play(jellyfin, episode, anime, 5000)
    await until(() => position() >= 6)
    server.state.failReports = true
    await playback.stop()
    expect(ended()).toEqual({ type: 'ended', problem: 'Your place is saved on this PC, and goes to Jellyfin when it’s back.' })
    expect(outbox.placeOf(jellyfin, 'episode')).toBeGreaterThanOrEqual(5900)
    expect(JSON.stringify(unsent)).not.toContain(TOKEN)

    server.state.failReports = false
    await until(() => updates.some((update) => update.type === 'caught-up'))
    expect(last()).toMatchObject({ kind: 'stop', itemId: 'episode' })
    expect(last().seconds).toBeGreaterThanOrEqual(5.9)
    expect(unsent).toEqual([])
  })

  it('plays the next thing straight after mpv is closed', async () => {
    // It can also go without a word.
    const closing = () => new Promise<void>((resolve) => {
      mpv.once('exit', () => resolve())
      mpv.on('event', ({ event, reason }) => event === 'end-file' && reason === 'quit' && resolve())
    })
    for (let round = 1; round <= 8; round++) {
      updates.length = 0
      await playback.play(jellyfin, episode, anime, 0)
      await until(() => position() >= 0)
      const closed = closing()
      mpv.command('quit').catch(() => {})
      await closed // It can still answer for a few milliseconds.
    }
    updates.length = 0
    await playback.play(jellyfin, movie, anime, 0)
    await until(() => position() >= 1)
  })

  describe('tracks changed in a show', () => {
    const remembered = () => updates.filter((update) => update.type === 'languages')
    const start = async (languages = anime, startMs = 0) => {
      await playback.play(jellyfin, episode, languages, startMs)
      await until(() => position() >= startMs / 1000)
      await vi.waitFor(async () => expect(await selected('audio')).toBeDefined())
    }

    it('aren’t remembered when nothing was changed, however it ends', async () => {
      await start()
      await playback.stop()
      await start()
      await mpv.command('quit').catch(() => {}) // Closing mpv's window.
      await until(() => updates.filter((update) => update.type === 'ended').length === 2)
      await start(anime, 28_000)
      await until(() => updates.filter((update) => update.type === 'ended').length === 3)
      expect(remembered()).toEqual([])
    })

    it('are remembered when mpv is closed', async () => {
      await start()
      await mpv.set('aid', 1)
      await mpv.set('sid', 'no')
      await until(() => server.reports.length >= 3)
      await mpv.command('quit').catch(() => {})
      await until(ended)
      expect(remembered()).toEqual([{ type: 'languages', showId: 'lantern', languages: { audio: 'eng', subtitles: 'off' } }])
      expect(updates.findIndex((update) => update.type === 'languages')).toBeLessThan(updates.findIndex((update) => update.type === 'ended')) // So the page can show it.
    })

    it('are remembered when picked on the details page', async () => {
      await playback.play(jellyfin, episode, anime, 0, { subtitles: null })
      await until(() => position() >= 1)
      await playback.stop()
      expect(remembered()).toMatchObject([{ languages: { audio: 'jpn', subtitles: 'off' } }])
    })

    it('don’t count subtitles that failed to load as turned off', async () => {
      server.state.failSubtitles = true
      await playback.play(jellyfin, { ...movie, showId: 'show' }, { audio: 'eng', subtitles: 'off' }, 0, { subtitles: 4 })
      await until(() => updates.some((update) => update.type === 'warning'))
      await until(() => position() >= 1)
      await playback.stop()
      expect(remembered()).toMatchObject([{ languages: { audio: 'eng', subtitles: 'eng' } }])
    })
  })

  describe('one episode after another', () => {
    const segment = (Type: string, start: number, end: number) => ({ Type, StartTicks: start * 1e7, EndTicks: end * 1e7 })
    const playing = () => updates.findLast((update) => update.type === 'playing')
    const button = () => vi.waitFor(async () => expect(await mpv.command('get_property', 'input-bindings')).toContainEqual(expect.objectContaining({ key: 'ENTER', section: expect.stringContaining('serenity') })))

    it('starts the next episode when one ends, with the tracks in use', async () => {
      settings.autoplay = true
      await playback.play(jellyfin, episode, anime, 25_000)
      await until(() => position() >= 25)
      await mpv.set('aid', 1) // Switched to English inside mpv.
      await until(() => server.reports.some((report) => report.itemId === 'episode-8' && report.kind === 'progress'), 20_000)
      const stopped = server.reports.find((report) => report.kind === 'stop')!
      expect(stopped).toMatchObject({ itemId: 'episode' })
      expect(stopped.seconds).toBeGreaterThanOrEqual(29.9)
      expect(await selected('audio')).toMatchObject({ lang: 'eng' })
      expect(await selected('sub')).toMatchObject({ lang: 'eng' })
    })

    it('stops there when that is turned off, or when you stop it', async () => {
      await playback.play(jellyfin, episode, anime, 28_000)
      await until(ended)
      await new Promise((resolve) => setTimeout(resolve, 800))
      expect(server.reports.some((report) => report.itemId === 'episode-8')).toBe(false)
    })

    it('skips an intro by itself, once', async () => {
      settings.intros = 'skip'
      server.state.segments = [segment('Intro', 3, 15)]
      await playback.play(jellyfin, episode, anime, 0)
      await until(() => position() >= 15, 8000)
      await mpv.command('seek', 5, 'absolute+exact') // Going back to watch it.
      await until(() => position() >= 7 && position() < 10)
    })

    it('shows a button for the intro, and Enter skips it', async () => {
      server.state.segments = [segment('Intro', 0, 20)]
      await playback.play(jellyfin, episode, anime, 0)
      await button()
      expect(position()).toBeLessThan(10)
      await mpv.command('keypress', 'ENTER')
      await until(() => position() >= 20, 5000)
    })

    it('offers the next episode during the credits, and counts this one as watched', async () => {
      server.state.segments = [segment('Outro', 10, 29)]
      await playback.play(jellyfin, episode, anime, 11_000)
      await until(() => playing()?.now.next === 'Lantern Tide S1 E8: What it carried')
      await button()
      await mpv.command('keypress', 'ENTER')
      await until(() => server.reports.some((report) => report.itemId === 'episode-8'))
      expect(server.reports.find((report) => report.kind === 'stop')!.seconds).toBeGreaterThanOrEqual(29.9)
    })
  })

  it('keeps the token out of the address and the command line', async () => {
    await playback.play(jellyfin, episode, anime, 0)
    await until(() => position() >= 0)
    expect(await mpv.command('get_property', 'path')).not.toContain(TOKEN)
    expect(server.requests.join('\n')).not.toContain(TOKEN)
  })
})

it('asks for mpv when the chosen file won’t run', async () => {
  const mpv = new Mpv(() => ({ path: 'definitely-not-mpv', useConfig: false }))
  await expect(mpv.ensure()).rejects.toMatchObject({ code: 'mpv-missing' })
})
