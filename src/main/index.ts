import { existsSync } from 'node:fs'
import { join } from 'node:path'
import { app, BrowserWindow, dialog, ipcMain, net, safeStorage, session as electronSession } from 'electron'
import type { Account, Languages, PlaybackUpdate, Result, Title } from '../shared/types'
import { Discord, DISCORD_APP_ID } from './discord'
import { findMpv } from './find-mpv'
import { type Fetch, FriendlyError, Jellyfin } from './jellyfin'
import { Mpv } from './mpv'
import { Playback } from './playback'
import { Store } from './store'

// Chromium's network stack trusts the same certificates as Windows does.
const fetchFn: Fetch = (url, init) => net.fetch(url, init)

let window: BrowserWindow | undefined
let store: Store
let jellyfin: Jellyfin | undefined
let mpvPath = ''

const mpv = new Mpv(() => ({
  path: mpvPath,
  useConfig: true,
  extraArgs: process.env.SERENITY_MPV_ARGS?.split(' ').filter(Boolean),
}))
const discord = new Discord(DISCORD_APP_ID, async (title) => jellyfin?.publicPoster(title))
const playback = new Playback(mpv, (update: PlaybackUpdate) => {
  if (update.type === 'playing') discord.update(update.now)
  else if (update.type === 'ended') discord.update(undefined)
  if (window && !window.isDestroyed()) window.webContents.send('playback', update)
})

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

handle('continue-watching', () => signedIn().continueWatching())
handle('search', (term: string) => signedIn().search(term))
handle('episodes', (seriesId: string) => signedIn().episodes(seriesId))

handle('play', async (title: Title, languages: Languages, fromStart: boolean) => {
  const client = signedIn()
  if (!mpvPath || !existsSync(mpvPath)) mpvPath = (await findMpv()) ?? ''
  if (!mpvPath) throw new FriendlyError('Serenity needs mpv to play video. Install it, or choose mpv.exe if you already have it.', 'mpv-missing')
  await playback.play(client, title, languages, fromStart ? 0 : title.resumeMs)
  return null
})

handle('stop', async () => {
  await playback.stop()
  return null
})

handle('choose-mpv', async () => {
  if (!window) return null
  const { filePaths } = await dialog.showOpenDialog(window, {
    title: 'Choose mpv.exe',
    properties: ['openFile'],
    filters: process.platform === 'win32' ? [{ name: 'mpv', extensions: ['exe'] }] : [],
  })
  const path = filePaths[0]
  if (!path) return null
  await mpv.quit()
  mpvPath = path
  await store.setMpvPath(path)
  return path
})

function createWindow() {
  window = new BrowserWindow({
    width: 1280,
    height: 860,
    minWidth: 640,
    minHeight: 480,
    backgroundColor: '#0f222d',
    autoHideMenuBar: true,
    show: false,
    webPreferences: { preload: join(import.meta.dirname, '../preload/index.cjs'), sandbox: true, contextIsolation: true, nodeIntegration: false },
  })
  window.once('ready-to-show', () => window?.show())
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
    mpvPath = store.mpvPath ?? ''
    const saved = await store.session()
    if (saved) jellyfin = new Jellyfin(saved, app.getVersion(), fetchFn)
    createWindow()
  })

  app.on('window-all-closed', () => app.quit())

  // Save the position and close mpv before leaving.
  let closed = false
  app.on('before-quit', (event) => {
    if (closed) return
    event.preventDefault()
    void playback
      .close()
      .catch(() => {})
      .finally(() => {
        discord.close()
        closed = true
        app.quit()
      })
  })
}
