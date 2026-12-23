import { afterEach, describe, expect, it, vi } from 'vitest'
import { AniList, type AniListState, changeFor, fits, type Media } from '../src/main/anilist'
import { type AnimeEntry, candidates, shrink, type Watched } from '../src/main/anime-ids'

const at = new Date(2026, 11, 23, 21).getTime()
const episode = (tvdb: number, season: number, number: number, more: Partial<Watched> = {}): Watched => ({ name: `S${season} E${number}`, kind: 'Episode', at, tvdb, season, episode: number, absolute: number, ...more })

// Real entries, as the list has them.
const list = shrink([
  { type: 'TV', anilist_id: 16498, tvdb_id: 267440, themoviedb_id: { tv: 1429 }, season: { tvdb: 1, tmdb: 1 } },
  { type: 'TV', anilist_id: 99147, tvdb_id: 267440, themoviedb_id: { tv: 1429 }, season: { tvdb: 3, tmdb: 3 } },
  { type: 'TV', anilist_id: 104578, tvdb_id: 267440, themoviedb_id: { tv: 1429 }, season: { tvdb: 3, tmdb: 3 }, episode_offset: { tvdb: 12, tmdb: 12 } },
  { type: 'MOVIE', anilist_id: 100465, tvdb_id: 267440, season: { tvdb: 0 } },
  { type: 'TV', anilist_id: 154587, tvdb_id: 424536, themoviedb_id: { tv: 209867 }, season: { tvdb: 1, tmdb: 1 } },
  { type: 'TV', anilist_id: 182255, tvdb_id: 424536, themoviedb_id: { tv: 209867 }, season: { tvdb: 2, tmdb: 1 }, episode_offset: { tmdb: 28 } },
  { type: 'TV', anilist_id: 21, tvdb_id: 81797, themoviedb_id: { tv: 37854 } },
  { type: 'TV', anilist_id: 93, tvdb_id: 254931, season: { tvdb: 1 } },
  { type: 'TV', anilist_id: 94, tvdb_id: 254931, season: { tvdb: 1 } },
  { type: 'MOVIE', anilist_id: 21519, themoviedb_id: { movie: [372058] }, imdb_id: ['tt5311514'] },
  { type: 'TV', tvdb_id: 1 },
])

describe('finding the entry', () => {
  const find = (watched: Watched) => candidates(list, watched).map(({ anilist, progress }) => [anilist, progress])
  it('splits a season that AniList splits', () => {
    expect(find(episode(267440, 3, 12))).toEqual([[99147, 12]])
    expect(find(episode(267440, 3, 13))).toEqual([[104578, 1]])
  })
  it('tries both ways of numbering seasons', () => {
    expect(find(episode(424536, 2, 1))).toEqual([[182255, 1]])
    // Numbered the TMDB way: the first guess is episode 29 of 28, which AniList's own count rules out.
    expect(find(episode(424536, 1, 29, { tmdb: 209867 }))).toEqual([[154587, 29], [182255, 1]])
  })
  it('counts from the first episode for shows that are one long entry', () => {
    expect(find(episode(81797, 21, 5, { absolute: 896 }))).toEqual([[21, 896]])
    expect(find(episode(81797, 21, 5, { absolute: undefined }))).toEqual([])
  })
  it('leaves out anything unclear', () => {
    expect(find(episode(254931, 1, 3))).toEqual([]) // Two shows under one ID.
    expect(find(episode(267440, 0, 1))).toEqual([]) // A special.
    expect(find(episode(267440, 9, 1))).toEqual([])
    expect(find(episode(999, 1, 1))).toEqual([])
  })
  it('finds movies by either ID', () => {
    const movie = { name: 'Your Name.', kind: 'Movie' as const, at }
    expect(find({ ...movie, tmdb: 372058 })).toEqual([[21519, 1]])
    expect(find({ ...movie, imdb: 'tt5311514' })).toEqual([[21519, 1]])
    expect(find({ ...movie, tmdb: 1429 })).toEqual([]) // A show's number, not a movie's.
  })
})

describe('what changes on the list', () => {
  const today = { year: 2026, month: 12, day: 23 }
  const entry = (status: string, progress: number, more = {}) => ({ status, progress, repeat: 0, startedAt: {}, completedAt: {}, ...more })
  const media = (mediaListEntry?: Media['mediaListEntry'], episodes: number | null = 12): Media => ({ id: 1, episodes, mediaListEntry })
  it('starts, continues and completes', () => {
    expect(changeFor(media(), 1, at)).toEqual({ mediaId: 1, progress: 1, status: 'CURRENT', startedAt: today })
    expect(changeFor(media(entry('PLANNING', 0)), 1, at)).toMatchObject({ status: 'CURRENT', startedAt: today })
    expect(changeFor(media(entry('CURRENT', 4)), 5, at)).toEqual({ mediaId: 1, progress: 5, status: 'CURRENT' })
    expect(changeFor(media(entry('CURRENT', 11)), 12, at)).toEqual({ mediaId: 1, progress: 12, status: 'COMPLETED', completedAt: today })
    expect(changeFor(media(entry('CURRENT', 11), null), 12, at)).toMatchObject({ status: 'CURRENT' }) // Still airing.
  })
  it('never goes backwards, or touches something finished', () => {
    expect(changeFor(media(entry('CURRENT', 8)), 3, at)).toBeUndefined()
    expect(changeFor(media(entry('COMPLETED', 12)), 1, at)).toBeUndefined()
    expect(changeFor(media(entry('PAUSED', 8)), 3, at)).toMatchObject({ progress: 8, status: 'CURRENT' })
  })
  it('counts a rewatch', () => {
    expect(changeFor(media(entry('REPEATING', 3)), 4, at)).toMatchObject({ status: 'REPEATING', progress: 4 })
    expect(changeFor(media(entry('REPEATING', 11, { repeat: 1 })), 12, at)).toMatchObject({ status: 'COMPLETED', repeat: 2 })
  })
  it('turns down episodes that don’t exist yet', () => {
    expect(fits(media(null, 28), 29)).toBe(false)
    expect(fits({ id: 1, episodes: null, nextAiringEpisode: { episode: 6 } }, 5)).toBe(true)
    expect(fits({ id: 1, episodes: null, nextAiringEpisode: { episode: 6 } }, 6)).toBe(false)
  })
})

describe('sending', () => {
  let state: AniListState
  let told: string[]
  let answers: (query: string, variables: Record<string, unknown>) => { status?: number; body?: unknown }
  let saved: Record<string, unknown>[]
  let sync: AniList
  const start = (entries: AnimeEntry[] = list) => {
    state = { account: { name: 'ImSemaj', token: 'secret' }, pending: [] }
    told = []
    saved = []
    answers = (query, variables) => ({ body: { data: query.startsWith('mutation') ? (saved.push(variables), { SaveMediaListEntry: { id: 1 } }) : query.includes('Viewer') ? { Viewer: { name: 'ImSemaj' } } : { Media: { id: variables.id, episodes: variables.id === 154587 ? 28 : 12, mediaListEntry: null } } } })
    const fetchFn = async (_url: string, init?: RequestInit) => {
      const { query, variables } = JSON.parse(String(init?.body))
      const { status = 200, body = {} } = answers(query, variables)
      return new Response(JSON.stringify(body), { status })
    }
    sync = new AniList({ read: async () => state, write: async (change) => void (state = { ...state, ...change }) }, { load: async () => entries }, fetchFn, (message) => told.push(message), 50)
  }
  afterEach(() => sync.close())

  it('skips past a match that can’t be right', async () => {
    start()
    await sync.watched(episode(424536, 1, 29, { tmdb: 209867 }))
    expect(saved).toEqual([{ mediaId: 182255, progress: 1, status: 'CURRENT', startedAt: { year: 2026, month: 12, day: 23 } }])
    expect(await sync.status()).toEqual({ name: 'ImSemaj', last: 'S1 E29', waiting: 0 })
  })
  it('says so when nothing matches, and moves on', async () => {
    start()
    await sync.watched(episode(999, 1, 1, { name: 'Mystery Show S1 E1' }))
    expect(told).toEqual(['Couldn’t match Mystery Show S1 E1 on AniList, so your list wasn’t changed.'])
    expect(state.pending).toEqual([])
  })
  it('keeps everything while AniList is down, then sends it in order', async () => {
    start()
    const working = answers
    answers = () => ({ status: 503 })
    await sync.watched(episode(267440, 3, 1))
    await sync.watched(episode(267440, 3, 2))
    expect(await sync.status()).toMatchObject({ waiting: 2 })
    answers = working
    await vi.waitFor(() => expect(saved.map(({ progress }) => progress)).toEqual([1, 2]))
    await vi.waitFor(() => expect(state.pending).toEqual([]))
  })
  it('asks to connect again when the sign-in has run out, without losing anything', async () => {
    start()
    const working = answers
    answers = () => ({ status: 400, body: { errors: [{ message: 'Invalid token' }] } })
    await sync.watched(episode(267440, 3, 1))
    expect(told[0]).toContain('Connect it again')
    expect(state).toMatchObject({ account: undefined, pending: [{ name: 'S3 E1' }] })
    await expect(sync.connect('nonsense')).rejects.toThrow('didn’t accept that code')
    answers = working
    expect(await sync.connect(' new-code ')).toBe('ImSemaj')
    await vi.waitFor(() => expect(saved).toHaveLength(1))
  })
  it('does nothing until an account is connected', async () => {
    start()
    state.account = undefined
    await sync.watched(episode(267440, 3, 1))
    expect([saved, state.pending]).toEqual([[], []])
  })
})
