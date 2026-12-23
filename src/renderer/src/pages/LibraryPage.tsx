import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { Genre } from '../../../shared/genres'
import { SORTS, type Sort, type SortBy } from '../../../shared/settings'
import type { Title } from '../../../shared/types'
import { useApp } from '../context'
import { Icon, Poster } from '../parts'

/** A library, everything, or search results when there is a search term. */
export function LibraryPage({ library: chosen, sort: visitSort, term, onChoose, onSort }: {
  library?: string
  sort?: Sort
  term?: string
  onChoose?: (library?: string) => void
  onSort?: (sort: Sort) => void
}) {
  const { fail, settings } = useApp()
  const { libraries } = settings
  const searching = term !== undefined
  // Each library remembers its own. A sort that came with the visit wins until you change it.
  const { by, descending } = visitSort ?? libraries.find(({ id }) => id === chosen)?.sort ?? settings.sort
  const sort = useMemo<Sort>(() => ({ by, descending }), [by, descending])
  const [genres, setGenres] = useState<Genre[]>([])
  const [genre, setGenre] = useState<string>()
  const [unwatched, setUnwatched] = useState(false)
  const [titles, setTitles] = useState<Title[]>()
  const [total, setTotal] = useState(0)
  const request = useRef(0)
  const loading = useRef(false)
  /** What's on screen now, so coming Back doesn't load it again. */
  const shown = useRef<string | undefined>(undefined)
  const bottom = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (searching) return
    let current = true
    // Only a filter, so the page is fine without it.
    void window.serenity.genres(chosen).then((result) => current && setGenres(result.ok ? result.value : []))
    return () => void (current = false)
  }, [searching, chosen])

  const load = useCallback(
    async (start: number) => {
      const id = ++request.current
      loading.current = true
      const result = await window.serenity.browse({ library: chosen, sort, genre, unwatched }, start)
      if (id !== request.current) return // A newer choice has taken over.
      loading.current = false
      if (!result.ok) {
        if (!start) shown.current = undefined
        return fail(result)
      }
      setTotal(result.value.total)
      setTitles((before) => (start && before ? [...before, ...result.value.titles.filter(({ id }) => !before.some((title) => title.id === id))] : result.value.titles))
    },
    [chosen, sort, genre, unwatched, fail],
  )

  useEffect(() => {
    const wanted = JSON.stringify([chosen, sort, genre, unwatched])
    if (searching || shown.current === wanted) return
    shown.current = wanted
    setTitles(undefined)
    void load(0)
  }, [searching, chosen, sort, genre, unwatched, load])

  useEffect(() => {
    if (!searching || !term.trim()) return
    const id = ++request.current
    const timer = setTimeout(async () => {
      const result = await window.serenity.search(term.trim())
      if (id !== request.current) return
      if (result.ok) setTitles(result.value)
      else fail(result)
    }, 250)
    return () => clearTimeout(timer)
  }, [searching, term, fail])

  useEffect(() => {
    if (searching || !bottom.current || !titles || titles.length >= total) return
    const observer = new IntersectionObserver(([entry]) => {
      if (entry?.isIntersecting && !loading.current) void load(titles.length)
    }, { rootMargin: '1200px' })
    observer.observe(bottom.current)
    return () => observer.disconnect()
  }, [searching, titles, total, load])

  const changeSort = (next: Sort) => onSort?.(next)

  const heading = searching ? `Results for “${term.trim()}”` : (libraries.find(({ id }) => id === chosen)?.name ?? (chosen ? '' : 'Everything'))
  return (
    <main className="page">
      <h1>{heading || '\u00a0'}{!searching && titles && <small>{total.toLocaleString()} {total === 1 ? 'title' : 'titles'}</small>}</h1>
      {!searching && (
        <div className="chips">
          {[{ id: undefined, name: 'All' }, ...libraries].map(({ id, name }) => (
            <button key={id ?? 'all'} className={id === chosen ? 'solid' : 'soft'} aria-pressed={id === chosen} onClick={() => { setGenre(undefined); onChoose?.(id); scrollTo(0, 0) }}>{name}</button>
          ))}
        </div>
      )}
      {!searching && (
        <div className="filters">
          <select aria-label="Sort by" value={sort.by} onChange={(event) => changeSort({ by: event.target.value as SortBy, descending: event.target.value !== 'name' })}>
            {Object.entries(SORTS).map(([by, { name }]) => <option key={by} value={by}>{by === sort.by ? `Sort by ${name.toLowerCase()}` : name}</option>)}
          </select>
          <button className="soft" onClick={() => changeSort({ ...sort, descending: !sort.descending })}>
            {sort.descending ? SORTS[sort.by].down : SORTS[sort.by].up}
            <Icon name={sort.descending ? 'down' : 'up'} size={16} />
          </button>
          {genres.length > 0 && (
            <select aria-label="Genre" value={genre ?? ''} onChange={(event) => setGenre(event.target.value || undefined)}>
              <option value="">All genres</option>
              {genres.map(({ id, name }) => <option key={id} value={id}>{name}</option>)}
            </select>
          )}
          <button className={unwatched ? 'solid' : 'soft'} aria-pressed={unwatched} onClick={() => setUnwatched(!unwatched)}>Unwatched only</button>
        </div>
      )}
      {titles?.length === 0 && (
        <p>
          {searching ? 'Nothing matches that. Try fewer letters.' : genre || unwatched ? 'Nothing matches those filters. ' : 'This library is empty.'}
          {!searching && (genre || unwatched) && <button className="soft" onClick={() => { setGenre(undefined); setUnwatched(false) }}>Clear filters</button>}
        </p>
      )}
      <div className="grid">{titles?.map((title) => <Poster key={title.id} title={title} />)}</div>
      <div ref={bottom} />
    </main>
  )
}
