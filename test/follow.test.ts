import { expect, it } from 'vitest'
import { countEpisodes, isFinished, languagesAfter, nextEpisode } from '../src/main/follow'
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

it('counts episodes across seasons, unless one is missing', () => {
  expect(countEpisodes(show, episode(2, 1))).toEqual({ episode: 1, absolute: 3 })
  expect(countEpisodes(show, episode(1, 2))).toEqual({ episode: 2, absolute: 2 })
  expect(countEpisodes([episode(1, 1), episode(3, 1)], episode(3, 1))).toEqual({ episode: 1 })
  // Numbering that never restarts.
  expect(countEpisodes([episode(1, 1), episode(1, 2), episode(2, 3), episode(2, 4)], episode(2, 4))).toEqual({ episode: 2, absolute: 4 })
})

it('counts as finished near the end or in the credits', () => {
  const credits = [{ kind: 'credits' as const, startMs: 80_000, endMs: 95_000 }]
  expect([89_000, 90_000].map((at) => isFinished(at, 100_000, []))).toEqual([false, true])
  expect([79_000, 81_000].map((at) => isFinished(at, 100_000, credits))).toEqual([false, true])
  expect(isFinished(5000, 100_000, [{ ...credits[0]!, startMs: 0 }])).toBe(false)
})
