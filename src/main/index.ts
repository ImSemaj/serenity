import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import electronUpdater from 'electron-updater'
import { app, BrowserWindow, dialog, ipcMain, nativeImage, net, protocol, safeStorage, screen, shell, session as electronSession } from 'electron'
import { GROUNDS, type Settings, settingsFrom, SUBTITLE_SCALES } from '../shared/settings'
import type { TrackPicks } from '../shared/tracks'
import type { About, Account, Browse, Languages, PlaybackEvent, Result, Title } from '../shared/types'
import { AniList, APPROVE_URL } from './anilist'
import { AnimeIds } from './anime-ids'
import { ART_SCHEME, artPath } from './art'
import { Discord, DISCORD_APP_ID } from './discord'
import { findMpv, mpvHelp } from './find-mpv'
import { type Fetch, FriendlyError, Jellyfin } from './jellyfin'
import { Mpv } from './mpv'
import { Outbox } from './outbox'
import { Playback } from './playback'
import { shadeOf } from './shade'
import { KEY_URL, Updates } from './updates'
import { Store } from './store'

// Chromium's network stack trusts the same certificates as Windows does.
const fetchFn: Fetch = (url, init) => net.fetch(url, init)

protocol.registerSchemesAsPrivileged([{ scheme: ART_SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true } }])

let window: BrowserWindow | undefined
let store: Store
let jellyfin: Jellyfin | undefined
let mpvPath = ''
const resources = app.isPackaged ? process.resourcesPath : join(app.getAppPath(), 'resources')
/** The installer for Windows brings its own mpv. */
const includedMpv = [join(resources, 'mpv', 'mpv.exe')].find((path) => process.platform === 'win32' && existsSync(path))

const mpv = new Mpv(() => ({
  path: mpvPath,
  useConfig: settingsFrom(store.settings).useMpvConfig,
  subtitleScale: SUBTITLE_SCALES[settingsFrom(store.settings).subtitleSize],
  script: join(resources, 'serenity.lua'),
  extraArgs: process.env.SERENITY_MPV_ARGS?.split(' ').filter(Boolean),
}))
const discord = new Discord(DISCORD_APP_ID, async (title) => jellyfin?.publicPoster(title))
let outbox: Outbox
let aniList: AniList
let updates: Updates
/** Finishing something and closing Serenity straight away still has to count. */
let recording: Promise<void> = Promise.resolve()
/** What settings say for the show that's playing. */
let usualLanguages: Languages | undefined
const playback = new Playback(mpv, { send: (...args) => outbox.send(...args) }, sendUpdate, () => settingsFrom(store.settings))

function sendUpdate(update: PlaybackEvent) {
  if (update.type === 'finished') return void (recording = recordOnAniList(update.title).catch(() => {}))
  if (update.type === 'languages') {
    const { showId, languages } = update
    // Back to what settings say anyway means there's nothing to remember.
    const usual = languages.audio === usualLanguages?.audio && languages.subtitles === usualLanguages.subtitles
    return void store.setLanguagesOf(showId, usual ? undefined : languages).catch(() => {})
  }
  if (update.type === 'playing' && settingsFrom(store.settings).discord) discord.update(update.now)
  else if (update.type === 'ended') discord.update(undefined)
  if (window && !window.isDestroyed()) window.webContents.send('playback', update)
}

async function recordOnAniList(title: Title) {
  const at = Date.now()
  if (!jellyfin || !(await aniList.status()).name) return
  const library = await jellyfin.libraryOf(title)
  if (!library || !settingsFrom(store.settings, [library]).libraries[0]?.anilist) return
  await aniList.watched(await jellyfin.describe(title, at))
}

function signedIn(): Jellyfin {
  if (!jellyfin) throw new FriendlyError('Sign in to Jellyfin first.', 'signed-out')
  return jellyfin
}

const account = (client: Jellyfin): Account => ({
  server: client.session.server,
  serverName: client.session.serverName,
  userName: client.session.userName,
})

/** Turns every outcome into a plain value, so raw errors never reach the page. */
function handle<Args extends unknown[], T>(channel: string, action: (...args: Args) => Promise<T>) {
  ipcMain.handle(channel, async (event, ...args): Promise<Result<T>> => {
    if (event.sender !== window?.webContents) return { ok: false, message: 'Not allowed.' }
    try {
      return { ok: true, value: await action(...(args as Args)) }
    } catch (error) {
      if (error instanceof FriendlyError) return { ok: false, message: error.message, code: error.code }
      console.error(`${channel} failed:`, error instanceof Error ? error.message : 'unknown error')
      return { ok: false, message: 'Something went wrong. Try again.' }
    }
  })
}

handle('account', async () => (jellyfin ? account(jellyfin) : null))

handle('sign-in', async (server: string, user: string, password: string) => {
  const client = await Jellyfin.signIn(server, user, password, store.installId, app.getVersion(), fetchFn)
  await store.saveSession(client.session)
  jellyfin = client
  return account(client)
})

handle('sign-out', async () => {
  await playback.stop()
  const client = jellyfin
  jellyfin = undefined
  await store.saveSession(undefined)
  await client?.signOut().catch(() => {}) // Signing out works even when the server is off.
  return null
})

handle('settings', async () => settingsFrom(store.settings, await jellyfin?.libraries().catch(() => undefined)))
handle('save-settings', async (settings: Settings) => {
  const before = settingsFrom(store.settings).subtitleSize
  await store.setSettings(settingsFrom(settings))
  if (settings.subtitleSize !== before) await mpv.scaleSubtitles().catch(() => {}) // Shows right away in what's playing.
  if (!settings.discord) discord.close() // Clears the status right away.
  updates.settingChanged()
  return null
})
handle('about', async (): Promise<About> => ({ version: app.getVersion(), mpvPath: await locateMpv(), includedMpv }))

handle('home', async () => {
  const client = signedIn()
  await outbox.flush(client) // So Continue watching has the right positions.
  return client.home(settingsFrom(store.settings, await client.libraries())) // Fails clearly when the server is off.
})
handle('browse', (browse: Browse, start: number) => signedIn().browse(browse, start))
handle('genres', (library?: string) => signedIn().genres(library))
handle('search', (term: string) => signedIn().search(term))
handle('details', async (id: string) => {
  const details = await signedIn().details(id)
  return { ...details, remembered: store.languagesOf(details.next?.showId) }
})
handle('collections', (id: string) => signedIn().collections(id))
handle('forget-languages', async (showId: string) => {
  await store.setLanguagesOf(showId)
  return null
})
handle('similar', (id: string) => signedIn().similar(id))
handle('set-watched', async (id: string, watched: boolean) => {
  await signedIn().setWatched(id, watched)
  return null
})

const shades = new Map<string, Promise<string | null>>()
handle('shade', (image: string) => {
  let shade = shades.get(image)
  if (!shade) {
    shade = readShade(image).catch(() => null)
    shades.set(image, shade)
  }
  return shade
})

async function readShade(image: string) {
  const path = artPath(`${image}?w=64`, true)
  if (!path) return null
  const picture = nativeImage.createFromBuffer(Buffer.from(await (await signedIn().picture(path)).arrayBuffer()))
  return picture.isEmpty() ? null : shadeOf(picture.toBitmap())
}

/** Where mpv is, looking again if it has moved. One that's already on the PC comes first, because it may have its own setup. */
async function locateMpv(): Promise<string> {
  if (!mpvPath || !existsSync(mpvPath)) mpvPath = (await findMpv()) ?? includedMpv ?? ''
  return mpvPath
}

handle('play', async (title: Title, fromStart: boolean, picks?: TrackPicks) => {
  const client = signedIn()
  if (!(await locateMpv())) throw new FriendlyError(await mpvHelp(), 'mpv-missing')
  await outbox.flush(client)
  const startMs = fromStart ? 0 : (outbox.placeOf(client, title.id) ?? title.resumeMs)
  const library = await client.libraryOf(title).catch(() => undefined)
  const usual = settingsFrom(store.settings, [library ?? { id: '', name: '' }]).libraries[0]!.languages
  const languages = store.languagesOf(title.showId) ?? usual
  // Whatever was playing before still ends with its own.
  await playback.play(client, title, languages, startMs, picks, () => (usualLanguages = usual))
  return null
})

handle('play-next', async () => {
  await playback.playNext()
  return null
})

handle('stop', async () => {
  await playback.stop()
  return null
})

handle('anilist', () => aniList.status())
handle('open-anilist', async () => {
  await shell.openExternal(APPROVE_URL)
  return null
})
handle('connect-anilist', (code: string) => aniList.connect(code))
handle('disconnect-anilist', async () => {
  await aniList.disconnect()
  return null
})

handle('updates', async () => updates.status())
handle('open-update-key-page', async () => {
  await shell.openExternal(KEY_URL)
  return null
})
handle('save-update-key', async (key: string) => {
  await updates.saveKey(key)
  return null
})
handle('forget-update-key', async () => {
  await updates.forgetKey()
  return null
})
handle('check-for-updates', async () => {
  await updates.check()
  return null
})
handle('download-update', async () => {
  await updates.download()
  return null
})
handle('install-update', async () => {
  if (updates.status().state !== 'ready') return null
  await leave()
  updates.install()
  return null
})

handle('choose-mpv', async () => {
  if (!window) return null
  const { filePaths } = await dialog.showOpenDialog(window, {
    title: 'Choose mpv',
    properties: ['openFile'],
    filters: process.platform === 'win32' ? [{ name: 'mpv', extensions: ['exe'] }] : [],
  })
  const path = filePaths[0]
  if (!path) return null
  mpvPath = path // The next title starts it.
  await store.setMpvPath(path)
  return path
})

handle('use-included-mpv', async () => {
  if (!includedMpv) return null
  mpvPath = includedMpv
  await store.setMpvPath(includedMpv)
  return null
})

function createWindow() {
  const { maximized = true, ...bounds } = store.window ?? {}
  // A monitor may have been unplugged since last time.
  const onScreen = 'x' in bounds && screen.getAllDisplays().some(({ workArea: area }) =>
    bounds.x < area.x + area.width - 100 && bounds.x + bounds.width > area.x + 100 && bounds.y >= area.y - 10 && bounds.y < area.y + area.height - 100)
  window = new BrowserWindow({
    width: 1440,
    height: 900,
    ...(onScreen && bounds),
    minWidth: 720,
    minHeight: 540,
    backgroundColor: GROUNDS[settingsFrom(store.settings).background] ?? GROUNDS.dark,
    autoHideMenuBar: true,
    // Windows takes the icon from the app itself.
    ...(process.platform === 'linux' && { icon: app.isPackaged ? join(process.resourcesPath, 'icon.png') : join(app.getAppPath(), 'build/icons/256x256.png') }),
    show: false,
    // The artwork runs to the top edge, with Windows' own buttons on top of it.
    titleBarStyle: 'hidden',
    titleBarOverlay: { color: '#00000000', symbolColor: '#ffffff', height: 64 },
    webPreferences: { preload: join(import.meta.dirname, '../preload/index.cjs'), sandbox: true, contextIsolation: true, nodeIntegration: false },
  })
  if (maximized) window.maximize()
  window.on('close', () => {
    if (window) void store.setWindow({ ...window.getNormalBounds(), maximized: window.isMaximized() })
  })
  window.once('ready-to-show', () => window?.show())
  window.webContents.on('before-input-event', (event, input) => {
    if (input.type !== 'keyDown' || input.key !== 'F11' || !window) return
    event.preventDefault()
    window.setFullScreen(!window.isFullScreen())
  })
  window.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
  window.webContents.on('will-navigate', (event) => event.preventDefault())

  const devServer = process.env.ELECTRON_RENDERER_URL
  if (!app.isPackaged && devServer) void window.loadURL(devServer)
  else void window.loadFile(join(import.meta.dirname, '../renderer/index.html'))
}

if (!app.requestSingleInstanceLock()) {
  app.quit()
} else {
  app.on('second-instance', () => {
    if (window?.isMinimized()) window.restore()
    window?.focus()
  })

  void app.whenReady().then(async () => {
    electronSession.defaultSession.setPermissionRequestHandler((_contents, _permission, allow) => allow(false))
    store = await Store.open(join(app.getPath('userData'), 'serenity.json'), {
      encrypt: (text) => safeStorage.encryptStringAsync(text),
      decrypt: async (data) => (await safeStorage.decryptStringAsync(data)).result,
    })
    outbox = new Outbox({ read: () => store.unsent, write: (unsent) => store.setUnsent(unsent) }, () => jellyfin, () => sendUpdate({ type: 'caught-up' }))
    aniList = new AniList({ read: () => store.aniList(), write: (change) => store.setAniList(change) }, new AnimeIds(join(app.getPath('userData'), 'anime-ids.json'), fetchFn), fetchFn, (message) => sendUpdate({ type: 'warning', message }))
    void aniList.sync() // Anything left from last time.
    const canUpdate = app.isPackaged && (process.platform === 'win32' || process.env.APPIMAGE !== undefined)
    updates = new Updates(canUpdate ? electronUpdater.autoUpdater : undefined, { read: () => store.updateKey(), write: (key) => store.setUpdateKey(key) }, fetchFn, () => settingsFrom(store.settings).updates, (status) => sendUpdate({ type: 'update', status }))
    void updates.start().catch(() => {})
    protocol.handle(ART_SCHEME, async (request) => {
      const path = artPath(request.url)
      if (!path || !jellyfin) return new Response(null, { status: 404 })
      return jellyfin.picture(path).catch(() => new Response(null, { status: 502 }))
    })
    mpvPath = store.mpvPath ?? ''
    const saved = await store.session()
    if (saved) jellyfin = new Jellyfin(saved, app.getVersion(), fetchFn)
    createWindow()
  })

  app.on('window-all-closed', () => app.quit())

  app.on('before-quit', (event) => {
    if (left) return
    event.preventDefault()
    void leave().finally(() => app.quit())
  })
}

let left = false
/** Saves the position and closes mpv, before Serenity goes. */
async function leave() {
  await playback.close().catch(() => {})
  await Promise.race([recording, wait(5000)])
  await store?.flush()
  discord.close()
  outbox?.close()
  aniList?.close()
  updates?.close()
  left = true
}
