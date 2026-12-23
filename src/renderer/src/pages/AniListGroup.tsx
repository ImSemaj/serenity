import { useEffect, useState } from 'react'
import type { LibrarySettings } from '../../../shared/settings'
import { useApp } from '../context'
import { CodeBox, Group, Option } from './options'

export function AniListGroup({ libraries, onSync }: { libraries: LibrarySettings[]; onSync: (id: string, anilist: boolean) => void }) {
  const { fail, version } = useApp()
  const [status, setStatus] = useState<{ name?: string; last?: string; waiting: number }>()
  const [opened, setOpened] = useState(false)

  const refresh = () => void window.serenity.aniList().then((result) => (result.ok ? setStatus(result.value) : fail(result)))
  useEffect(refresh, [version, fail])

  async function open() {
    const result = await window.serenity.openAniList()
    if (result.ok) setOpened(true)
    else fail(result)
  }

  async function connect(code: string) {
    const result = await window.serenity.connectAniList(code)
    if (result.ok) {
      setOpened(false)
      refresh()
    }
    return result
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
        {opened && <CodeBox label="Paste the code from AniList" help="Approve Serenity in your browser, then copy the whole code it shows you." onSave={connect} />}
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
