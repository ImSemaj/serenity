import { type ReactNode, useEffect, useLayoutEffect, useRef, useState } from 'react'
import { GROUNDS, SCALES } from '../../shared/settings'
import type { Title } from '../../shared/types'
import { useApp } from './context'

const PATHS = {
  play: <path d="M5 3.5v17L19 12z" fill="currentColor" />,
  pause: <path d="M6 4h4v16H6zM14 4h4v16h-4z" fill="currentColor" />,
  left: <path d="m15 4-8 8 8 8" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />,
  up: <path d="m4 15 8-8 8 8" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />,
  down: <path d="m4 9 8 8 8-8" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />,
  star: <path d="m12 2.6 2.9 6 6.6.9-4.8 4.6 1.2 6.5-5.9-3.2-5.9 3.2 1.2-6.5L2.5 9.5l6.6-.9z" fill="currentColor" />,
  alert: <path d="M12 3 2 20.5h20zM12 10v4.5M12 17.3v.2" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />,
  gear: (
    <g fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="12" r="3.1" />
      <path d="M10.2 2.8h3.6l.6 2.7 1.7 1 2.6-.9 1.8 3.1-2 1.9v2l2 1.9-1.8 3.1-2.6-.9-1.7 1-.6 2.7h-3.6l-.6-2.7-1.7-1-2.6.9-1.8-3.1 2-1.9v-2l-2-1.9 1.8-3.1 2.6.9 1.7-1z" />
    </g>
  ),
  right: <path d="m9 4 8 8-8 8" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" />,
}

export const Icon = ({ name, size = 20 }: { name: keyof typeof PATHS; size?: number }) => <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">{PATHS[name]}</svg>

/** A picture at the size it's shown. Fades in, and leaves the background alone if it can't load. */
export function Art({ src, width, className = '', alt = '', eager = false }: { src?: string; width: number; className?: string; alt?: string; eager?: boolean }) {
  // Kept per picture. Resetting this in an effect would undo a cached picture that loads right away.
  const [settled, setSettled] = useState<{ src?: string; state: 'ready' | 'failed' }>()
  const state = settled?.src === src ? settled?.state : 'waiting'
  if (!src || state === 'failed') return null
  // Rounded to steps, so a resized window reuses pictures it already has.
  const pixels = Math.ceil((width * devicePixelRatio) / 160) * 160
  return (
    <img
      className={`${className} art ${state}`}
      src={`${src}?w=${pixels}`}
      alt={alt}
      draggable={false}
      loading={eager ? 'eager' : 'lazy'}
      decoding="async"
      onLoad={() => setSettled({ src, state: 'ready' })}
      onError={() => setSettled({ src, state: 'failed' })}
    />
  )
}

/** The title's logo, or its name in the same spot when it has none. */
export function Logo({ title }: { title: Title }) {
  const [failed, setFailed] = useState<string>()
  const name = title.kind === 'Episode' ? title.show : title.name
  return (
    <h1 className="logo">
      {title.images.logo && title.images.logo !== failed ? <img src={`${title.images.logo}?w=1280`} alt={name} draggable={false} onError={() => setFailed(title.images.logo)} /> : name}
    </h1>
  )
}

export function Poster({ title }: { title: Title }) {
  const { open, settings } = useApp()
  const name = title.kind === 'Episode' ? title.show : title.name
  return (
    <button className="card poster" onClick={() => open(title)} aria-label={name} title={name}>
      <span className="fallback">{name}</span>
      <Art src={title.images.poster} width={380 * SCALES[settings.size]} />
    </button>
  )
}

/** An episode's own picture comes first, because that's where custom title cards are. */
export const widePicture = ({ kind, images }: Title) => (kind === 'Episode' ? (images.still ?? images.backdrop) : (images.backdrop ?? images.still))

export function WideCard({ title }: { title: Title }) {
  const { open, openEpisode, play, settings } = useApp()
  const episode = title.kind === 'Episode'
  const name = episode ? title.show : title.name
  const left = Math.max(0, title.runtimeMs - title.resumeMs)
  return (
    <div className="card wide">
      <button className="frame" onClick={() => play(title)} aria-label={`${title.resumeMs ? 'Resume' : 'Play'} ${name}${episode ? `, ${place(title)}` : ''}`}>
        <span className="fallback">{name}</span>
        <Art src={widePicture(title)} width={600 * SCALES[settings.size]} />
        {title.resumeMs > 0 && title.runtimeMs > 0 && <span className="bar"><span style={{ width: `${(100 * title.resumeMs) / title.runtimeMs}%` }} /></span>}
      </button>
      <div className="caption">
        <button className="name" title={name} onClick={() => open(title)}>{name}</button>
        <span>{episode ? place(title) : title.resumeMs > 0 ? `${minutes(left)} left` : minutes(left)}</span>
      </div>
      {episode && <button className="name second" title={title.name} onClick={() => openEpisode(title)}>{title.name}</button>}
    </div>
  )
}

/** A sideways row with arrows, a trackpad or a shift-wheel. */
export function Row({ heading, label = String(heading), action, children, className = '', arrows = 'hover', showing }: {
  heading: ReactNode
  /** What the arrows scroll, when the heading isn't plain text. */
  label?: string
  action?: ReactNode
  children: ReactNode
  className?: string
  arrows?: 'always' | 'hover'
  /** The `data-id` of a card to have in view from the start. */
  showing?: string
}) {
  const strip = useRef<HTMLDivElement>(null)
  const [ends, setEnds] = useState({ start: true, end: false })

  useLayoutEffect(() => {
    const card = showing && strip.current?.querySelector<HTMLElement>(`[data-id="${CSS.escape(showing)}"]`)
    if (!card || !strip.current) return
    const { clientWidth, scrollLeft } = strip.current
    if (card.offsetLeft < scrollLeft || card.offsetLeft + card.offsetWidth > scrollLeft + clientWidth) {
      strip.current.scrollLeft = card.offsetLeft - parseFloat(getComputedStyle(strip.current).paddingLeft)
    }
  }, [showing])

  useEffect(() => {
    const element = strip.current
    if (!element) return
    const measure = () => setEnds({ start: element.scrollLeft < 8, end: element.scrollLeft + element.clientWidth > element.scrollWidth - 8 })
    const observer = new ResizeObserver(measure)
    observer.observe(element)
    element.addEventListener('scroll', measure, { passive: true })
    measure()
    return () => {
      observer.disconnect()
      element.removeEventListener('scroll', measure)
    }
  }, [children])

  const move = (direction: number) => strip.current?.scrollBy({ left: direction * strip.current.clientWidth * 0.8, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' })

  return (
    <section className={`row ${arrows} ${className}`}>
      <div className="row-head">
        {typeof heading === 'string' ? <h2>{heading}</h2> : heading}
        {!(ends.start && ends.end) && (
          <>
            <button className="round arrow" aria-label={`Scroll ${label} back`} disabled={ends.start} onClick={() => move(-1)}><Icon name="left" /></button>
            <button className="round arrow" aria-label={`Scroll ${label} forward`} disabled={ends.end} onClick={() => move(1)}><Icon name="right" /></button>
          </>
        )}
        {action}
      </div>
      <div className="strip" ref={strip}>{children}</div>
    </section>
  )
}

/** Tints the whole window with a deep shade of this picture. */
export function useShade(image?: string) {
  const ground = GROUNDS[useApp().settings.background]
  useEffect(() => {
    if (ground) return document.documentElement.style.setProperty('--ground', ground)
    if (!image) return
    let current = true
    void window.serenity.shade(image).then((result) => {
      if (current && result.ok && result.value) document.documentElement.style.setProperty('--ground', result.value)
    })
    return () => void (current = false)
  }, [image, ground])
}

export const place = (title: Title) => (title.season !== undefined && title.episode !== undefined ? `S${title.season} E${title.episode}` : 'Special')

export function minutes(ms: number): string {
  const total = Math.max(1, Math.round(ms / 60_000))
  const [hours, rest] = [Math.floor(total / 60), total % 60]
  return hours ? `${hours} h${rest ? ` ${rest} min` : ''}` : `${total} min`
}

export function clock(ms: number): string {
  const total = Math.floor(ms / 1000)
  const pad = (part: number) => String(part).padStart(2, '0')
  const [hours, mins, seconds] = [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60]
  return hours ? `${hours}:${pad(mins)}:${pad(seconds)}` : `${mins}:${pad(seconds)}`
}
