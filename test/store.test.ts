import { mkdtemp, readFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { expect, it } from 'vitest'
import { Store } from '../src/main/store'

const cipher = {
  encrypt: async (text: string) => Buffer.from([...text].reverse().join('')),
  decrypt: async (data: Buffer) => [...data.toString()].reverse().join(''),
}
const session = { server: 'http://nas', serverName: 'NAS', userId: 'u', userName: 'james', deviceId: 'd', token: 'secret-token' }

it('remembers the sign-in without writing the token in plain text', async () => {
  const file = join(await mkdtemp(join(tmpdir(), 'serenity-')), 'serenity.json')
  const store = await Store.open(file, cipher)
  await store.saveSession(session)
  expect(await readFile(file, 'utf8')).not.toContain('secret-token')

  const reopened = await Store.open(file, cipher)
  expect(reopened.installId).toBe(store.installId)
  expect(await reopened.session()).toEqual(session)

  await reopened.saveSession(undefined)
  expect(await (await Store.open(file, cipher)).session()).toBeUndefined()
})

it('asks for a new sign-in when the token can’t be read', async () => {
  const file = join(await mkdtemp(join(tmpdir(), 'serenity-')), 'serenity.json')
  await (await Store.open(file, cipher)).saveSession(session)
  const other = await Store.open(file, { ...cipher, decrypt: () => Promise.reject(new Error('wrong user')) })
  expect(await other.session()).toBeUndefined()
})

it('remembers languages for one show at a time', async () => {
  const file = join(await mkdtemp(join(tmpdir(), 'serenity-')), 'serenity.json')
  const store = await Store.open(file, cipher)
  await store.setLanguagesOf('a', { audio: 'eng', subtitles: 'off' })
  await store.setLanguagesOf('b', { audio: 'jpn', subtitles: 'fre' })
  await store.setLanguagesOf('a')
  const reopened = await Store.open(file, cipher)
  expect(['a', 'b', 'toString', undefined].map((id) => reopened.languagesOf(id))).toEqual([undefined, { audio: 'jpn', subtitles: 'fre' }, undefined, undefined])
})

it('encrypts the AniList code too', async () => {
  const file = join(await mkdtemp(join(tmpdir(), 'serenity-')), 'serenity.json')
  const store = await Store.open(file, cipher)
  await store.setAniList({ account: { name: 'ImSemaj', token: 'anilist-token' } })
  await store.setAniList({ last: 'Frieren S1 E1' })
  expect(await readFile(file, 'utf8')).not.toContain('anilist-token')
  expect(await (await Store.open(file, cipher)).aniList()).toEqual({ account: { name: 'ImSemaj', token: 'anilist-token' }, pending: [], last: 'Frieren S1 E1' })
  await store.setAniList({ account: undefined })
  expect((await store.aniList()).account).toBeUndefined()
})
