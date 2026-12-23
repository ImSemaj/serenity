import { useEffect, useState } from 'react'
import type { Details, Title } from '../../../shared/types'
import { useApp } from '../context'
import { Art, Icon, Logo, minutes, place, Row, useShade } from '../parts'

export function DetailsPage({ id, preview, onBack }: { id: string; preview: Title; onBack: () => void }) {
  const { play, changed, fail, version } = useApp()
  const [details, setDetails] = useState<Details>()
  const [season, setSeason] = useState<number>()
  /** A show takes a second click, because marking every episode loses your place in it. */
  const [asking, setAsking] = useState(false)

  useEffect(() => {
    let current = true
    void window.serenity.details(id).then((result) => {
      if (!current) return
      if (!result.ok) return fail(result)
      setDetails(result.value)
      setSeason((before) => before ?? result.value.next?.season)
    })
    return () => void (current = false)
  }, [id, version, fail])

  // The clicked card already knows most of this, so the page never flashes empty.
  const title = details?.title ?? preview
  useShade(title.images.backdrop ?? title.images.poster)
  const next = details?.next
  const seasons = [...new Set(details?.episodes.map((episode) => episode.season ?? 0))].sort((a, b) => (a || 999) - (b || 999))
  const episodes = details?.episodes.filter((episode) => (episode.season ?? 0) === season) ?? []

  async function setWatched(watched: boolean) {
    if (title.kind === 'Series' && !asking) return setAsking(true)
    setAsking(false)
    const result = await window.serenity.setWatched(id, watched)
    if (result.ok) changed()
    else fail(result)
  }

  return (
    <main className="details">
      <section className="media-bar">
        <div className="slide on"><Art src={title.images.backdrop} width={innerWidth} eager /></div>
        <div className="shade-side" />
        <div className="shade-down" />
        <div className="hero">
          <Logo title={title} />
          <p className="facts">{[title.year, title.kind === 'Movie' && title.runtimeMs > 0 && minutes(title.runtimeMs), title.kind === 'Series' && seasons.filter(Boolean).length > 0 && count(seasons.filter(Boolean).length, 'season')].filter(Boolean).join(', ') || '\u00a0'}</p>
          {title.kind !== 'Episode' && title.overview && <p className="overview long">{title.overview}</p>}
          <div className="buttons">
            {next && (
              <button className="solid big" onClick={() => play(next)}>
                <Icon name="play" />
                {next.resumeMs ? 'Resume' : 'Play'}{next.kind === 'Episode' && ` ${place(next)}`}
              </button>
            )}
            {next && next.resumeMs > 0 && <button className="soft big" onClick={() => play(next, true)}>Start over</button>}
            {details && <button className="soft big" aria-pressed={title.watched} onClick={() => void setWatched(!title.watched)} onBlur={() => setAsking(false)}>{asking ? `Mark every episode ${title.watched ? 'unwatched' : 'watched'}?` : title.watched ? 'Watched' : 'Mark watched'}</button>}
            <button className="soft big" onClick={onBack}>Back</button>
          </div>
        </div>
      </section>

      {details?.title.kind === 'Series' && details.episodes.length === 0 && <p className="no-episodes">This show has no episodes yet.</p>}
      {episodes.length > 0 && (
        <Row
          key={season}
          className="episodes"
          arrows="always"
          label="episodes"
          showing={next?.id}
          heading={
            seasons.length > 1 ? (
              <div className="chips">
                {seasons.map((number) => <button key={number} className={number === season ? 'solid' : 'soft'} aria-pressed={number === season} onClick={() => setSeason(number)}>{seasonName(number)}</button>)}
              </div>
            ) : (
              seasonName(season)
            )
          }
        >
          {episodes.map((episode) => <EpisodeCard key={episode.id} episode={episode} />)}
        </Row>
      )}
    </main>
  )
}

function EpisodeCard({ episode }: { episode: Title }) {
  const { play } = useApp()
  const started = episode.resumeMs > 0 && episode.runtimeMs > 0
  const state = started ? `${minutes(episode.runtimeMs - episode.resumeMs)} left` : episode.watched ? 'Watched' : episode.runtimeMs > 0 ? minutes(episode.runtimeMs) : ''
  return (
    <button className="card wide" data-id={episode.id} title={episode.name} onClick={() => play(episode)}>
      <span className="frame">
        <Art src={episode.images.still ?? episode.images.backdrop} width={520} />
        {started && <span className="bar"><span style={{ width: `${(100 * episode.resumeMs) / episode.runtimeMs}%` }} /></span>}
      </span>
      <span className="caption">
        <strong>{episode.episode !== undefined && `${episode.episode}. `}{episode.name}</strong>
        <span>{state}</span>
      </span>
    </button>
  )
}

const seasonName = (season = 0) => (season ? `Season ${season}` : 'Specials')
const count = (number: number, word: string) => `${number} ${word}${number === 1 ? '' : 's'}`
