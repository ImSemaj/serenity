import { Activity, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { SCALES, type Settings, type Sort } from '../../shared/settings'
import type { Account, Home, NowPlaying, Title, UpdateStatus } from '../../shared/types'
import { AppContext, type Actions, type Notice } from './context'
import { DetailsPage } from './pages/DetailsPage'
import { HomePage } from './pages/HomePage'
import { LibraryPage } from './pages/LibraryPage'
import { SettingsPage } from './pages/SettingsPage'
import { SignIn } from './pages/SignIn'
import { clock, Icon } from './parts'

type Screen = { at: 'home' } | { at: 'settings' } | { at: 'library'; library?: string; sort?: Sort } | { at: 'search'; term: string } | { at: 'details'; id: string; title: Title }

export function App() {
  const [account, setAccount] = useState<Account | null>()

  useEffect(() => {
    void window.serenity.account().then((result) => setAccount(result.ok ? result.value : null))
  }, [])

  if (account === undefined) return null
  return account ? <Shell account={account} onSignedOut={() => setAccount(null)} /> : <SignIn onSignedIn={setAccount} />
}

function Shell({ account, onSignedOut }: { account: Account; onSignedOut: () => void }) {
  const [trail, setTrail] = useState<Screen[]>([{ at: 'home' }])
  const [home, setHome] = useState<Home>()
  const [homeProblem, setHomeProblem] = useState('')
  const [settings, setSettings] = useState<Settings>()
  const [now, setNow] = useState<NowPlaying>()
  const [notice, setNotice] = useState<Notice>()
  const [update, setUpdate] = useState<UpdateStatus>()
  const [scrolled, setScrolled] = useState(false)
  /** Goes up whenever watch progress changes, so open pages know to reload. */
  const [version, setVersion] = useState(0)
  const scrollMemory = useRef(new Map<number, number>())
  const screen = trail.at(-1)!

  const go = useCallback((next: Screen) => {
    setTrail((trail) => {
      scrollMemory.current.set(trail.length, scrollY)
      return next.at === 'home' ? [next] : [...trail, next]
    })
    requestAnimationFrame(() => scrollTo(0, 0))
  }, [])

  const back = useCallback(() => {
    setTrail((trail) => {
      if (trail.length === 1) return trail
      const place = scrollMemory.current.get(trail.length - 1) ?? 0
      requestAnimationFrame(() => scrollTo(0, place))
      return trail.slice(0, -1)
    })
  }, [])

  const openSettings = useCallback(() => {
    if (screen.at !== 'settings') go({ at: 'settings' })
  }, [go, screen.at])

  const fail = useCallback(
    (result: { message: string; code?: string }) => {
      if (result.code === 'signed-out') onSignedOut()
      else setNotice({ text: result.message, chooseMpv: result.code === 'mpv-missing' })
    },
    [onSignedOut],
  )

  const requests = useRef(0)
  /** Goes up with every change, so a slow answer never undoes a newer one. */
  const edits = useRef(0)
  const loadHome = useCallback(async () => {
    const [request, edit] = [++requests.current, edits.current]
    void window.serenity.settings().then((result) => result.ok && edit === edits.current && setSettings(result.value))
    const result = await window.serenity.home()
    if (request !== requests.current) return
    if (result.ok) {
      setHome(result.value)
      setHomeProblem('')
    } else if (result.code === 'signed-out') onSignedOut()
    else setHomeProblem(result.message)
  }, [onSignedOut])

  useEffect(() => void loadHome(), [loadHome, version])

  async function changeSettings(change: Partial<Settings>) {
    if (!settings) return
    const next = { ...settings, ...change }
    edits.current++
    setSettings(next)
    const result = await window.serenity.saveSettings(next)
    if (!result.ok) return fail(result)
    // Order and visibility show right away. A different choice of titles has to come from the server.
    const used = (each: Settings) => each.libraries.filter((library) => library.used).map(({ id }) => id).sort().join()
    if (next.source !== settings.source || used(next) !== used(settings)) void loadHome()
  }

  function changeSort(library: string | undefined, sort: Sort) {
    setTrail([...trail.slice(0, -1), { at: 'library', library }])
    void changeSettings(library ? { libraries: settings!.libraries.map((each) => (each.id === library ? { ...each, sort } : each)) } : { sort })
  }

  useEffect(() => {
    if (settings) document.documentElement.style.setProperty('--size', String(SCALES[settings.size]))
  }, [settings])

  useEffect(() => void window.serenity.updates().then((result) => result.ok && setUpdate(result.value)), [])

  useEffect(
    () =>
      window.serenity.onPlayback((update) => {
        if (update.type === 'playing') return setNow(update.now)
        if (update.type === 'warning') return setNotice({ text: update.message })
        if (update.type === 'update') {
          setUpdate(update.status)
          if (update.status.state === 'ready') setNotice({ text: `Serenity ${update.status.version} is ready.`, restart: true })
          return
        }
        if (update.type === 'caught-up') return setVersion((version) => version + 1)
        setNow(undefined)
        if (update.problem) setNotice({ text: update.problem, retry: update.retry })
        setVersion((version) => version + 1)
      }),
    [],
  )

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (event.key === 'Escape') back()
      if (event.ctrlKey && event.key.toLowerCase() === 'f') {
        event.preventDefault()
        document.getElementById('search')?.focus()
      }
      if (event.ctrlKey && event.key === ',') openSettings()
    }
    const onMouse = (event: MouseEvent) => event.button === 3 && back() // The mouse's own back button.
    const onScroll = () => setScrolled(scrollY > 40)
    addEventListener('keydown', onKey)
    addEventListener('mouseup', onMouse)
    addEventListener('scroll', onScroll, { passive: true })
    return () => {
      removeEventListener('keydown', onKey)
      removeEventListener('mouseup', onMouse)
      removeEventListener('scroll', onScroll)
    }
  }, [back, openSettings])

  const actions = useMemo<Actions>(
    () => ({
      open: (title) => go({ at: 'details', id: title.kind === 'Episode' ? (title.showId ?? title.id) : title.id, title }),
      openEpisode: (episode) => go({ at: 'details', id: episode.id, title: episode }),
      openLibrary: (library, sort) => go({ at: 'library', library, sort }),
      play: async (title, fromStart = false, picks) => {
        setNotice(undefined)
        let next: Title | undefined = title
        if (title.kind === 'Series') {
          const show = await window.serenity.details(title.id)
          if (!show.ok) return fail(show)
          next = show.value.next
          if (!next) return setNotice({ text: `${title.name} has no episodes yet.` })
        }
        const result = await window.serenity.play(next, fromStart, picks)
        if (!result.ok && result.code) fail(result)
        else if (!result.ok) setNotice({ text: result.message, retry: { title: fromStart ? { ...next, resumeMs: 0 } : next, picks } })
      },
      changed: () => setVersion((version) => version + 1),
      fail,
    }),
    [go, fail],
  )

  function search(text: string) {
    if (screen.at !== 'search') go({ at: 'search', term: text })
    else if (text.trim()) setTrail([...trail.slice(0, -1), { at: 'search', term: text }])
    else back()
  }

  async function chooseMpv() {
    const result = await window.serenity.chooseMpv()
    if (!result.ok) fail(result)
    else if (result.value) setNotice({ text: 'mpv is set. Pick something to play.' })
  }

  async function signOut() {
    const result = await window.serenity.signOut()
    if (result.ok) onSignedOut()
    else fail(result)
  }

  if (!settings) return <div className="grab-top" />
  return (
    <AppContext value={{ ...actions, version, playing: now !== undefined, settings }}>
      <header className={scrolled ? 'top scrolled' : 'top'}>
        <button className={screen.at === 'home' ? 'tab on' : 'tab'} aria-current={screen.at === 'home' ? 'page' : undefined} onClick={() => go({ at: 'home' })}>Home</button>
        <button className={screen.at === 'library' ? 'tab on' : 'tab'} aria-current={screen.at === 'library' ? 'page' : undefined} onClick={() => go({ at: 'library' })}>Libraries</button>
        <div className="grab" />
        <input id="search" type="search" aria-label="Search your library" placeholder="Search" spellCheck={false} value={screen.at === 'search' ? screen.term : ''} onChange={(event) => search(event.target.value)} />
        <button className={screen.at === 'settings' ? 'round on' : 'round'} aria-label="Settings" title="Settings" aria-current={screen.at === 'settings' ? 'page' : undefined} onClick={openSettings}><Icon name="gear" size={24} /></button>
      </header>

      {/* Earlier pages stay as they were, so Back returns to the same spot. */}
      {trail.map((page, depth) => (
        <Activity key={`${depth} ${page.at} ${page.at === 'details' ? page.id : ''}`} mode={page === screen ? 'visible' : 'hidden'}>
          {page.at === 'home' && <HomePage home={home} problem={homeProblem} onRetry={() => void loadHome()} />}
          {page.at === 'library' && <LibraryPage library={page.library} sort={page.sort} onChoose={(library) => setTrail([...trail.slice(0, -1), { at: 'library', library }])} onSort={(sort) => changeSort(page.library, sort)} />}
          {page.at === 'settings' && <SettingsPage account={account} home={home} update={update} onChange={(change) => void changeSettings(change)} onSignOut={() => void signOut()} />}
          {page.at === 'search' && <LibraryPage term={page.term} />}
          {page.at === 'details' && <DetailsPage id={page.id} preview={page.title} onBack={back} />}
        </Activity>
      ))}

      <div className="toasts">
        {notice && (
          <div className="toast" role="alert">
            <span>{notice.text}</span>
            {notice.retry && <button className="dark" onClick={() => actions.play(notice.retry!.title, false, notice.retry!.picks)}>Try again</button>}
            {notice.restart && <button className="dark" onClick={() => void window.serenity.installUpdate()}>Restart and update</button>}
            {notice.chooseMpv && <button className="dark" onClick={() => void chooseMpv()}>Choose mpv</button>}
            <button className="plain" onClick={() => setNotice(undefined)}>Dismiss</button>
          </div>
        )}
        {now && (
          <div className="toast now">
            <Icon name={now.paused ? 'pause' : 'play'} />
            <span><strong>{now.title}</strong> {clock(now.positionMs)} of {clock(now.durationMs)}</span>
            {now.next && <button className="plain" title={now.next} onClick={() => void window.serenity.playNext().then((result) => !result.ok && fail(result))}>Next episode</button>}
            <button className="dark" onClick={() => void window.serenity.stop()}>Stop</button>
          </div>
        )}
      </div>
    </AppContext>
  )
}

