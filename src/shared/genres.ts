import { plain } from './defaults'

export interface Genre {
  /** Jellyfin's ID, or several with commas when one genre has several spellings. */
  id: string
  name: string
}

/** Other spellings and French names that metadata sources use, under one English name. */
const SAME: Record<string, string[]> = {
  Adventure: ['Aventure'],
  Comedy: ['Comédie'],
  Documentary: ['Documentaire'],
  Drama: ['Drame'],
  Family: ['Familial'],
  Fantasy: ['Fantastique'],
  History: ['Histoire'],
  Horror: ['Horreur'],
  Music: ['Musique'],
  Mystery: ['Mystère'],
  'Science Fiction': ['Sci-Fi', 'SF'],
  'TV Movie': ['Téléfilm'],
  War: ['Guerre'],
}

/** Accents, capitals, spaces and hyphens don't make a different genre. */
const key = (name: string) => plain(name).replaceAll('&', 'and').replace(/[^\p{L}\p{N}]/gu, '')
const names = new Map(Object.entries(SAME).flatMap(([name, others]) => [name, ...others].map((each) => [key(each), name])))

/** One entry for each genre, however many ways the server spells it. */
export function mergeGenres(genres: Genre[]): Genre[] {
  const merged = new Map<string, Genre>()
  for (const { id, name } of genres) {
    const shared = names.get(key(name)) ?? name
    const before = merged.get(key(shared))
    merged.set(key(shared), before ? { ...before, id: `${before.id},${id}` } : { id, name: shared })
  }
  return [...merged.values()].sort((a, b) => a.name.localeCompare(b.name))
}
