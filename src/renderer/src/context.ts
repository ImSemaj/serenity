import { createContext, use } from 'react'
import type { Settings } from '../../shared/settings'
import type { TrackPicks } from '../../shared/tracks'
import type { Title } from '../../shared/types'

export interface Notice {
  text: string
  chooseMpv?: boolean
}

export interface Actions {
  open(title: Title): void
  openLibrary(library?: string): void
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
