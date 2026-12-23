import { type FormEvent, type ReactNode, useEffect, useState } from 'react'
import { ROTATIONS, SCALES, type Background, type Intros, type LibrarySettings, type Settings, type Size, type Source } from '../../../shared/settings'
import type { Account, Home } from '../../../shared/types'
import { useApp } from '../context'
import { Art, Icon, useShade, widePicture } from '../parts'
import { ROW_NAMES, shownShelves, topTitles } from './HomePage'

const TABS = ['Home', 'Appearance', 'Playback', 'Accounts', 'App'] as const
const SOURCES: Record<Source, string> = { recent: 'Recently added', unwatched: 'Unwatched', random: 'Random' }
const BACKGROUNDS: Record<Background, string> = { artwork: 'Match the artwork', dark: 'Dark', black: 'OLED black' }
const INTROS: Record<Intros, string> = { skip: 'Skip', button: 'Show a button', play: 'Play' }
const SIZES: Record<Size, string> = { small: 'Small', medium: 'Medium', large: 'Large' }
const LANGUAGES = { eng: 'English', fre: 'French', jpn: 'Japanese', kor: 'Korean' }
const SHORTCUTS = [['Search', 'Ctrl', 'F'], ['Settings', 'Ctrl', ','], ['Fullscreen', 'F11'], ['Go back', 'Esc']] as const

interface Props {
  account: Account
  home?: Home
  onChange: (change: Partial<Settings>) => void
  onSignOut: () => void
}

export function SettingsPage({ account, home, onChange, onSignOut }: Props) {
  const { settings, fail } = useApp()
  const [tab, setTab] = useState<(typeof TABS)[number]>('Home')
  const [about, setAbout] = useState<{ version: string; mpvPath: string }>()
  const { libraries } = settings
  useShade(home?.featured[0]?.images.backdrop)

  useEffect(() => {
    void window.serenity.about().then((result) => result.ok && setAbout(result.value))
  }, [])

  const changeLibrary = (id: string, change: Partial<LibrarySettings>) => onChange({ libraries: libraries.map((library) => (library.id === id ? { ...library, ...change } : library)) })
  const everyLibrary = (shown: boolean) => onChange({ libraries: libraries.map((library) => ({ ...library, shown })) })

  async function chooseMpv() {
    const result = await window.serenity.chooseMpv()
    if (!result.ok) fail(result)
    else if (result.value && about) setAbout({ ...about, mpvPath: result.value })
  }

  return (
    <main className="page settings">
      <h1>Settings</h1>
      <div className="settings-body">
        <nav className="sections" aria-label="Settings sections">
          {TABS.map((name) => <button key={name} aria-current={name === tab ? 'true' : undefined} onClick={() => setTab(name)}>{name}</button>)}
        </nav>

        <div className="columns">
          {tab === 'Home' && (
            <>
              <div>
                <Group title="Top rows">
                  {settings.topRows.map((row, index) => (
                    <Option key={row.id} label={ROW_NAMES[row.id]}>
                      <Moves name={ROW_NAMES[row.id]} list={settings.topRows} index={index} onMove={(topRows) => onChange({ topRows })} />
                      <Switch label={`Show ${ROW_NAMES[row.id]}`} on={row.shown} onFlip={(shown) => onChange({ topRows: settings.topRows.map((each) => (each.id === row.id ? { ...each, shown } : each)) })} />
                    </Option>
                  ))}
                </Group>
                <Group title="Media bar">
                  <Option label="Show titles from"><Choice options={SOURCES} value={settings.source} onChoose={(source) => onChange({ source })} /></Option>
                  <Option label="Change title" help="Pauses while your mouse is over it.">
                    <select aria-label="Change title" value={settings.rotateSeconds} onChange={(event) => onChange({ rotateSeconds: Number(event.target.value) })}>
                      {ROTATIONS.map((seconds) => <option key={seconds} value={seconds}>{seconds ? `Every ${seconds} seconds` : 'Never'}</option>)}
                    </select>
                  </Option>
                </Group>
                <Group title="Where suggestions come from">
                  <Option stacked label="Libraries used by the media bar, Recently added and Can’t decide?" help="Click one to leave it out. This doesn’t hide its row.">
                    {libraries.map(({ id, name, used }) => (
                      <button
                        key={id}
                        className={used ? 'solid' : 'soft'}
                        aria-pressed={used}
                        // Something has to be left to suggest.
                        disabled={used && libraries.filter((library) => library.used).length === 1}
                        onClick={() => changeLibrary(id, { used: !used })}
                      >
                        {name}
                      </button>
                    ))}
                  </Option>
                </Group>
              </div>
              <div>
                <Group title="Library rows">
                  <Option label="All libraries" help="Hidden ones are still under Libraries and in search.">
                    <button className="soft" onClick={() => everyLibrary(true)}>Show all</button>
                    <button className="soft" onClick={() => everyLibrary(false)}>Hide all</button>
                  </Option>
                  {libraries.map(({ id, name, shown }, index) => (
                    <Option key={id} label={name}>
                      <Moves name={name} list={libraries} index={index} onMove={(libraries) => onChange({ libraries })} />
                      <Switch label={`Show ${name}`} on={shown} onFlip={(shown) => changeLibrary(id, { shown })} />
                    </Option>
                  ))}
                </Group>
              </div>
            </>
          )}

          {tab === 'Appearance' && (
            <div>
              <Group title="Color">
                <Option label="Background" help="Matching takes a deep shade from the picture on screen."><Choice options={BACKGROUNDS} value={settings.background} onChoose={(background) => onChange({ background })} /></Option>
              </Group>
              <Group title="Size">
                <Option label="Posters and cards"><Choice options={SIZES} value={settings.size} onChoose={(size) => onChange({ size })} /></Option>
              </Group>
            </div>
          )}

          {(tab === 'Home' || tab === 'Appearance') && home && <Preview home={home} />}

          {tab === 'Playback' && (
            <>
              <div>
                <Group title="Audio and subtitles">
                  {libraries.map(({ id, name, languages }) => (
                    <Option key={id} label={name}>
                      <select aria-label={`${name} audio`} value={languages.audio} onChange={(event) => changeLibrary(id, { languages: { ...languages, audio: event.target.value } })}>
                        <option value="">Original audio</option>
                        {Object.entries(LANGUAGES).map(([code, language]) => <option key={code} value={code}>{language} audio</option>)}
                      </select>
                      <select aria-label={`${name} subtitles`} value={languages.subtitles} onChange={(event) => changeLibrary(id, { languages: { ...languages, subtitles: event.target.value } })}>
                        <option value="off">No subtitles</option>
                        {Object.entries(LANGUAGES).map(([code, language]) => <option key={code} value={code}>{language} subtitles</option>)}
                      </select>
                    </Option>
                  ))}
                </Group>
              </div>
              <div>
                <Group title="Episodes">
                  <Option label="Play the next episode" help="Starts when the current one ends."><Switch label="Play the next episode" on={settings.autoplay} onFlip={(autoplay) => onChange({ autoplay })} /></Option>
                  <Option label="Intros and recaps" help="Needs the Intro Skipper plugin on your server."><Choice options={INTROS} value={settings.intros} onChoose={(intros) => onChange({ intros })} /></Option>
                </Group>
                <Group title="mpv">
                  <Option label="Location" help={about && (about.mpvPath || 'mpv wasn’t found on this PC.')}><button className="soft" onClick={() => void chooseMpv()}>Choose mpv</button></Option>
                  <Option label="Use my mpv.conf" help="Subtitle styling, scaling and shaders come from your own file. A change starts with the next title you play.">
                    <Switch label="Use my mpv.conf" on={settings.useMpvConfig} onFlip={(useMpvConfig) => onChange({ useMpvConfig })} />
                  </Option>
                </Group>
              </div>
            </>
          )}

          {tab === 'Accounts' && (
            <>
              <div>
                <Group title="Jellyfin">
                  <Option label={account.serverName} help={account.server} />
                  <Option label={`Signed in as ${account.userName}`} help="Watch progress saves to this account."><button className="soft" onClick={onSignOut}>Sign out</button></Option>
                </Group>
              </div>
              <div>
                <AniListGroup libraries={libraries} onSync={(id, anilist) => changeLibrary(id, { anilist })} />
                <Group title="Discord">
                  <Option label="Show what I’m watching" help="Your profile shows the title, its poster and how far in you are.">
                    <Switch label="Show what I’m watching on Discord" on={settings.discord} onFlip={(discord) => onChange({ discord })} />
                  </Option>
                </Group>
              </div>
            </>
          )}

          {tab === 'App' && (
            <>
              <div>
                <Group title="Shortcuts">
                  {SHORTCUTS.map(([name, ...keys]) => <Option key={name} label={name}>{keys.map((key) => <kbd key={key}>{key}</kbd>)}</Option>)}
                </Group>
              </div>
              <div>
                <Group title="About"><Option label="Version">{about?.version}</Option></Group>
              </div>
            </>
          )}
        </div>
      </div>
    </main>
  )
}

function AniListGroup({ libraries, onSync }: { libraries: LibrarySettings[]; onSync: (id: string, anilist: boolean) => void }) {
  const { fail, version } = useApp()
  const [status, setStatus] = useState<{ name?: string; last?: string; waiting: number }>()
  const [opened, setOpened] = useState(false)
  const [code, setCode] = useState('')
  const [checking, setChecking] = useState(false)
  const [problem, setProblem] = useState('')

  const refresh = () => void window.serenity.aniList().then((result) => (result.ok ? setStatus(result.value) : fail(result)))
  useEffect(refresh, [version, fail])

  async function open() {
    const result = await window.serenity.openAniList()
    if (result.ok) setOpened(true)
    else fail(result)
  }

  async function connect(event: FormEvent) {
    event.preventDefault()
    setChecking(true)
    setProblem('')
    const result = await window.serenity.connectAniList(code)
    setChecking(false)
    if (!result.ok) return setProblem(result.message)
    setCode('')
    setOpened(false)
    refresh()
  }

  async function disconnect() {
    const result = await window.serenity.disconnectAniList()
    if (result.ok) refresh()
    else fail(result)
  }

  if (!status) return null
  if (!status.name) {
    return (
      <Group title="AniList">
        <Option label="Not connected" help="Connect to update your list as you watch."><button className="soft" onClick={() => void open()}>{opened ? 'Open AniList again' : 'Connect'}</button></Option>
        {opened && (
          <Option stacked label="Paste the code from AniList" help="Approve Serenity in your browser, then copy the whole code it shows you.">
            <form className="code" onSubmit={(event) => void connect(event)}>
              <input type="password" aria-label="Code from AniList" autoFocus spellCheck={false} value={code} onChange={(event) => setCode(event.target.value)} />
              <button className="solid" disabled={checking}>{checking ? 'Checking…' : 'Save'}</button>
            </form>
            {problem && <p role="alert">{problem}</p>}
          </Option>
        )}
      </Group>
    )
  }
  return (
    <Group title="AniList">
      <Option label={`Connected as ${status.name}`} help={[status.last ? `Last recorded: ${status.last}.` : 'Your list updates when you finish something.', status.waiting > 0 && `${status.waiting} waiting to be sent.`].filter(Boolean).join(' ')}>
        <button className="soft" onClick={() => void disconnect()}>Disconnect</button>
      </Option>
      <Option stacked label="Libraries to sync" help="Click one to turn it on or off.">
        {libraries.map(({ id, name, anilist }) => <button key={id} className={anilist ? 'solid' : 'soft'} aria-pressed={anilist} onClick={() => onSync(id, !anilist)}>{name}</button>)}
      </Option>
    </Group>
  )
}

const Group = ({ title, children }: { title: string; children: ReactNode }) => (
  <section aria-label={title}>
    <h2>{title}</h2>
    {children}
  </section>
)

const Option = ({ label, help, stacked, children }: { label: string; help?: string; stacked?: boolean; children?: ReactNode }) => (
  <div className={stacked ? 'option stacked' : 'option'}>
    <div>{label}{help && <small>{help}</small>}</div>
    {children && <div className="controls">{children}</div>}
  </div>
)

const Switch = ({ label, on, onFlip }: { label: string; on: boolean; onFlip: (on: boolean) => void }) => (
  <button className="switch" role="switch" aria-checked={on} aria-label={label} onClick={() => onFlip(!on)}><span /></button>
)

function Choice<Value extends string>({ options, value, onChoose }: { options: Record<Value, string>; value: Value; onChoose: (value: Value) => void }) {
  return (Object.keys(options) as Value[]).map((each) => <button key={each} className={each === value ? 'solid' : 'soft'} aria-pressed={each === value} onClick={() => onChoose(each)}>{options[each]}</button>)
}

function Moves<Item>({ name, list, index, onMove }: { name: string; list: Item[]; index: number; onMove: (list: Item[]) => void }) {
  const move = (by: number) => {
    const next = [...list]
    next.splice(index + by, 0, ...next.splice(index, 1))
    onMove(next)
  }
  return (
    <>
      <button className="round" aria-label={`Move ${name} up`} disabled={index === 0} onClick={() => move(-1)}><Icon name="up" /></button>
      <button className="round" aria-label={`Move ${name} down`} disabled={index === list.length - 1} onClick={() => move(1)}><Icon name="down" /></button>
    </>
  )
}

/** The home screen in miniature, with the same proportions. */
function Preview({ home }: { home: Home }) {
  const { settings } = useApp()
  const scale = SCALES[settings.size]
  const hero = home.featured[0]
  return (
    <section className="preview-side" aria-label="Preview of your home screen">
      <h2>Your home screen</h2>
      <div className="preview" role="region" aria-label="Preview, scrolls" tabIndex={0}>
        {hero && (
          <div className="mini-hero">
            <Art src={hero.images.backdrop} width={960} />
            <div className="shade-side" />
            <div className="shade-down" />
            <strong>{hero.name}</strong>
          </div>
        )}
        {settings.topRows.map(({ id, shown }) => {
          const titles = topTitles(home, id)
          if (!shown || !titles.length) return null
          if (id === 'pick') return <MiniRow key={id} name={ROW_NAMES[id]} pictures={[titles[0]!.images.backdrop]} width={96.4} ratio="6 / 1" />
          return id === 'watching'
            ? <MiniRow key={id} name={ROW_NAMES[id]} pictures={titles.slice(0, 8).map(widePicture)} width={17.4 * scale} ratio="16 / 9" />
            : <MiniRow key={id} name={ROW_NAMES[id]} pictures={titles.slice(0, 12).map((title) => title.images.poster)} width={10.9 * scale} ratio="2 / 3" />
        })}
        {shownShelves(home, settings).map((shelf) => <MiniRow key={shelf.id} name={shelf.name} pictures={shelf.titles.slice(0, 15).map((title) => title.images.poster)} width={8.4 * scale} ratio="2 / 3" />)}
      </div>
    </section>
  )
}

const MiniRow = ({ name, pictures, width, ratio }: { name: string; pictures: (string | undefined)[]; width: number; ratio: string }) => (
  <div className="mini-row">
    <span>{name}</span>
    <div>{pictures.map((picture, index) => <span key={index} style={{ width: `${width}%`, aspectRatio: ratio }}><Art src={picture} width={width * 9} /></span>)}</div>
  </div>
)
