import { createServer } from 'node:http'
import type { AddressInfo } from 'node:net'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { addressesFor, authHeader, cleanServer, deviceIdFor, Jellyfin, toMs, toTicks, upNext } from '../src/main/jellyfin'
import { type Settings, settingsFrom } from '../src/shared/settings'
import type { Browse } from '../src/shared/types'
import { fakeJellyfin, TOKEN } from './fake-jellyfin'

let server: Awaited<ReturnType<typeof fakeJellyfin>>
beforeAll(async () => void (server = await fakeJellyfin()))
afterAll(() => server.close())

const signIn = (address: string, password = 'right') => Jellyfin.signIn(address, 'james', password, 'install', '0.1.0', fetch)

describe('addresses', () => {
  it.each([
    ['192.168.1.10:8096', 'http://192.168.1.10:8096'],
    ['https://jellyfin.example.com/', 'https://jellyfin.example.com'],
    ['http://nas:8096/web/index.html', 'http://nas:8096'],
    ['https://example.com/jellyfin/web/#/home', 'https://example.com/jellyfin'],
  ])('cleans %s', (input, expected) => expect(cleanServer(input)).toBe(expected))

  it.each([
    ['jellyfin.example.com', ['https://jellyfin.example.com']], // Never plain http unless it's typed out.
    ['8.8.8.8:8096', ['https://8.8.8.8:8096']],
    ['172.32.0.1', ['https://172.32.0.1']],
    ['http://jellyfin.example.com', ['https://jellyfin.example.com', 'http://jellyfin.example.com']],
    ['HTTPS://nas:8920', ['https://nas:8920']],
    ['192.168.1.10:8096', ['https://192.168.1.10:8096', 'http://192.168.1.10:8096']],
    ['nas:8096', ['https://nas:8096', 'http://nas:8096']],
    ['tower.local', ['https://tower.local', 'http://tower.local']],
    ['100.100.1.2:8096', ['https://100.100.1.2:8096', 'http://100.100.1.2:8096']], // Tailscale.
    ['[fd00::1]:8096', ['https://[fd00::1]:8096', 'http://[fd00::1]:8096']],
  ])('tries %s safely', (input, expected) => expect(addressesFor(input)).toEqual(expected))

  it('explains an empty or broken address', () => {
    expect(() => cleanServer(' ')).toThrow('Enter your Jellyfin address.')
    expect(() => cleanServer('http://')).toThrow('doesn’t look right')
  })
})

describe('collections', () => {
  const film = (Id: string, more = {}) => ({ Id, Type: 'Movie', Name: Id, ...more })
  it('lists what else is in them', async () => {
    const shelf = await fakeJellyfin({ items: [{ Id: 'box', Type: 'BoxSet', Name: 'The Pass Collection' }, film('one', { collection: 'box' }), film('two', { collection: 'box' }), film('alone', { collection: 'small' }), { Id: 'small', Type: 'BoxSet', Name: 'Small' }, film('none')] })
    const client = await signIn(shelf.url)
    expect((await client.collections('two')).map(({ name, titles }) => [name, titles.map(({ id }) => id)])).toEqual([['The Pass Collection', ['one']]])
    expect(await client.collections('alone')).toEqual([]) // Nothing else to show.
    expect(await client.collections('none')).toEqual([])
    await shelf.close()
  })
})

describe('sign-in', () => {
  it('signs in and lists what is in progress', async () => {
    const client = await signIn(server.url)
    expect(client.session).toMatchObject({ serverName: 'James-Server', userName: 'james', token: TOKEN })
    expect(await client.continueWatching()).toMatchObject([{ name: 'The river turns', show: 'Lantern Tide', resumeMs: 12_000 }])
  })
  /** Stands in for a server on the internet, and keeps what was sent over plain http. */
  const internet = (secure: boolean) => {
    const plain: string[] = []
    const fetchFn = async (url: string, init?: RequestInit) => {
      if (url.startsWith('http:')) plain.push(String(init?.body ?? ''))
      if (url.startsWith('https:') && !secure) throw new Error('refused')
      return fetch(url.replace(/^https?:\/\/jellyfin\.example\.com/, server.url), init)
    }
    return { plain, open: (address: string) => Jellyfin.signIn(address, 'james', 'right', 'install', '0.1.0', fetchFn) }
  }
  it('uses https when the address was typed without it', async () => {
    for (const address of ['jellyfin.example.com', 'http://jellyfin.example.com']) {
      const { plain, open } = internet(true)
      expect((await open(address)).session.server).toBe('https://jellyfin.example.com')
      expect(plain).toEqual([])
    }
  })
  it('never falls back to plain http on the internet by itself', async () => {
    const { plain, open } = internet(false)
    await expect(open('jellyfin.example.com')).rejects.toThrow('securely')
    expect(plain).toEqual([])
    expect((await open('http://jellyfin.example.com')).session.server).toBe('http://jellyfin.example.com') // Asked for.
  })
  it('sends nothing private on to where a redirect points', async () => {
    const reached: string[] = []
    const other = createServer((request, response) => void (reached.push(String(request.headers.authorization)), response.end('{"Version":"12"}'))).listen(0)
    const port = (other.address() as AddressInfo).port
    const moved = createServer((_request, response) => void response.writeHead(307, { location: `http://127.0.0.1:${port}/` }).end()).listen(0)
    const address = `http://127.0.0.1:${(moved.address() as AddressInfo).port}`
    await expect(signIn(address)).rejects.toThrow('Can’t reach Jellyfin')
    const { session } = await signIn(server.url)
    await expect(new Jellyfin({ ...session, server: address }, '0.1.0', fetch).continueWatching()).rejects.toThrow('Can’t reach Jellyfin')
    expect(reached).toEqual([])
    other.close()
    moved.close()
  })
  it('says when the password is wrong', () => expect(signIn(server.url, 'nope')).rejects.toThrow('username or password is wrong'))
  it('says when nothing answers', () => expect(signIn('http://127.0.0.1:9')).rejects.toThrow('Can’t reach Jellyfin'))
  it('notices when it has been signed out', async () => {
    const { session } = await signIn(server.url)
    const stale = new Jellyfin({ ...session, token: 'old' }, '0.1.0', fetch)
    await expect(stale.continueWatching()).rejects.toMatchObject({ code: 'signed-out' })
  })
})

describe('home', () => {
  const open = async (change: Partial<Settings> = {}) => {
    const client = await signIn(server.url)
    return client.home({ ...settingsFrom({}, await client.libraries()), ...change })
  }
  it('fills every part, newest first', async () => {
    const home = await open()
    // The show was added first, but its newest episode came last.
    expect(home.recent.map((title) => title.name)).toEqual(['Lantern Tide', 'Harrow Pass'])
    expect(home.featured.map((title) => title.name)).toEqual(['Lantern Tide', 'Harrow Pass'])
    expect(home.shelves.map((shelf) => shelf.name)).toEqual(['Movies', 'Anime'])
    expect(home.watching.map((title) => title.id)).toEqual(['episode']) // Not episode 8 as well: one card per show.
    expect(home.featured[0]?.images).toMatchObject({ logo: 'serenity-art://image/lantern/Logo/l2' })
  })
  it('leaves a library out of suggestions but keeps its row', async () => {
    const { libraries } = settingsFrom({}, await (await signIn(server.url)).libraries())
    for (const source of ['recent', 'unwatched', 'random'] as const) {
      const home = await open({ source, libraries: libraries.map((library) => ({ ...library, used: library.name !== 'Anime' })) })
      for (const titles of [home.featured, home.recent, home.picks]) expect(titles.map((title) => title.name)).toEqual(['Harrow Pass'])
      expect(home.shelves.map((shelf) => shelf.titles.length)).toEqual([1, 1])
    }
  })
  it('mixes unstarted next episodes in by when the show was last watched', async () => {
    const at = (day: number) => ({ LastPlayedDate: `2026-12-${day}T20:00:00Z` })
    const episode = (Id: string, show: string, UserData: object, more = {}) => ({ Id, Type: 'Episode', Name: Id, SeriesName: show, SeriesId: show, UserData, ...more })
    const busy = await fakeJellyfin({
      items: [
        { Id: 'old-movie', Type: 'Movie', Name: 'Old movie', UserData: { PlaybackPositionTicks: 5, ...at(10) } },
        episode('office', 'office-show', { PlaybackPositionTicks: 5, ...at(22) }),
        // Dexter: episode 1 watched, episode 2 not started.
        episode('dexter-1', 'dexter-show', { Played: true, ...at(21) }),
        episode('dexter-2', 'dexter-show', {}, { nextUp: true }),
        // Half watched long ago, but the show has moved on since.
        episode('stale', 'moved-on', { PlaybackPositionTicks: 5, ...at(11) }),
        episode('moved-1', 'moved-on', { Played: true, ...at(12) }),
        episode('moved-2', 'moved-on', {}, { nextUp: true }),
      ],
    })
    const watching = await (await signIn(busy.url)).continueWatching()
    await busy.close()
    expect(watching.map((title) => title.id)).toEqual(['office', 'dexter-2', 'moved-2', 'old-movie'])
  })
  it('still opens when one part fails', async () => {
    server.state.brokenPaths = ['/Shows/NextUp', '/UserItems']
    const home = await open()
    server.state.brokenPaths = []
    expect(home.watching).toEqual([])
    expect(home.recent).toHaveLength(2)
  })
  it('leaves out libraries that aren’t movies or shows', async () => {
    expect((await (await signIn(server.url)).libraries()).map((library) => library.name)).toEqual(['Movies', 'Anime'])
  })
})

describe('library pages', () => {
  const names = async (change: Partial<Browse>) => (await (await signIn(server.url)).browse({ sort: { by: 'name', descending: false }, unwatched: false, ...change }, 0)).titles.map((title) => title.name)
  it('sorts either way', async () => {
    expect(await names({})).toEqual(['Harrow Pass', 'Lantern Tide'])
    expect(await names({ sort: { by: 'name', descending: true } })).toEqual(['Lantern Tide', 'Harrow Pass'])
    expect(await names({ sort: { by: 'year', descending: false } })).toEqual(['Harrow Pass', 'Lantern Tide'])
    expect(server.requests.at(-1)).toContain('sortBy=ProductionYear%2CPremiereDate%2CSortName&sortOrder=Ascending%2CAscending%2CAscending')
    await names({ sort: { by: 'rating', descending: true } })
    expect(server.requests.at(-1)).toContain('sortBy=CommunityRating%2CSortName&sortOrder=Descending%2CAscending')
  })
  it('filters by genre and by what you haven’t watched', async () => {
    const client = await signIn(server.url)
    expect(await client.genres()).toEqual([{ id: 'genre-western', name: 'Western' }])
    expect(await client.genres('lib-anime')).toEqual([])
    expect(await names({ genre: 'genre-western' })).toEqual(['Harrow Pass'])
    await client.setWatched('movie', true)
    expect(await names({ unwatched: true })).toEqual(['Lantern Tide'])
    await client.setWatched('movie', false)
    expect(await names({ library: 'lib-movies', unwatched: true })).toEqual(['Harrow Pass'])
  })
})

describe('details', () => {
  it('opens a show on the episode in progress', async () => {
    const details = await (await signIn(server.url)).details('lantern')
    expect(details.episodes).toHaveLength(2)
    expect(details.next?.id).toBe('episode')
  })
  it('describes a movie and its file', async () => {
    const client = await signIn(server.url)
    const { cast, credits, file, library, certificate, genres, score, critics } = await client.details('movie')
    expect(cast).toEqual([{ id: 'p1', name: 'Ada Reyes', role: 'The rider', photo: 'serenity-art://image/p1/Primary/t1' }])
    expect(credits).toEqual([{ label: 'Director', names: ['Sam Holt'] }, { label: 'Writer', names: ['Sam Holt'] }, { label: 'Studio', names: ['High Road'] }])
    expect({ certificate, genres, score, critics, library: library?.name }).toEqual({ certificate: 'PG', genres: ['Western'], score: 7.25, critics: undefined, library: 'Movies' })
    expect(file?.quality).toBe('1080p, H.264, 3.8 GB')
    expect((await client.similar('movie')).map((title) => title.name)).toEqual(['Lantern Tide'])
  })
  it('finds a title’s library, for its languages', async () => {
    const client = await signIn(server.url)
    const [episode] = await client.continueWatching()
    expect(await client.libraryOf(episode!)).toEqual({ id: 'lib-anime', name: 'Anime' })
  })
  it('works out what to play next', async () => {
    const [episode] = await (await signIn(server.url)).continueWatching()
    const make = (season: number, number: number, watched = false, resumeMs = 0) => ({ ...episode!, id: `${season}-${number}`, season, episode: number, watched, resumeMs })
    expect(upNext([make(0, 1), make(1, 1), make(1, 2)])?.id).toBe('1-1') // Specials don't come first.
    expect(upNext([make(1, 1, true), make(1, 2, true), make(2, 1)])?.id).toBe('2-1')
    expect(upNext([make(1, 1, true), make(1, 2, false, 5000), make(1, 3)])?.id).toBe('1-2')
    expect(upNext([make(1, 1, true), make(1, 2, true)])?.id).toBe('1-1')
    expect(upNext([])).toBeUndefined()
    // With dates, it carries on from what was played last.
    const dated = (number: number, lastPlayed: number, watched: boolean, resumeMs = 0) => ({ ...make(1, number, watched, resumeMs), lastPlayed })
    expect(upNext([dated(1, 5, false, 5000), dated(2, 9, true), dated(3, 0, false)])?.id).toBe('1-3')
    expect(upNext([dated(1, 9, false, 5000), dated(2, 5, true), dated(3, 0, false)])?.id).toBe('1-1')
    expect(upNext([dated(1, 5, true), dated(2, 9, false), dated(3, 0, false)])?.id).toBe('1-2') // Opened briefly, so not skipped.
  })
})

describe('requests', () => {
  it('names item types, which Jellyfin 12 needs to search inside folders', async () => {
    await (await signIn(server.url)).search('harrow')
    expect(server.requests.at(-1)).toContain('includeItemTypes=Movie%2CSeries')
  })
  it('keeps the token out of the video address', async () => {
    const info = await (await signIn(server.url)).playInfo('movie')
    expect(info.url).toContain('static=true')
    expect(JSON.stringify(info)).not.toContain(TOKEN)
  })
  it('finds a poster anyone can load, and never the server’s own copy', async () => {
    const client = await signIn(server.url)
    const [episode] = await client.continueWatching()
    expect(await client.publicPoster(episode!)).toBe('https://image.example.org/lantern.jpg')
    expect(await client.publicPoster({ ...episode!, id: 'movie', showId: undefined })).toBeUndefined()
  })
  it('escapes values in the sign-in header', () => expect(authHeader('a"b', '1')).toContain('DeviceId="a%22b"'))
  it('gives each user their own device ID', () => {
    expect(deviceIdFor('pc', 'james')).toBe(deviceIdFor('pc', 'James'))
    expect(deviceIdFor('pc', 'james')).not.toBe(deviceIdFor('pc', 'guest'))
  })
  it('converts ticks', () => {
    expect(toTicks(1500)).toBe(15_000_000)
    expect(toMs(15_000_000)).toBe(1500)
    expect(toMs(undefined)).toBe(0)
  })
})
