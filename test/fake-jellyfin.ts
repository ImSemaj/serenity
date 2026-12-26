import { createReadStream, statSync } from 'node:fs'
import { createServer, type IncomingMessage, type ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import { join } from 'node:path'

const media = join(import.meta.dirname, 'media')
export const TOKEN = 'test-token-123'

export interface Report {
  kind: 'start' | 'progress' | 'stop'
  itemId: string
  seconds: number
  paused: boolean
}

export interface FakeItem {
  Id: string
  Type: string
  Name: string
  library?: string
  DateCreated?: string
  SeriesId?: string
  [field: string]: unknown
}

const VIEWS = [
  { Id: 'lib-movies', Name: 'Movies', CollectionType: 'movies' },
  { Id: 'lib-anime', Name: 'Anime', CollectionType: 'tvshows' },
  { Id: 'lib-hidden', Name: 'Home Videos', CollectionType: 'homevideos' },
]
/** What is really in media/clip.mkv. */
export const CLIP_STREAMS = [
  { Type: 'Video', Index: 0, Codec: 'h264', Width: 1920, Height: 804 },
  { Type: 'Audio', Index: 1, Codec: 'aac', Language: 'eng', Channels: 1, IsDefault: true },
  { Type: 'Audio', Index: 2, Codec: 'aac', Language: 'jpn', Channels: 1 },
  { Type: 'Subtitle', Index: 3, Codec: 'ass', Language: 'eng' },
]
const genreId = (name: string) => `genre-${name.toLowerCase()}`
const day = (number: number) => `2026-12-${String(number).padStart(2, '0')}T00:00:00Z`
const ITEMS: FakeItem[] = [
  { Id: 'episode', Type: 'Episode', Name: 'The river turns', SeriesName: 'Lantern Tide', SeriesId: 'lantern', ParentIndexNumber: 1, IndexNumber: 7, RunTimeTicks: 300_000_000, UserData: { PlaybackPositionTicks: 120_000_000, Played: false } },
  { Id: 'episode-8', Type: 'Episode', Name: 'What it carried', SeriesName: 'Lantern Tide', SeriesId: 'lantern', ParentIndexNumber: 1, IndexNumber: 8, RunTimeTicks: 300_000_000, UserData: { Played: false } },
  { Id: 'movie', Type: 'Movie', Name: 'Harrow Pass', library: 'lib-movies', OfficialRating: 'PG', Genres: ['Western'], CommunityRating: 7.25, Studios: [{ Name: 'High Road' }], People: [{ Id: 'p1', Name: 'Ada Reyes', Role: 'The rider', Type: 'Actor', PrimaryImageTag: 't1' }, { Id: 'p2', Name: 'Sam Holt', Type: 'Director' }, { Id: 'p2', Name: 'Sam Holt', Type: 'Writer' }], MediaSources: [{ Id: 'source', Size: 3_800_000_000, MediaStreams: CLIP_STREAMS }], ProductionYear: 2024, DateCreated: day(3), RunTimeTicks: 300_000_000, UserData: { PlaybackPositionTicks: 0, Played: false }, BackdropImageTags: ['b1'], ImageTags: { Primary: 'p1' } },
  { Id: 'lantern', Type: 'Series', Name: 'Lantern Tide', library: 'lib-anime', ProductionYear: 2026, DateCreated: day(1), DateLastMediaAdded: day(9), UserData: { Played: false }, BackdropImageTags: ['b2'], ImageTags: { Primary: 'p2', Logo: 'l2' } },
]

/** A small stand-in for Jellyfin 12: new sign-in header only, real file streaming. */
export async function fakeJellyfin({ items = ITEMS, views = VIEWS, art }: { items?: FakeItem[]; views?: typeof VIEWS; art?: (id: string, type: string) => string } = {}) {
  const reports: Report[] = []
  const requests: string[] = []
  const state = { failReports: false, failSubtitles: false, cutStreamAfter: 0, staysDown: false, brokenPaths: [] as string[], unknownTracks: false, segments: [] as { Type: string; StartTicks: number; EndTicks: number }[] }
  let cut = false

  const played = (item: FakeItem) => (item.UserData ?? {}) as { Played?: boolean; LastPlayedDate?: string }
  function find(query: URLSearchParams) {
    const types = query.get('includeItemTypes')?.split(',')
    const term = query.get('searchTerm')?.toLowerCase()
    const parent = query.get('parentId')
    const found = items.filter((item) => (!types || types.includes(item.Type)) && (!term || item.Name.toLowerCase().includes(term)) && (!parent || item.library === parent || item.collection === parent) && (query.get('isPlayed') === null || String(played(item).Played ?? false) === query.get('isPlayed')))
    if (query.get('sortBy') === 'DatePlayed') found.sort((a, b) => (played(b).LastPlayedDate ?? '').localeCompare(played(a).LastPlayedDate ?? ''))
    const genre = query.get('genreIds')
    if (genre) found.splice(0, found.length, ...found.filter((item) => (item.Genres as string[] | undefined)?.some((name) => genre.split(',').includes(genreId(name)))))
    const field = { SortName: 'Name', DateLastContentAdded: 'DateCreated', ProductionYear: 'ProductionYear', CommunityRating: 'CommunityRating', Runtime: 'RunTimeTicks' }[query.get('sortBy')?.split(',')[0] ?? '']
    if (field) {
      const way = query.get('sortOrder')?.startsWith('Desc') ? -1 : 1
      const value = (item: FakeItem) => (field === 'DateCreated' ? (item.DateLastMediaAdded ?? item.DateCreated) : item[field]) as string | number
      found.sort((a, b) => ((value(a) ?? '') < (value(b) ?? '') ? -way : (value(a) ?? '') > (value(b) ?? '') ? way : a.Name.localeCompare(b.Name)))
    }
    const start = Number(query.get('startIndex') ?? 0)
    return { Items: found.slice(start, start + Number(query.get('limit') ?? 100)), TotalRecordCount: found.length }
  }

  async function answer(request: IncomingMessage, response: ServerResponse) {
    const url = new URL(request.url ?? '/', 'http://test')
    requests.push(`${request.method} ${request.url}`)
    const body = await new Promise<string>((resolve) => {
      let text = ''
      request.on('data', (chunk) => (text += chunk)).on('end', () => resolve(text))
    })
    const json = (value: unknown, status = 200) => {
      response.writeHead(status, { 'Content-Type': 'application/json' })
      response.end(JSON.stringify(value))
    }
    const path = url.pathname

    if (path === '/System/Info/Public') return json({ ServerName: 'James-Server', Version: '12.1.0' })
    const header = request.headers.authorization ?? ''
    if (path === '/Users/AuthenticateByName') {
      const { Username, Pw } = JSON.parse(body)
      if (!/^MediaBrowser .*DeviceId="[^"]+"/.test(header)) return json({}, 400)
      return Pw === 'right' ? json({ AccessToken: TOKEN, User: { Id: 'user', Name: Username } }) : json({}, 401)
    }
    if (!header.includes(`Token="${TOKEN}"`)) return json({}, 401)

    if (state.brokenPaths.some((broken) => path.startsWith(broken))) return json({}, 500)
    if (path === '/UserViews') return json({ Items: views })
    if (path === '/UserItems/Resume') return json({ Items: items.filter((item) => (item.UserData as { PlaybackPositionTicks?: number })?.PlaybackPositionTicks) })
    if (path === '/Shows/NextUp') return json({ Items: items.filter((item) => item.nextUp || item.Id === 'episode-8') })
    if (path === '/Genres') {
      const names = new Set(find(new URLSearchParams({ parentId: url.searchParams.get('parentId') ?? '', limit: '9999' })).Items.flatMap((item) => (item.Genres as string[] | undefined) ?? []))
      return json({ Items: [...names].sort().map((name) => ({ Id: genreId(name), Name: name })) })
    }
    if (path === '/Items') return json(find(url.searchParams))
    const picture = /^\/Items\/([^/]+)\/Images\/(\w+)$/.exec(path)
    if (picture) {
      if (!art) return json({}, 404)
      response.writeHead(200, { 'Content-Type': 'image/jpeg', 'Cache-Control': 'public, max-age=3600' })
      return createReadStream(art(picture[1]!, picture[2]!)).pipe(response)
    }
    const episodesOf = /^\/Shows\/([^/]+)\/Episodes$/.exec(path)?.[1]
    if (episodesOf) return json({ Items: items.filter((item) => item.Type === 'Episode' && item.SeriesId === episodesOf) })
    const ancestorsOf = /^\/Items\/([^/]+)\/Ancestors$/.exec(path)?.[1]
    if (ancestorsOf) {
      const library = views.find((view) => view.Id === items.find((item) => item.Id === ancestorsOf)?.library)
      return json([{ Id: 'folder', Type: 'Folder', Name: 'media' }, ...(library ? [{ Id: library.Id, Type: 'CollectionFolder', Name: library.Name }] : []), { Id: 'root', Type: 'AggregateFolder', Name: 'root' }])
    }
    const markPlayed = /^\/UserPlayedItems\/([^/]+)$/.exec(path)?.[1]
    if (markPlayed) {
      const item = items.find((item) => item.Id === markPlayed)
      if (item) item.UserData = { Played: request.method === 'POST' }
      return json({})
    }
    if (/^\/Items\/[^/]+\/Similar$/.test(path)) return json({ Items: items.filter((item) => item.Type !== 'Episode' && !path.includes(`/${item.Id}/`)).slice(0, 12) })
    const collectionsOf = /^\/Items\/([^/]+)\/Collections$/.exec(path)?.[1]
    if (collectionsOf) return json({ Items: items.filter((item) => item.Type === 'BoxSet' && item.Id === items.find(({ Id }) => Id === collectionsOf)?.collection) })
    const segmentsOf = /^\/MediaSegments\/([^/]+)$/.exec(path)?.[1]
    if (segmentsOf) return json({ Items: state.segments })
    const single = items.find((item) => path === `/Items/${item.Id}`)
    if (single) return json(single)
    if (path.endsWith('/PlaybackInfo')) {
      const external = path.includes('movie') ? [{ Type: 'Subtitle', Index: 4, Codec: 'subrip', IsExternal: true, Language: 'eng', DisplayTitle: 'English' }] : []
      const inside = state.unknownTracks ? [] : CLIP_STREAMS
      return json({ PlaySessionId: 'session', MediaSources: [{ Id: 'source', MediaStreams: [...inside, ...external] }] })
    }
    if (path === '/Items/lantern/RemoteImages') return json({ Images: [{ Url: 'https://image.example.org/lantern.jpg' }] })
    if (path.endsWith('/RemoteImages')) return json({ Images: [{ Url: `http://${request.headers.host}/private.jpg` }] })
    if (path.includes('/Subtitles/')) {
      if (state.failSubtitles) return json({}, 500)
      response.writeHead(200, { 'Content-Type': 'text/plain' })
      return createReadStream(join(media, 'external.srt')).pipe(response)
    }
    if (path.startsWith('/Videos/')) return stream(request, response)
    if (path.startsWith('/Sessions/Playing')) {
      if (state.failReports) return json({}, 500)
      const report = JSON.parse(body)
      const kind = path.endsWith('/Progress') ? 'progress' : path.endsWith('/Stopped') ? 'stop' : 'start'
      reports.push({ kind, itemId: report.ItemId, seconds: report.PositionTicks / 10_000_000, paused: report.IsPaused })
      response.writeHead(204)
      return response.end()
    }
    if (path === '/Sessions/Logout') return json({})
    return json({}, 404)
  }

  function stream(request: IncomingMessage, response: ServerResponse) {
    if (cut && state.staysDown) return response.destroy()
    const file = join(media, 'clip.mkv')
    const { size } = statSync(file)
    const from = Number(/bytes=(\d+)-/.exec(request.headers.range ?? '')?.[1] ?? 0)
    response.writeHead(request.headers.range ? 206 : 200, {
      'Content-Type': 'video/x-matroska',
      'Accept-Ranges': 'bytes',
      'Content-Length': size - from,
      ...(request.headers.range && { 'Content-Range': `bytes ${from}-${size - 1}/${size}` }),
    })
    if (state.cutStreamAfter) {
      createReadStream(file, { start: from, end: Math.min(size - 1, from + state.cutStreamAfter) })
        .on('data', (chunk) => response.write(chunk))
        .on('end', () => {
          cut = true
          response.destroy()
        })
    } else {
      createReadStream(file, { start: from }).pipe(response)
    }
  }

  const server = createServer((request, response) => void answer(request, response))
  await new Promise<void>((resolve) => server.listen(Number(process.env.FAKE_PORT ?? 0), '127.0.0.1', resolve))
  return {
    url: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    reports,
    requests,
    state,
    close: () => new Promise<void>((resolve) => { server.closeAllConnections(); server.close(() => resolve()) }),
  }
}
