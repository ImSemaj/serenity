import { useCallback, useEffect, useRef, useState } from 'react'
import type { LibraryInfo, Title } from '../../../shared/types'
import { useApp } from '../context'
import { Poster } from '../parts'

/** A library, everything, or search results when there is a search term. */
export function LibraryPage({ library: chosen, term, onChoose }: { library?: string; term?: string; onChoose?: (library?: string) => void }) {
  const { fail } = useApp()
  const searching = term !== undefined
  const [libraries, setLibraries] = useState<LibraryInfo[]>([])
  const [titles, setTitles] = useState<Title[]>()
  const [total, setTotal] = useState(0)
  const request = useRef(0)
  const loading = useRef(false)
  /** What's on screen now, so coming Back doesn't load it again. */
  const shown = useRef<string | undefined>(undefined)
  const bottom = useRef<HTMLDivElement>(null)

  useEffect(() => {
    if (!searching) void window.serenity.libraries().then((result) => (result.ok ? setLibraries(result.value) : fail(result)))
  }, [searching, fail])

  const load = useCallback(
    async (start: number) => {
      const id = ++request.current
      loading.current = true
      const result = await window.serenity.browse(chosen, start)
      if (id !== request.current) return // A newer choice has taken over.
      loading.current = false
      if (!result.ok) {
        if (!start) shown.current = undefined
        return fail(result)
      }
      setTotal(result.value.total)
      setTitles((before) => (start && before ? [...before, ...result.value.titles] : result.value.titles))
    },
    [chosen, fail],
  )

  useEffect(() => {
    if (searching || shown.current === (chosen ?? 'all')) return
    shown.current = chosen ?? 'all'
    setTitles(undefined)
    void load(0)
  }, [searching, chosen, load])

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

  const heading = searching ? `Results for “${term.trim()}”` : (libraries.find(({ id }) => id === chosen)?.name ?? (chosen ? '' : 'Everything'))
  return (
    <main className="page">
      <h1>{heading || '\u00a0'}</h1>
      {!searching && (
        <div className="chips">
          {[{ id: undefined, name: 'All' }, ...libraries].map(({ id, name }) => (
            <button key={id ?? 'all'} className={id === chosen ? 'solid' : 'soft'} aria-pressed={id === chosen} onClick={() => { onChoose?.(id); scrollTo(0, 0) }}>{name}</button>
          ))}
        </div>
      )}
      {titles?.length === 0 && <p>{searching ? 'Nothing matches that. Try fewer letters.' : 'This library is empty.'}</p>}
      <div className="grid">{titles?.map((title) => <Poster key={title.id} title={title} />)}</div>
      <div ref={bottom} />
    </main>
  )
}
