import { Activity, useCallback, useEffect, useMemo, useRef, useState } from 'react'
import type { Account, Home, NowPlaying, Title } from '../../shared/types'
import { AppContext, type Actions, type Notice } from './context'
import { DetailsPage } from './pages/DetailsPage'
import { HomePage } from './pages/HomePage'
import { LibraryPage } from './pages/LibraryPage'
import { SignIn } from './pages/SignIn'
import { clock, Icon } from './parts'

type Screen = { at: 'home' } | { at: 'library'; library?: string } | { at: 'search'; term: string } | { at: 'details'; id: string; title: Title }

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
  const [now, setNow] = useState<NowPlaying>()
  const [notice, setNotice] = useState<Notice>()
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

  const fail = useCallback(
    (result: { message: string; code?: string }) => {
      if (result.code === 'signed-out') onSignedOut()
      else setNotice({ text: result.message, chooseMpv: result.code === 'mpv-missing' })
    },
    [onSignedOut],
  )

  const loadHome = useCallback(async () => {
    const result = await window.serenity.home()
    if (result.ok) {
      setHome(result.value)
      setHomeProblem('')
    } else if (result.code === 'signed-out') onSignedOut()
    else setHomeProblem(result.message)
  }, [onSignedOut])

  useEffect(() => void loadHome(), [loadHome, version])

  useEffect(
    () =>
      window.serenity.onPlayback((update) => {
        if (update.type === 'playing') return setNow(update.now)
        if (update.type === 'warning') return setNotice({ text: update.message })
        setNow(undefined)
        if (update.problem) setNotice({ text: update.problem })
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
  }, [back])

  const actions = useMemo<Actions>(
    () => ({
      open: (title) => go({ at: 'details', id: title.kind === 'Episode' ? (title.showId ?? title.id) : title.id, title }),
      openLibrary: (library) => go({ at: 'library', library }),
      play: async (title, fromStart = false) => {
        setNotice(undefined)
        let next: Title | undefined = title
        if (title.kind === 'Series') {
          const show = await window.serenity.details(title.id)
          if (!show.ok) return fail(show)
          next = show.value.next
          if (!next) return setNotice({ text: `${title.name} has no episodes yet.` })
        }
        const result = await window.serenity.play(next, fromStart)
        if (!result.ok) fail(result)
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

  return (
    <AppContext value={{ ...actions, version, playing: now !== undefined }}>
      <header className={scrolled ? 'top scrolled' : 'top'}>
        <button className={screen.at === 'home' ? 'tab on' : 'tab'} aria-current={screen.at === 'home' ? 'page' : undefined} onClick={() => go({ at: 'home' })}>Home</button>
        <button className={screen.at === 'library' ? 'tab on' : 'tab'} aria-current={screen.at === 'library' ? 'page' : undefined} onClick={() => go({ at: 'library' })}>Libraries</button>
        <div className="grab" />
        <input id="search" type="search" aria-label="Search your library" placeholder="Search" spellCheck={false} value={screen.at === 'search' ? screen.term : ''} onChange={(event) => search(event.target.value)} />
        <button className="tab" title={`${account.userName} on ${account.serverName}`} onClick={() => void signOut()}>Sign out</button>
      </header>

      {/* Earlier pages stay as they were, so Back returns to the same spot. */}
      {trail.map((page, depth) => (
        <Activity key={`${depth} ${page.at} ${page.at === 'details' ? page.id : ''}`} mode={page === screen ? 'visible' : 'hidden'}>
          {page.at === 'home' && <HomePage home={home} problem={homeProblem} onRetry={() => void loadHome()} />}
          {page.at === 'library' && <LibraryPage library={page.library} onChoose={(library) => setTrail([...trail.slice(0, -1), { at: 'library', library }])} />}
          {page.at === 'search' && <LibraryPage term={page.term} />}
          {page.at === 'details' && <DetailsPage id={page.id} preview={page.title} onBack={back} />}
        </Activity>
      ))}

      <div className="toasts">
        {notice && (
          <div className="toast" role="alert">
            <span>{notice.text}</span>
            {notice.chooseMpv && <button className="dark" onClick={() => void chooseMpv()}>Choose mpv</button>}
            <button className="plain" onClick={() => setNotice(undefined)}>Dismiss</button>
          </div>
        )}
        {now && (
          <div className="toast now">
            <Icon name={now.paused ? 'pause' : 'play'} />
            <span><strong>{now.title}</strong> {clock(now.positionMs)} of {clock(now.durationMs)}</span>
            <button className="dark" onClick={() => void window.serenity.stop()}>Stop</button>
          </div>
        )}
      </div>
    </AppContext>
  )
}

