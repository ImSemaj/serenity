import { createContext, use } from 'react'
import type { Settings, Sort } from '../../shared/settings'
import type { TrackPicks } from '../../shared/tracks'
import type { Retry, Title } from '../../shared/types'

export interface Notice {
  text: string
  retry?: Retry
  chooseMpv?: boolean
  /** A new version is waiting. */
  restart?: boolean
}

export interface Actions {
  /** An episode opens its show. */
  open(title: Title): void
  /** The episode's own page. */
  openEpisode(episode: Title): void
  /** Everything when no library is given. A sort given here is only for this visit. */
  openLibrary(library?: string, sort?: Sort): void
  /** A show plays its next episode. */
  play(title: Title, fromStart?: boolean, picks?: TrackPicks): void
  /** Call after changing what's watched. */
  changed(): void
  fail(result: { message: string; code?: string }): void
}

export const AppContext = createContext<(Actions & { version: number; playing: boolean; settings: Settings }) | null>(null)

export function useApp() {
  const app = use(AppContext)
  if (!app) throw new Error('useApp needs AppContext')
  return app
}
