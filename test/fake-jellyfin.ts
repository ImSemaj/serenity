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

/** A small stand-in for Jellyfin 12: new sign-in header only, real file streaming. */
export async function fakeJellyfin() {
  const reports: Report[] = []
  const requests: string[] = []
  const state = { failReports: false, cutStreamAfter: 0, staysDown: false }
  let cut = false

  const items = [
    { Id: 'episode', Type: 'Episode', Name: 'The river turns', SeriesName: 'Lantern Tide', SeriesId: 'lantern', ParentIndexNumber: 1, IndexNumber: 7, RunTimeTicks: 300_000_000, UserData: { PlaybackPositionTicks: 120_000_000, Played: false } },
    { Id: 'movie', Type: 'Movie', Name: 'Harrow Pass', ProductionYear: 2024, RunTimeTicks: 300_000_000, UserData: { PlaybackPositionTicks: 0, Played: false } },
    { Id: 'series', Type: 'Series', Name: 'Saltglass', ProductionYear: 2025, UserData: { Played: false } },
  ]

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

    if (path === '/UserItems/Resume') return json({ Items: items.slice(0, 1) })
    if (path === '/Items') return json({ Items: items.filter((item) => item.Name.toLowerCase().includes((url.searchParams.get('searchTerm') ?? '').toLowerCase())) })
    if (path === '/Shows/series/Episodes') return json({ Items: items.slice(0, 1) })
    if (path.endsWith('/PlaybackInfo')) {
      const external = path.includes('movie') ? [{ Type: 'Subtitle', Index: 4, Codec: 'subrip', IsExternal: true, Language: 'eng', DisplayTitle: 'English' }] : []
      return json({ PlaySessionId: 'session', MediaSources: [{ Id: 'source', MediaStreams: external }] })
    }
    if (path === '/Items/lantern/RemoteImages') return json({ Images: [{ Url: 'https://image.example.org/lantern.jpg' }] })
    if (path.endsWith('/RemoteImages')) return json({ Images: [{ Url: `http://${request.headers.host}/private.jpg` }] })
    if (path.includes('/Subtitles/')) {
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
