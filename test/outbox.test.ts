import { afterEach, beforeEach, expect, it } from 'vitest'
import { Jellyfin } from '../src/main/jellyfin'
import { Outbox, type Unsent } from '../src/main/outbox'
import { fakeJellyfin } from './fake-jellyfin'

const SAVED = Date.UTC(2026, 11, 20, 20)
const minutes = (count: number) => count * 60_000
let server: Awaited<ReturnType<typeof fakeJellyfin>>
let jellyfin: Jellyfin
let unsent: Unsent[]
let arrived: number
let outbox: Outbox

const start = () => new Outbox({ read: () => unsent, write: async (list) => void (unsent = list) }, () => jellyfin, () => arrived++, 60_000)
const waiting = (itemId: string, positionMs = minutes(20), more: Partial<Unsent> = {}): Unsent => ({
  server: jellyfin.session.server, userId: jellyfin.session.userId, savedAt: SAVED, progress: { itemId, sourceId: 'source', positionMs, paused: false }, ...more,
})

beforeEach(async () => {
  const played = (after: number, position: number, Played = false) => ({ LastPlayedDate: new Date(SAVED + after).toISOString(), PlaybackPositionTicks: position * 10_000, Played })
  const film = (Id: string, UserData: object) => ({ Id, Type: 'Movie', Name: Id, UserData })
  server = await fakeJellyfin({
    items: [
      film('untouched', played(-minutes(30), minutes(5))),
      film('watched-on-tv', played(minutes(90), minutes(50))),
      film('finished-on-tv', played(minutes(5), 0, true)),
      film('guessed-by-jellyfin', played(minutes(6), minutes(22))), // The PC lost its network, so Jellyfin closed the session itself.
    ],
  })
  jellyfin = await Jellyfin.signIn(server.url, 'james', 'right', 'install', '0.1.0', fetch)
  unsent = []
  arrived = 0
})
afterEach(async () => {
  outbox.close()
  await server.close()
})

it('sends what is waiting, but never over something watched since', async () => {
  unsent = ['untouched', 'watched-on-tv', 'finished-on-tv', 'guessed-by-jellyfin', 'deleted'].map((id) => waiting(id))
  outbox = start()
  await outbox.flush(jellyfin)
  expect(server.reports.map((report) => [report.itemId, report.seconds])).toEqual([['untouched', 1200], ['guessed-by-jellyfin', 1200]])
  expect(unsent).toEqual([])
  expect(arrived).toBe(1)
})

it('keeps everything while the server is down, and leaves other people’s alone', async () => {
  const other = waiting('untouched', 1000, { userId: 'someone-else' })
  unsent = [waiting('untouched'), waiting('guessed-by-jellyfin'), other]
  outbox = start()
  server.state.brokenPaths = ['/Items']
  await outbox.flush(jellyfin)
  expect(unsent).toHaveLength(3)
  server.state.brokenPaths = []
  await outbox.flush(jellyfin)
  expect(unsent).toEqual([other])
})

it('only keeps the newest position of a title', async () => {
  outbox = start()
  server.state.failReports = true
  for (const at of [5, 9]) expect(await outbox.send(jellyfin, waiting('untouched', minutes(at)).progress, Promise.resolve())).toBe(false)
  expect(unsent).toHaveLength(1)
  expect(outbox.placeOf(jellyfin, 'untouched')).toBe(minutes(9))
})
