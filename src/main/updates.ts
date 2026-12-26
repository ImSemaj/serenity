import type { AppUpdater } from 'electron-updater'
import type { UpdateStatus } from '../shared/types'
import { type Fetch, FriendlyError } from './jellyfin'

export const REPO = { owner: 'ImSemaj', repo: 'serenity' }
/** GitHub's page for making a key, already filled in apart from choosing the repo. */
export const KEY_URL = `https://github.com/settings/personal-access-tokens/new?${new URLSearchParams({
  name: 'Serenity updates',
  description: 'Lets Serenity download its own updates. Read-only.',
  target_name: REPO.owner,
  expires_in: '366',
  contents: 'read',
})}`

const CHECK_EVERY_MS = 6 * 3_600_000

export interface KeyFile {
  read(): Promise<string | undefined>
  write(key: string | undefined): Promise<void>
}

type Updater = Pick<AppUpdater, 'setFeedURL' | 'checkForUpdates' | 'downloadUpdate' | 'quitAndInstall' | 'autoDownload' | 'autoInstallOnAppQuit' | 'logger'>

/** Keeps Serenity up to date from GitHub. While the repo is private, that takes a key that can only read that one repo. */
export class Updates {
  private state: Pick<UpdateStatus, 'state' | 'version' | 'problem'> = { state: 'idle' }
  private hasKey = false
  /** Unknown until GitHub has answered once. */
  private isPublic?: boolean
  private timer?: NodeJS.Timeout
  private checking?: Promise<void>

  constructor(
    /** Missing when this copy of Serenity can't replace itself, such as while developing. */
    private readonly updater: Updater | undefined,
    private readonly key: KeyFile,
    private readonly fetchFn: Fetch,
    private readonly automatic: () => boolean,
    private readonly changed: (status: UpdateStatus) => void,
    private readonly feed: object = {},
  ) {
    if (!updater) return
    // Its messages can hold request headers, so nothing is logged.
    updater.logger = null
    // It would use these, if the computer has them, instead of the key made for Serenity.
    delete process.env.GH_TOKEN
    delete process.env.GITHUB_TOKEN
  }

  status(): UpdateStatus {
    return { supported: this.updater !== undefined, locked: this.isPublic === false, hasKey: this.hasKey, ...this.state }
  }

  async start() {
    this.hasKey = (await this.key.read()) !== undefined
    if (!this.updater) return
    this.updater.autoDownload = false // So a download only ever starts in one place.
    this.updater.autoInstallOnAppQuit = this.automatic()
    this.timer = setInterval(() => void this.check(), CHECK_EVERY_MS)
    void this.check()
  }

  async saveKey(text: string) {
    const key = text.trim()
    if (!key) throw new FriendlyError('Paste the key from GitHub first.')
    const response = await this.fetchFn(`https://api.github.com/repos/${REPO.owner}/${REPO.repo}/releases/latest`, {
      headers: { Authorization: `Bearer ${key}`, Accept: 'application/vnd.github+json' },
      signal: AbortSignal.timeout(15_000),
    }).catch(() => undefined)
    if (!response) throw new FriendlyError('Can’t reach GitHub. Try again in a minute.')
    if (response.status === 401) throw new FriendlyError('GitHub didn’t accept that key. Copy all of it and try again.')
    if (!response.ok) throw new FriendlyError('That key can’t see the Serenity repo. Give it access to that repo, with Contents set to read-only.')
    await this.key.write(key)
    this.hasKey = true
    void this.check()
  }

  async forgetKey() {
    this.hasKey = false
    await this.key.write(undefined)
    this.set(this.isPublic ? this.state : { state: 'idle' })
  }

  /** Call after the setting changes. */
  settingChanged() {
    if (!this.updater) return
    this.updater.autoInstallOnAppQuit = this.automatic()
    if (this.automatic() && this.state.state === 'available') void this.download()
  }

  /** Never throws: the outcome is in the status. */
  check(): Promise<void> {
    this.checking ??= this.look().finally(() => (this.checking = undefined))
    return this.checking
  }

  async download() {
    if (!this.updater || this.state.state !== 'available') return
    const { version } = this.state
    this.set({ state: 'downloading', version })
    try {
      await this.updater.downloadUpdate()
      this.set({ state: 'ready', version })
    } catch (error) {
      this.failed(error)
    }
  }

  /** Closes Serenity, puts the new version in place and opens it again. */
  install() {
    if (this.state.state === 'ready') this.updater?.quitAndInstall(true, true)
  }

  close() {
    clearInterval(this.timer)
  }

  /** Asks GitHub without a key. Any other answer, such as asking too often, leaves things as they were. */
  private async askIfPublic() {
    const response = await this.fetchFn(`https://api.github.com/repos/${REPO.owner}/${REPO.repo}`, { signal: AbortSignal.timeout(15_000) }).catch(() => undefined)
    if (response?.ok) this.isPublic = true
    else if (response?.status === 404) this.isPublic = false
  }

  private async look() {
    if (!this.updater || this.state.state === 'downloading' || this.state.state === 'ready') return
    this.set({ state: 'checking' })
    try {
      await this.askIfPublic()
      const key = this.isPublic ? undefined : await this.key.read()
      if (this.isPublic === false && !key) return this.set({ state: 'idle' })
      this.updater.setFeedURL({ provider: 'github', ...REPO, private: key !== undefined, ...(key && { token: key }), ...this.feed })
      const found = await this.updater.checkForUpdates()
      if (!found?.isUpdateAvailable) return this.set({ state: 'current' })
      this.set({ state: 'available', version: found.updateInfo.version })
      if (this.automatic()) await this.download()
    } catch (error) {
      this.failed(error)
    }
  }

  private failed(error: unknown) {
    const { code, statusCode, message = '' } = error as { code?: string; statusCode?: number; message?: string }
    // A release has no files for its first few minutes, while GitHub builds them.
    if (code === 'ERR_UPDATER_CHANNEL_FILE_NOT_FOUND' || code === 'ERR_UPDATER_ASSET_NOT_FOUND') return this.set({ state: 'current' })
    const refused = statusCode === 401 || /\b401\b|Bad credentials/.test(message)
    this.set({ state: 'failed', problem: refused ? 'Your GitHub key has stopped working, probably because it ran out. Make a new one.' : 'Couldn’t check for updates. Serenity will try again later.' })
  }

  private set(state: typeof this.state) {
    this.state = state
    this.changed(this.status())
  }
}
