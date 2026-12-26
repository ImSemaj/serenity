import { contextBridge, ipcRenderer, type IpcRendererEvent } from 'electron'
import type { PlaybackUpdate, SerenityApi } from '../shared/types'

const api: SerenityApi = {
  account: () => ipcRenderer.invoke('account'),
  signIn: (server, user, password) => ipcRenderer.invoke('sign-in', server, user, password),
  signOut: () => ipcRenderer.invoke('sign-out'),
  settings: () => ipcRenderer.invoke('settings'),
  saveSettings: (settings) => ipcRenderer.invoke('save-settings', settings),
  about: () => ipcRenderer.invoke('about'),
  home: () => ipcRenderer.invoke('home'),
  browse: (browse, start) => ipcRenderer.invoke('browse', browse, start),
  genres: (library) => ipcRenderer.invoke('genres', library),
  search: (term) => ipcRenderer.invoke('search', term),
  details: (id) => ipcRenderer.invoke('details', id),
  collections: (id) => ipcRenderer.invoke('collections', id),
  forgetLanguages: (showId) => ipcRenderer.invoke('forget-languages', showId),
  similar: (id) => ipcRenderer.invoke('similar', id),
  setWatched: (id, watched) => ipcRenderer.invoke('set-watched', id, watched),
  shade: (image) => ipcRenderer.invoke('shade', image),
  play: (title, fromStart, picks) => ipcRenderer.invoke('play', title, fromStart, picks),
  playNext: () => ipcRenderer.invoke('play-next'),
  stop: () => ipcRenderer.invoke('stop'),
  aniList: () => ipcRenderer.invoke('anilist'),
  openAniList: () => ipcRenderer.invoke('open-anilist'),
  connectAniList: (code) => ipcRenderer.invoke('connect-anilist', code),
  disconnectAniList: () => ipcRenderer.invoke('disconnect-anilist'),
  updates: () => ipcRenderer.invoke('updates'),
  openUpdateKeyPage: () => ipcRenderer.invoke('open-update-key-page'),
  saveUpdateKey: (key) => ipcRenderer.invoke('save-update-key', key),
  forgetUpdateKey: () => ipcRenderer.invoke('forget-update-key'),
  checkForUpdates: () => ipcRenderer.invoke('check-for-updates'),
  downloadUpdate: () => ipcRenderer.invoke('download-update'),
  installUpdate: () => ipcRenderer.invoke('install-update'),
  chooseMpv: () => ipcRenderer.invoke('choose-mpv'),
  useIncludedMpv: () => ipcRenderer.invoke('use-included-mpv'),
  onPlayback: (listener) => {
    const receive = (_event: IpcRendererEvent, update: PlaybackUpdate) => listener(update)
    ipcRenderer.on('playback', receive)
    return () => ipcRenderer.off('playback', receive)
  },
}

contextBridge.exposeInMainWorld('serenity', api)
