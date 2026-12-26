import { afterEach, beforeEach, expect, it } from 'vitest'
import { KEY_URL, Updates } from '../src/main/updates'
import type { UpdateStatus } from '../src/shared/types'

let key: string | undefined
let automatic: boolean
let answer: number
let repo: number | undefined
let feeds: Record<string, unknown>[]
let installed: number
let newest: string | undefined
let trouble: object | undefined
let seen: string[]
let updates: Updates

const updater = {
  autoDownload: true,
  autoInstallOnAppQuit: true,
  logger: console,
  setFeedURL: (feed: object) => void feeds.push(feed as Record<string, unknown>),
  checkForUpdates: async () => {
    if (trouble) throw trouble
    return { isUpdateAvailable: newest !== undefined, updateInfo: { version: newest } }
  },
  downloadUpdate: async () => [],
  quitAndInstall: () => void installed++,
}
const make = (supported = true) =>
  new Updates(supported ? (updater as never) : undefined, { read: async () => key, write: async (value) => void (key = value) }, async (_url, init) => {
    if (new Headers(init?.headers).has('Authorization')) return new Response('{}', { status: answer })
    if (!repo) throw new Error('offline')
    return new Response('{}', { status: repo })
  }, () => automatic, (status: UpdateStatus) => seen.push(status.state))

beforeEach(() => {
  key = undefined
  automatic = true
  answer = 200
  repo = 404 // Private.
  feeds = []
  installed = 0
  newest = '9.0.0'
  trouble = undefined
  seen = []
  updates = make()
})
afterEach(() => updates.close())

it('waits for a key while the repo is private', async () => {
  await updates.start()
  await updates.check()
  expect(feeds).toEqual([])
  expect(updates.status()).toEqual({ supported: true, locked: true, hasKey: false, state: 'idle' })
})

it('needs no key once the repo is public, and stops sending an old one', async () => {
  repo = 200
  key = 'k'
  await updates.start()
  await updates.check()
  expect(feeds).toEqual([{ provider: 'github', owner: 'ImSemaj', repo: 'serenity', private: false }])
  expect(updates.status()).toMatchObject({ locked: false, hasKey: true, state: 'ready' })
  await updates.forgetKey()
  expect(key).toBeUndefined()
  expect(updates.status()).toMatchObject({ locked: false, hasKey: false, state: 'ready' })
})

it('still uses the key it has when GitHub won’t say', async () => {
  repo = undefined
  key = 'k'
  await updates.start()
  await updates.check()
  expect(feeds[0]).toMatchObject({ private: true, token: 'k' })
})

it('takes a key that works, then downloads and installs', async () => {
  await updates.saveKey(' github_pat_x \n')
  await updates.check()
  expect(key).toBe('github_pat_x')
  expect(feeds[0]).toMatchObject({ provider: 'github', owner: 'ImSemaj', repo: 'serenity', private: true, token: 'github_pat_x' })
  expect(seen).toEqual(['checking', 'available', 'downloading', 'ready'])
  expect(JSON.stringify(updates.status())).not.toContain('github_pat')
  updates.install()
  expect(installed).toBe(1)
})

it('ignores GitHub tokens that other tools left on the computer', () => {
  Object.assign(process.env, { GH_TOKEN: 'other', GITHUB_TOKEN: 'other' })
  make()
  expect([process.env.GH_TOKEN, process.env.GITHUB_TOKEN]).toEqual([undefined, undefined])
})

it('explains a key that doesn’t work, and doesn’t keep it', async () => {
  answer = 401
  await expect(updates.saveKey('x')).rejects.toThrow('didn’t accept that key')
  answer = 404
  await expect(updates.saveKey('x')).rejects.toThrow('can’t see the Serenity repo')
  expect(key).toBeUndefined()
})

it('waits to be asked when updates aren’t automatic', async () => {
  automatic = false
  key = 'k'
  await updates.start()
  await updates.check()
  expect(updates.status()).toMatchObject({ state: 'available', version: '9.0.0' })
  expect(updater.autoInstallOnAppQuit).toBe(false)
  updates.install() // Nothing downloaded yet.
  expect(installed).toBe(0)
  await updates.download()
  expect(updates.status().state).toBe('ready')
})

it('stays quiet while a release is still being built, and says when a key has run out', async () => {
  key = 'k'
  trouble = Object.assign(new Error('Cannot find latest.yml'), { code: 'ERR_UPDATER_CHANNEL_FILE_NOT_FOUND' })
  await updates.start()
  await updates.check()
  expect(updates.status().state).toBe('current')
  trouble = new Error('Unable to find latest version: HttpError: 401 "Bad credentials" authorization: token k')
  await updates.check()
  expect(updates.status()).toEqual({ supported: true, locked: true, hasKey: true, state: 'failed', problem: expect.stringContaining('stopped working') })
})

it('asks GitHub for a key that can only read', () => {
  const asked = new URL(KEY_URL).searchParams
  expect(asked.get('contents')).toBe('read')
  expect([...asked.keys()].sort()).toEqual(['contents', 'description', 'expires_in', 'name', 'target_name'])
})
