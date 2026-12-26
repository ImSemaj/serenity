import { useState } from 'react'
import type { UpdateStatus } from '../../../shared/types'
import { useApp } from '../context'
import { CodeBox, Group, Option, Switch } from './options'

const words = ({ state, version, problem }: UpdateStatus) =>
  ({
    idle: 'Not checked yet.',
    checking: 'Checking…',
    current: 'You have the newest version.',
    available: `Version ${version} is out.`,
    downloading: `Downloading version ${version}…`,
    ready: `Version ${version} is ready to install.`,
    failed: problem ?? '',
  })[state]

export function UpdatesGroup({ version, status, onAutomatic }: { version?: string; status?: UpdateStatus; onAutomatic: (on: boolean) => void }) {
  const { fail, settings } = useApp()
  const [opened, setOpened] = useState(false)
  const run = (action: Promise<{ ok: true } | { ok: false; message: string }>) => void action.then((result) => !result.ok && fail(result))

  async function openGitHub() {
    const result = await window.serenity.openUpdateKeyPage()
    if (result.ok) setOpened(true)
    else fail(result)
  }

  async function save(key: string) {
    const result = await window.serenity.saveUpdateKey(key)
    if (result.ok) setOpened(false)
    return result
  }

  if (!status) return null
  const ready = status.supported && (!status.locked || status.hasKey)
  const entering = status.locked && status.supported && (opened || !status.hasKey)
  return (
    <Group title="Updates">
      <Option label={`Version ${version ?? ''}`} help={status.supported ? (ready ? words(status) : 'Updates need a key, because Serenity’s repo is private.') : 'This copy can’t update itself. The installed app can.'}>
        {ready && status.state === 'ready' && <button className="solid" onClick={() => run(window.serenity.installUpdate())}>Restart and update</button>}
        {ready && status.state === 'available' && <button className="solid" onClick={() => run(window.serenity.downloadUpdate())}>Download</button>}
        {ready && ['idle', 'current', 'failed'].includes(status.state) && <button className="soft" onClick={() => run(window.serenity.checkForUpdates())}>Check now</button>}
      </Option>
      {ready && (
        <Option label="Install updates automatically" help="Installs the next time you close the app.">
          <Switch label="Install updates automatically" on={settings.updates} onFlip={onAutomatic} />
        </Option>
      )}
      {status.supported && (status.locked || status.hasKey) && (
        <Option label="GitHub key" help={!status.locked ? 'Only needed while Serenity’s repo is private.' : status.hasKey ? 'Read-only, and only for Serenity’s repo.' : 'On GitHub, choose “Only select repositories”, pick serenity, then generate the key.'}>
          {status.hasKey && <button className="soft" onClick={() => run(window.serenity.forgetUpdateKey())}>Remove</button>}
          {status.locked && <button className="soft" onClick={() => void openGitHub()}>{status.hasKey ? 'Replace' : 'Make a key'}</button>}
        </Option>
      )}
      {entering && <CodeBox label="Paste the key from GitHub" help="GitHub shows it only once. Serenity keeps it encrypted on this PC." onSave={save} />}
    </Group>
  )
}
