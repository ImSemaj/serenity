import { useEffect, useState } from 'react'
import { chooseTracks, type MediaFile, speaks, type TrackPicks } from '../../../shared/tracks'
import type { Collection, Details, Languages, Person, Title } from '../../../shared/types'
import { useApp } from '../context'
import { Art, Icon, Logo, minutes, place, Poster, Row, useShade } from '../parts'

export function DetailsPage({ id, preview, onBack }: { id: string; preview: Title; onBack: () => void }) {
  const { open, play, changed, fail, version, settings } = useApp()
  const [details, setDetails] = useState<Details>()
  const [season, setSeason] = useState<number>()
  /** A show takes a second click, because marking every episode loses your place in it. */
  const [asking, setAsking] = useState(false)
  const [picks, setPicks] = useState<TrackPicks>({})
  const [similar, setSimilar] = useState<Title[]>([])
  const [collections, setCollections] = useState<Collection[]>([])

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

  // A show opened from one of its episodes has that episode as its preview, so the ID has to match too.
  const isEpisode = preview.kind === 'Episode' && preview.id === id

  useEffect(() => {
    if (isEpisode) return
    let current = true
    // Extras, so the page is fine without them.
    void window.serenity.similar(id).then((result) => current && result.ok && setSimilar(result.value))
    void window.serenity.collections(id).then((result) => current && result.ok && setCollections(result.value))
    return () => void (current = false)
  }, [id, isEpisode])

  // The clicked card already knows most of this, so the page never flashes empty.
  const title = details?.title ?? preview
  useShade(title.images.backdrop ?? title.images.poster)
  const next = details?.next
  const alike = similar.filter((title) => !collections.some(({ titles }) => titles.some(({ id }) => id === title.id)))
  // Picks belong to one file, so they go when the next episode comes up.
  useEffect(() => setPicks({}), [next?.id])
  const languages = details?.remembered ?? settings.libraries.find((library) => library.id === details?.library?.id || library.name === details?.library?.name)?.languages
  const seasons = [...new Set(details?.episodes.map((episode) => episode.season ?? 0))].sort((a, b) => (a || 999) - (b || 999))
  const episodes = details?.episodes.filter((episode) => (episode.season ?? 0) === season) ?? []

  async function forgetLanguages() {
    if (!next?.showId) return
    const result = await window.serenity.forgetLanguages(next.showId)
    if (!result.ok) return fail(result)
    setPicks({})
    changed()
  }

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
          {isEpisode && <h2 className="episode-title">{title.name}</h2>}
          <p className="facts">
            {[
              isEpisode && place(title),
              title.year,
              details?.certificate,
              (title.kind === 'Movie' || isEpisode) && title.runtimeMs > 0 && minutes(title.runtimeMs),
              title.kind === 'Series' && seasons.filter(Boolean).length > 0 && count(seasons.filter(Boolean).length, 'season'),
              ...(details?.genres.slice(0, 3) ?? []),
            ].filter(Boolean).join(', ') || '\u00a0'}
            {details?.score !== undefined && <span className="score" title="Audience score out of 10"><Icon name="star" size={18} />{details.score.toFixed(1)}</span>}
            {details?.critics !== undefined && <span className="score">{Math.round(details.critics)}% from critics</span>}
          </p>
          {(title.kind !== 'Episode' || isEpisode) && title.overview && <p className="overview long">{title.overview}</p>}
          <div className="buttons">
            {next && (
              <button className="solid big" onClick={() => play(next, false, picks)}>
                <Icon name="play" />
                {next.resumeMs ? 'Resume' : 'Play'}{next.kind === 'Episode' && ` ${place(next)}`}
              </button>
            )}
            {next && next.resumeMs > 0 && <button className="soft big" onClick={() => play(next, true, picks)}>Start over</button>}
            {details && <button className="soft big" aria-pressed={title.watched} onClick={() => void setWatched(!title.watched)} onBlur={() => setAsking(false)}>{asking ? `Mark every episode ${title.watched ? 'unwatched' : 'watched'}?` : title.watched ? 'Watched' : 'Mark watched'}</button>}
            {isEpisode && title.showId && <button className="soft big" onClick={() => open(title)}>All episodes</button>}
            <button className="soft big" onClick={onBack}>Back</button>
          </div>
          {details?.file && <Tracks file={details.file} languages={languages ?? { audio: '', subtitles: 'eng' }} picks={picks} onPick={(pick) => setPicks({ ...picks, ...pick })} />}
          {details?.remembered && <p className="remembered">These tracks are remembered for this show. <button className="link" onClick={() => void forgetLanguages()}>Use my settings instead</button></p>}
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
      {details && details.cast.length > 0 && <Row heading="Cast" className="cast">{details.cast.map((person, index) => <CastMember key={`${person.id} ${index}`} person={person} />)}</Row>}
      {collections.map((collection) => <Row key={collection.id} heading={collection.name} className="library">{collection.titles.map((each) => <Poster key={each.id} title={each} />)}</Row>)}
      {alike.length > 0 && <Row heading="More like this" className="library">{alike.map((each) => <Poster key={each.id} title={each} />)}</Row>}
      {details && details.credits.length > 0 && (
        <dl className="credits">
          {details.credits.map(({ label, names }) => <div key={label}><dt>{label}</dt><dd>{names.join(', ')}</dd></div>)}
        </dl>
      )}
    </main>
  )
}

/** What's in the file, and what will play. For a show, playing something with these choices makes them stick. */
function Tracks({ file, languages, picks, onPick }: { file: MediaFile; languages: Languages; picks: TrackPicks; onPick: (pick: TrackPicks) => void }) {
  const chosen = chooseTracks(file.tracks, languages, picks)
  const audio = file.tracks.filter((track) => track.kind === 'audio')
  const subtitles = file.tracks.filter((track) => track.kind === 'subtitles')
  const missing = [
    languages.audio && audio.some((track) => track.language) && !audio.some((track) => speaks(track, languages.audio)) && `${nameOf(languages.audio)} audio`,
    languages.subtitles !== 'off' && !chosen.subtitles && picks.subtitles === undefined && `${nameOf(languages.subtitles)} subtitles`,
  ].filter(Boolean)
  return (
    <div className="tracks">
      {missing.length > 0 && <p className="missing"><Icon name="alert" />This file has no {missing.join(' or ')}.</p>}
      <div className="track-line">
        {audio.length > 1 ? (
          <select aria-label="Audio" value={chosen.audio?.index} onChange={(event) => onPick({ audio: Number(event.target.value) })}>
            {audio.map((track) => <option key={track.index} value={track.index}>{track.label}</option>)}
          </select>
        ) : (
          <span className="only">{audio[0]?.label ?? 'No audio'}</span>
        )}
        {subtitles.length > 0 ? (
          <select aria-label="Subtitles" value={chosen.subtitles?.index ?? 'off'} onChange={(event) => onPick({ subtitles: event.target.value === 'off' ? null : Number(event.target.value) })}>
            <option value="off">No subtitles</option>
            {subtitles.map((track) => <option key={track.index} value={track.index}>{track.label}</option>)}
          </select>
        ) : (
          missing.length === 0 && <span className="only">No subtitles in this file</span>
        )}
        {file.quality && <span className="only">{file.quality}</span>}
      </div>
    </div>
  )
}

const CastMember = ({ person: { name, role, photo } }: { person: Person }) => (
  <div className="person">
    <span className="photo">
      <span aria-hidden="true">{name.split(' ').map((part) => part[0]).slice(0, 2).join('')}</span>
      <Art src={photo} width={190} />
    </span>
    <strong>{name}</strong>
    <span>{role}</span>
  </div>
)

function EpisodeCard({ episode }: { episode: Title }) {
  const { openEpisode, play } = useApp()
  const started = episode.resumeMs > 0 && episode.runtimeMs > 0
  const state = started ? `${minutes(episode.runtimeMs - episode.resumeMs)} left` : episode.watched ? 'Watched' : episode.runtimeMs > 0 ? minutes(episode.runtimeMs) : ''
  return (
    <div className="card wide" data-id={episode.id}>
      <button className="frame" aria-label={`${started ? 'Resume' : 'Play'} ${place(episode)}, ${episode.name}`} onClick={() => play(episode)}>
        <Art src={episode.images.still ?? episode.images.backdrop} width={520} />
        {started && <span className="bar"><span style={{ width: `${(100 * episode.resumeMs) / episode.runtimeMs}%` }} /></span>}
      </button>
      <div className="caption">
        <button className="name" title={episode.name} onClick={() => openEpisode(episode)}>{episode.episode !== undefined && `${episode.episode}. `}{episode.name}</button>
        <span>{state}</span>
      </div>
    </div>
  )
}

const NAMES: Record<string, string> = { eng: 'English', fre: 'French', jpn: 'Japanese', kor: 'Korean' }
/** A remembered language can be any that a file has. */
const nameOf = (code: string) => NAMES[code] ?? code.toUpperCase()
const seasonName = (season = 0) => (season ? `Season ${season}` : 'Specials')
const count = (number: number, word: string) => `${number} ${word}${number === 1 ? '' : 's'}`
