import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { authHeader, cleanServer, deviceIdFor, Jellyfin, toMs, toTicks } from '../src/main/jellyfin'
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

  it('explains an empty or broken address', () => {
    expect(() => cleanServer(' ')).toThrow('Enter your Jellyfin address.')
    expect(() => cleanServer('http://')).toThrow('doesn’t look right')
  })
})

describe('sign-in', () => {
  it('signs in and lists what is in progress', async () => {
    const client = await signIn(server.url)
    expect(client.session).toMatchObject({ serverName: 'James-Server', userName: 'james', token: TOKEN })
    expect(await client.continueWatching()).toMatchObject([{ name: 'The river turns', show: 'Lantern Tide', resumeMs: 12_000 }])
  })
  it('says when the password is wrong', () => expect(signIn(server.url, 'nope')).rejects.toThrow('username or password is wrong'))
  it('says when nothing answers', () => expect(signIn('http://127.0.0.1:9')).rejects.toThrow('Can’t reach Jellyfin'))
  it('notices when it has been signed out', async () => {
    const { session } = await signIn(server.url)
    const stale = new Jellyfin({ ...session, token: 'old' }, '0.1.0', fetch)
    await expect(stale.continueWatching()).rejects.toMatchObject({ code: 'signed-out' })
  })
})

describe('requests', () => {
  it('names item types, which Jellyfin 12 needs to search inside folders', async () => {
    await (await signIn(server.url)).search('harrow')
    expect(server.requests.at(-1)).toContain('includeItemTypes=Movie%2CSeries%2CEpisode')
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
