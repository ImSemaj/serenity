import { randomUUID } from 'node:crypto'
import { createServer, type Server, type Socket } from 'node:net'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { activityFor, Discord } from '../src/main/discord'
import type { NowPlaying, Title } from '../src/shared/types'

const episode: Title = { id: 'e7', kind: 'Episode', name: 'The river turns', show: 'Lantern Tide', showId: 'lantern', season: 1, episode: 7, runtimeMs: 1_440_000, resumeMs: 0, watched: false, overview: '', added: 0, lastPlayed: 0, images: {} }
const movie: Title = { id: 'm', kind: 'Movie', name: 'Harrow Pass', show: '', year: 2024, runtimeMs: 7_200_000, resumeMs: 0, watched: false, overview: '', added: 0, lastPlayed: 0, images: {} }
const playing = (item: Title, positionMs = 60_000, paused = false): NowPlaying => ({ item, title: item.name, positionMs, durationMs: item.runtimeMs, paused })

let pipe: string
let server: Server
let sockets: Socket[]
let activities: any[]
let handshakes: any[]
let discord: Discord

beforeEach(async () => {
  const name = `discord-test-${randomUUID()}`
  pipe = process.platform === 'win32' ? `\\\\?\\pipe\\${name}` : join(tmpdir(), name)
  ;[sockets, activities, handshakes] = [[], [], []]
  server = createServer((socket) => {
    sockets.push(socket)
    let buffer = Buffer.alloc(0)
    socket.on('error', () => {})
    socket.on('data', (chunk) => {
      buffer = Buffer.concat([buffer, chunk])
      while (buffer.length >= 8 && buffer.length >= 8 + buffer.readInt32LE(4)) {
        const [op, length] = [buffer.readInt32LE(0), buffer.readInt32LE(4)]
        const body = JSON.parse(buffer.subarray(8, 8 + length).toString())
        buffer = buffer.subarray(8 + length)
        if (op === 0) {
          handshakes.push(body)
          const ready = Buffer.from('{"cmd":"DISPATCH","evt":"READY"}')
          const head = Buffer.alloc(8)
          head.writeInt32LE(1, 0)
          head.writeInt32LE(ready.length, 4)
          socket.write(head) // split on purpose: pipes don't keep messages whole
          setTimeout(() => socket.write(ready), 5)
        } else activities.push(body.args.activity)
      }
    })
  })
  await new Promise<void>((resolve) => server.listen(pipe, resolve))
  discord = new Discord('123', async () => 'https://image.example.org/p.jpg', 100, ['/nowhere/discord-ipc-0', pipe])
})
afterEach(async () => {
  discord.close()
  for (const socket of sockets) socket.destroy()
  await new Promise((resolve) => server.close(resolve))
})
const sent = (count: number) => vi.waitFor(() => expect(activities).toHaveLength(count))
const quiet = () => new Promise((resolve) => setTimeout(resolve, 250))

it('shows the show, episode, poster and time left', async () => {
  discord.update(playing(episode))
  await sent(1)
  expect(handshakes).toEqual([{ v: 1, client_id: '123' }])
  expect(activities[0]).toMatchObject({ type: 3, details: 'Lantern Tide', state: 'Season 1, episode 7: The river turns', assets: { large_image: 'https://image.example.org/p.jpg' } })
  expect(activities[0].timestamps.end - activities[0].timestamps.start).toBe(1_440_000)
})

it('stays quiet while time simply passes, and speaks up on a pause, a seek and the end', async () => {
  discord.update(playing(episode, 60_000))
  await sent(1)
  discord.update(playing(episode, 60_300))
  await quiet()
  expect(activities).toHaveLength(1)

  discord.update(playing(episode, 60_300, true))
  await sent(2)
  expect(activities[1].state).toBe('Paused, Season 1, episode 7: The river turns')
  expect(activities[1].timestamps).toBeUndefined()

  discord.update(playing(episode, 60_300))
  await sent(3)
  discord.update(playing(episode, 600_000))
  await sent(4)
  discord.update(undefined)
  await sent(5)
  expect(activities[4]).toBeNull()
})

it('switches titles', async () => {
  discord.update(playing(episode))
  await sent(1)
  discord.update(undefined)
  discord.update(playing(movie, 0))
  await vi.waitFor(() => expect(activities.at(-1)).toMatchObject({ details: 'Harrow Pass', state: '2024' }))
})

it('does nothing without an application ID', async () => {
  const off = new Discord('', async () => undefined, 100, [pipe])
  off.update(playing(movie))
  await quiet()
  expect(handshakes).toHaveLength(0)
})

it('keeps text inside Discord’s limits', () => {
  expect(activityFor(playing({ ...movie, name: 'M' }), 0).details.length).toBe(2)
  expect(activityFor(playing({ ...movie, name: 'x'.repeat(300) }), 0).details.length).toBe(128)
})
