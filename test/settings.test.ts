import { expect, it } from 'vitest'
import { type Settings, settingsFrom } from '../src/shared/settings'

const NAMES = ['Anime', 'Anime Movies', 'Film Francais', 'Japan Movies', 'Korean Movies', 'Korean TV Shows', 'Movies', 'Series Francaises', 'TV Shows']
const server = NAMES.map((name) => ({ id: `id ${name}`, name }))
const shown = (settings: Settings) => settings.libraries.filter((library) => library.shown).map((library) => library.name)

it('starts with the agreed defaults', () => {
  const settings = settingsFrom(undefined, server)
  expect(shown(settings)).toEqual(['Movies', 'TV Shows', 'Anime', 'Anime Movies'])
  expect(settings.libraries.map(({ name }) => name).slice(4)).toEqual(['Film Francais', 'Japan Movies', 'Korean Movies', 'Korean TV Shows', 'Series Francaises'])
  expect(settings.libraries.every((library) => library.used)).toBe(true)
  expect(settings).toMatchObject({ source: 'recent', rotateSeconds: 9, background: 'artwork', size: 'medium', subtitleSize: 'medium', useMpvConfig: true, autoplay: true, intros: 'button', discord: true, updates: true })
  expect(settings.topRows).toEqual(['watching', 'recent', 'pick'].map((id) => ({ id, shown: true })))
})

it('comes back exactly as it was saved', () => {
  const first = settingsFrom(undefined, server)
  const changed: Settings = {
    ...first,
    topRows: [first.topRows[2]!, { ...first.topRows[0]!, shown: false }, first.topRows[1]!],
    libraries: first.libraries.toReversed().map((library, index) => ({ ...library, shown: index % 2 === 0, used: index > 2, languages: { audio: 'kor', subtitles: 'off' }, sort: { by: index % 2 ? 'year' : 'added', descending: index > 4 } })),
    source: 'random', rotateSeconds: 0, background: 'black', sort: { by: 'rating', descending: true }, size: 'large', subtitleSize: 'small', useMpvConfig: false, autoplay: false, intros: 'skip', discord: false, updates: false,
  }
  const saved = JSON.parse(JSON.stringify(settingsFrom(changed)))
  expect(settingsFrom(saved, server)).toEqual(changed)
  expect(settingsFrom(saved)).toEqual(changed) // With the server off.
})

it('keeps up with the server’s libraries', () => {
  const saved = settingsFrom(undefined, server)
  saved.libraries[0]!.shown = false
  const now = settingsFrom(saved, [
    { id: 'new id', name: 'Movies' }, // Deleted and made again.
    { id: 'id Anime', name: 'Anime Shows' }, // Renamed.
    { id: 'id Documentaries', name: 'Documentaries' }, // New.
  ])
  expect(now.libraries.map(({ id, name, shown }) => [id, name, shown])).toEqual([
    ['new id', 'Movies', false],
    ['id Anime', 'Anime Shows', true],
    ['id Documentaries', 'Documentaries', false],
  ])
  expect(now.libraries[1]!.languages.audio).toBe('jpn')
})

it('carries over the old color switch', () => {
  expect(settingsFrom({ matchColors: false }).background).toBe('dark')
  expect(settingsFrom({ matchColors: true }).background).toBe('artwork')
  expect(settingsFrom({ matchColors: false, background: 'black' }).background).toBe('black')
})

it('survives a damaged file', () => {
  const broken = { topRows: [{ id: 'nope' }, null, { id: 'recent' }, { id: 'recent' }], libraries: 'x', source: 5, rotateSeconds: 'fast', size: 'toString', subtitleSize: 'huge', sort: { by: 'nope' }, discord: 'yes' } as unknown as Settings
  const settings = settingsFrom(broken, server)
  expect(settings.topRows.map(({ id }) => id)).toEqual(['recent', 'watching', 'pick'])
  expect({ ...settings, topRows: [] }).toEqual({ ...settingsFrom(undefined, server), topRows: [] })
})
