import { useEffect, useState } from 'react'
import type { Settings, TopRow } from '../../../shared/settings'
import type { Home, Title } from '../../../shared/types'
import { useApp } from '../context'
import { Art, Icon, Logo, minutes, place, Poster, Row, useShade, WideCard } from '../parts'

export const ROW_NAMES: Record<TopRow, string> = { watching: 'Continue watching', recent: 'Recently added', pick: 'Can’t decide?' }
export const topTitles = (home: Home, row: TopRow) => ({ watching: home.watching, recent: home.recent, pick: home.picks })[row]
/** The library rows to show, in the order chosen in settings. */
export const shownShelves = (home: Home, settings: Settings) =>
  settings.libraries.filter((library) => library.shown).flatMap(({ id }) => home.shelves.filter((shelf) => shelf.id === id && shelf.titles.length > 0))

export function HomePage({ home, problem, onRetry }: { home?: Home; problem: string; onRetry: () => void }) {
  const { openLibrary, settings } = useApp()
  if (!home) {
    return problem ? (
      <main className="message">
        <h1>Can’t load your library</h1>
        <p>{problem}</p>
        <button className="solid" onClick={onRetry}>Try again</button>
      </main>
    ) : (
      <main className="loading" aria-busy="true" aria-label="Loading your library" />
    )
  }
  const empty = !home.watching.length && home.shelves.every((shelf) => !shelf.titles.length)
  return (
    <main className="home">
      <MediaBar titles={home.featured} watching={home.watching} />
      {empty && <div className="message"><h1>Nothing here yet</h1><p>Add something to a movie or TV library in Jellyfin, then reopen Serenity.</p></div>}
      {settings.topRows.map(({ id, shown }) => {
        if (!shown || !topTitles(home, id).length) return null
        if (id === 'watching') return <Row key={id} heading={ROW_NAMES[id]} arrows="always">{home.watching.map((title) => <WideCard key={title.id} title={title} />)}</Row>
        if (id === 'pick') return <Pick key={id} titles={home.picks} />
        return (
          <Row key={id} heading={ROW_NAMES[id]} action={<button className="plain" onClick={() => openLibrary(undefined, { by: 'added', descending: true })}>See everything</button>}>
            {home.recent.map((title) => <Poster key={title.id} title={title} />)}
          </Row>
        )
      })}
      {shownShelves(home, settings).map((shelf) => (
        <Row key={shelf.id} heading={shelf.name} className="library" action={<button className="plain" aria-label={`See all of ${shelf.name}`} onClick={() => openLibrary(shelf.id)}>See all</button>}>
          {shelf.titles.map((title) => <Poster key={title.id} title={title} />)}
        </Row>
      ))}
    </main>
  )
}

function MediaBar({ titles, watching }: { titles: Title[]; watching: Title[] }) {
  const { open, play, playing, settings: { rotateSeconds } } = useApp()
  const [index, setIndex] = useState(0)
  const [held, setHeld] = useState(false)
  const at = titles.length ? index % titles.length : 0
  const title = titles[at]
  useShade(title?.images.backdrop)

  useEffect(() => {
    if (held || playing || titles.length < 2 || !rotateSeconds) return
    const calm = matchMedia('(prefers-reduced-motion: reduce)')
    const timer = setTimeout(() => {
      if (!calm.matches && !document.hidden) setIndex(at + 1)
    }, rotateSeconds * 1000)
    return () => clearTimeout(timer)
  }, [at, held, playing, titles.length, rotateSeconds])

  if (!title) return <div className="no-media-bar" />
  const started = watching.find((each) => (each.showId ?? each.id) === title.id)
  return (
    <section className="media-bar" aria-label="Featured" onMouseEnter={() => setHeld(true)} onMouseLeave={() => setHeld(false)} onFocus={() => setHeld(true)} onBlur={() => setHeld(false)}>
      {titles.map((each, i) => (
        // Only this picture and its neighbors, so five huge backdrops don't load at once.
        <div key={each.id} className={i === at ? 'slide on' : 'slide'}>
          {(i === at || i === (at + 1) % titles.length || i === (at + titles.length - 1) % titles.length) && <Art src={each.images.backdrop} width={innerWidth} eager />}
        </div>
      ))}
      <div className="shade-side" />
      <div className="shade-down" />
      <div className="hero" key={title.id}>
        <Logo title={title} />
        {title.overview && <p className="overview">{title.overview}</p>}
        <div className="buttons">
          <button className="solid big" onClick={() => play(started ?? title)}><Icon name="play" />{started?.resumeMs ? 'Resume' : 'Play'}{started?.kind === 'Episode' && ` ${place(started)}`}</button>
          <button className="soft big" onClick={() => open(title)}>Details</button>
          <span className="facts">{[title.year, title.kind === 'Movie' && title.runtimeMs > 0 && minutes(title.runtimeMs)].filter(Boolean).join(', ')}</span>
        </div>
      </div>
      {titles.length > 1 && (
        <div className="dots">
          {titles.map((each, i) => <button key={each.id} aria-label={`Show ${each.name}`} aria-current={i === at ? 'true' : undefined} onClick={() => setIndex(i)}><span /></button>)}
        </div>
      )}
    </section>
  )
}

function Pick({ titles }: { titles: Title[] }) {
  const { open } = useApp()
  const [index, setIndex] = useState(0)
  const title = titles[index % titles.length]!
  return (
    <section className="pick" aria-label="A suggestion">
      <Art key={title.id} src={title.images.backdrop} width={innerWidth} />
      <div className="shade-side" />
      <div className="pick-text">
        <h2>Can’t decide?</h2>
        <h3>{title.name}</h3>
        {title.overview && <p className="overview">{title.overview}</p>}
        <div className="buttons">
          {titles.length > 1 && <button className="solid" onClick={() => setIndex(index + 1)}>Pick another</button>}
          <button className="soft" onClick={() => open(title)}>Details</button>
        </div>
      </div>
    </section>
  )
}
