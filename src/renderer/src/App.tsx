import { type FormEvent, useCallback, useEffect, useRef, useState } from 'react'
import type { Account, Languages, NowPlaying, Result, Title } from '../../shared/types'

const AUDIO = [['', 'Original'], ['eng', 'English'], ['jpn', 'Japanese'], ['kor', 'Korean'], ['fre', 'French']] as const
const SUBTITLES = [['off', 'Off'], ['eng', 'English'], ['jpn', 'Japanese'], ['kor', 'Korean'], ['fre', 'French']] as const

interface Notice {
  text: string
  chooseMpv?: boolean
}

export function App() {
  const [account, setAccount] = useState<Account | null>()

  useEffect(() => {
    void window.serenity.account().then((result) => setAccount(result.ok ? result.value : null))
  }, [])

  if (account === undefined) return null
  return account ? <Library account={account} onSignedOut={() => setAccount(null)} /> : <SignIn onSignedIn={setAccount} />
}

function SignIn({ onSignedIn }: { onSignedIn: (account: Account) => void }) {
  const [problem, setProblem] = useState('')
  const [working, setWorking] = useState(false)

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    setWorking(true)
    setProblem('')
    const result = await window.serenity.signIn(String(form.get('server')), String(form.get('user')), String(form.get('password')))
    setWorking(false)
    if (result.ok) onSignedIn(result.value)
    else setProblem(result.message)
  }

  return (
    <main className="sign-in">
      <h1>Serenity</h1>
      <p>Sign in to your Jellyfin server.</p>
      <form onSubmit={submit}>
        <label>
          Server address
          <input name="server" placeholder="192.168.1.10:8096" autoFocus spellCheck={false} />
        </label>
        <label>
          Username
          <input name="user" autoComplete="username" spellCheck={false} />
        </label>
        <label>
          Password
          <input name="password" type="password" autoComplete="current-password" />
        </label>
        <button className="solid" disabled={working}>{working ? 'Signing in…' : 'Sign in'}</button>
        {problem && <p role="alert">{problem}</p>}
      </form>
    </main>
  )
}

function Library({ account, onSignedOut }: { account: Account; onSignedOut: () => void }) {
  const [resume, setResume] = useState<Title[]>([])
  const [found, setFound] = useState<Title[]>()
  const [show, setShow] = useState<{ title: Title; episodes: Title[] }>()
  const [term, setTerm] = useState('')
  const [languages, setLanguages] = useState<Languages>({ audio: '', subtitles: 'eng' })
  const [now, setNow] = useState<NowPlaying>()
  const [notice, setNotice] = useState<Notice>()
  const latestSearch = useRef(0)

  /** Shows any problem and returns the value when there is one. */
  const take = useCallback(<T,>(result: Result<T>): T | undefined => {
    if (result.ok) return result.value
    if (result.code === 'signed-out') onSignedOut()
    setNotice({ text: result.message, chooseMpv: result.code === 'mpv-missing' })
    return undefined
  }, [onSignedOut])

  const refresh = useCallback(async () => setResume(take(await window.serenity.continueWatching()) ?? []), [take])

  useEffect(() => void refresh(), [refresh])

  useEffect(
    () =>
      window.serenity.onPlayback((update) => {
        if (update.type === 'playing') setNow(update.now)
        else if (update.type === 'warning') setNotice({ text: update.message })
        else {
          setNow(undefined)
          if (update.problem) setNotice({ text: update.problem })
          void refresh()
        }
      }),
    [refresh],
  )

  useEffect(() => {
    const id = ++latestSearch.current
    if (!term.trim()) return setFound(undefined)
    const timer = setTimeout(async () => {
      const titles = take(await window.serenity.search(term.trim()))
      if (id === latestSearch.current) setFound(titles ?? [])
    }, 250)
    return () => clearTimeout(timer)
  }, [term, take])

  async function open(title: Title, fromStart = false) {
    setNotice(undefined)
    if (title.kind === 'Series') {
      const episodes = take(await window.serenity.episodes(title.id))
      if (episodes) setShow({ title, episodes })
    } else {
      take(await window.serenity.play(title, languages, fromStart))
    }
  }

  async function chooseMpv() {
    const path = take(await window.serenity.chooseMpv())
    if (path) setNotice({ text: 'mpv is set. Pick a title to play.' })
  }

  async function signOut() {
    if (take(await window.serenity.signOut()) !== undefined) onSignedOut()
  }

  return (
    <>
      <header>
        <strong>Serenity</strong>
        <input type="search" aria-label="Search your library" placeholder="Search" value={term} onChange={(event) => { setTerm(event.target.value); setShow(undefined) }} />
        <Choice label="Audio" options={AUDIO} value={languages.audio} onChange={(audio) => setLanguages({ ...languages, audio })} />
        <Choice label="Subtitles" options={SUBTITLES} value={languages.subtitles} onChange={(subtitles) => setLanguages({ ...languages, subtitles })} />
        <span className="who">{account.userName} on {account.serverName}</span>
        <button onClick={() => void signOut()}>Sign out</button>
      </header>

      <main>
        {notice && (
          <div className="notice" role="alert">
            <span>{notice.text}</span>
            {notice.chooseMpv && <button className="solid" onClick={() => void chooseMpv()}>Choose mpv</button>}
            <button onClick={() => setNotice(undefined)}>Dismiss</button>
          </div>
        )}
        {show ? (
          <>
            <button onClick={() => setShow(undefined)}>Back</button>
            <Titles heading={show.title.name} titles={show.episodes} empty="This show has no episodes yet." onOpen={open} />
          </>
        ) : found ? (
          <Titles heading={`Results for “${term.trim()}”`} titles={found} empty="Nothing matches that. Try fewer letters." onOpen={open} />
        ) : (
          <Titles heading="Continue watching" titles={resume} empty="Nothing in progress. Search for something to play." onOpen={open} />
        )}
      </main>

      {now && (
        <footer>
          <div>
            <strong>{now.title}</strong>
            <span>{clock(now.positionMs)} of {clock(now.durationMs)}{now.paused && ', paused'}</span>
          </div>
          <progress aria-label="Position" max={now.durationMs || 1} value={Math.min(now.positionMs, now.durationMs)} />
          <button onClick={() => void window.serenity.stop()}>Stop</button>
        </footer>
      )}
    </>
  )
}

function Titles({ heading, titles, empty, onOpen }: { heading: string; titles: Title[]; empty: string; onOpen: (title: Title, fromStart?: boolean) => void }) {
  return (
    <section>
      <h1>{heading}</h1>
      {titles.length === 0 && <p className="quiet">{empty}</p>}
      <ul>
        {titles.map((title) => (
          <li key={title.id}>
            <div>
              <strong>{title.kind === 'Episode' ? `${title.show}: ${title.name}` : title.name}</strong>
              <span className="quiet">{details(title)}</span>
            </div>
            {title.resumeMs > 0 && <button onClick={() => onOpen(title, true)}>Start over</button>}
            <button className="solid" onClick={() => onOpen(title)}>
              {title.kind === 'Series' ? 'Episodes' : title.resumeMs > 0 ? `Resume at ${clock(title.resumeMs)}` : 'Play'}
            </button>
          </li>
        ))}
      </ul>
    </section>
  )
}

function Choice({ label, options, value, onChange }: { label: string; options: readonly (readonly [string, string])[]; value: string; onChange: (value: string) => void }) {
  return (
    <label className="choice">
      {label}
      <select value={value} onChange={(event) => onChange(event.target.value)}>
        {options.map(([code, name]) => <option key={code} value={code}>{name}</option>)}
      </select>
    </label>
  )
}

function details(title: Title): string {
  const kind = title.kind === 'Movie' ? 'Movie' : title.kind === 'Series' ? 'Show' : title.season !== undefined ? `Season ${title.season}, episode ${title.episode ?? '?'}` : 'Episode'
  return [kind, title.kind !== 'Episode' && title.year, title.runtimeMs > 0 && `${Math.round(title.runtimeMs / 60_000)} min`, title.watched && 'watched'].filter(Boolean).join(', ')
}

function clock(ms: number): string {
  const total = Math.floor(ms / 1000)
  const [hours, minutes, seconds] = [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60]
  const pad = (part: number) => String(part).padStart(2, '0')
  return hours ? `${hours}:${pad(minutes)}:${pad(seconds)}` : `${minutes}:${pad(seconds)}`
}
