import { contextBridge, ipcRenderer, type IpcRendererEvent } from 'electron'
import type { PlaybackUpdate, SerenityApi } from '../shared/types'

const api: SerenityApi = {
  account: () => ipcRenderer.invoke('account'),
  signIn: (server, user, password) => ipcRenderer.invoke('sign-in', server, user, password),
  signOut: () => ipcRenderer.invoke('sign-out'),
  continueWatching: () => ipcRenderer.invoke('continue-watching'),
  search: (term) => ipcRenderer.invoke('search', term),
  episodes: (seriesId) => ipcRenderer.invoke('episodes', seriesId),
  play: (title, languages, fromStart) => ipcRenderer.invoke('play', title, languages, fromStart),
  stop: () => ipcRenderer.invoke('stop'),
  chooseMpv: () => ipcRenderer.invoke('choose-mpv'),
  onPlayback: (listener) => {
    const receive = (_event: IpcRendererEvent, update: PlaybackUpdate) => listener(update)
    ipcRenderer.on('playback', receive)
    return () => ipcRenderer.off('playback', receive)
  },
}

contextBridge.exposeInMainWorld('serenity', api)
