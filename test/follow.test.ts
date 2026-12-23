import { expect, it } from 'vitest'
import { languagesAfter, nextEpisode } from '../src/main/follow'
import type { Track } from '../src/shared/tracks'
import type { Title } from '../src/shared/types'

const episode = (season: number, number: number) => ({ id: `${season}-${number}`, season, episode: number }) as Title
const show = [episode(0, 1), episode(0, 2), episode(1, 1), episode(1, 2), episode(2, 1)]

it('goes on to the next season, and never into the specials', () => {
  expect(nextEpisode(show, episode(1, 1))?.id).toBe('1-2')
  expect(nextEpisode(show, episode(1, 2))?.id).toBe('2-1')
  expect(nextEpisode(show, episode(2, 1))).toBeUndefined()
  expect(nextEpisode(show, episode(0, 1))?.id).toBe('0-2')
  expect(nextEpisode(show, episode(0, 2))).toBeUndefined()
})

it('follows tracks you changed, and otherwise your settings', () => {
  const track = (kind: Track['kind'], language: string) => ({ kind, language }) as Track
  const [jpn, eng, english] = [track('audio', 'jpn'), track('audio', 'en'), track('subtitles', 'eng')]
  const settings = { audio: 'jpn', subtitles: 'eng' }
  const before = { audio: jpn, subtitles: english }
  expect(languagesAfter(settings, before, before)).toEqual(settings)
  expect(languagesAfter(settings, before, { audio: eng })).toEqual({ audio: 'eng', subtitles: 'off' })
  expect(languagesAfter({ audio: 'eng', subtitles: 'off' }, { audio: eng }, { audio: eng, subtitles: english })).toEqual({ audio: 'eng', subtitles: 'eng' })
})
