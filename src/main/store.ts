import { randomUUID } from 'node:crypto'
import { mkdir, readFile, rename, writeFile } from 'node:fs/promises'
import { dirname } from 'node:path'
import type { Settings } from '../shared/settings'
import type { Languages } from '../shared/types'
import type { AniListState } from './anilist'
import type { Watched } from './anime-ids'
import type { Session } from './jellyfin'
import type { Unsent } from './outbox'

export interface Cipher {
  encrypt(text: string): Promise<Buffer>
  decrypt(data: Buffer): Promise<string>
}

export interface WindowPlace {
  x: number
  y: number
  width: number
  height: number
  maximized: boolean
}

interface Saved {
  installId: string
  window?: WindowPlace
  mpvPath?: string
  settings?: Partial<Settings>
  /** Languages for shows where a track was changed, by the show's ID. */
  showLanguages?: Record<string, Languages>
  encryptedUpdateKey?: string
  aniList?: { name?: string; encryptedToken?: string; pending?: Watched[]; last?: string }
  /** Positions Jellyfin hasn't accepted yet. */
  unsent?: Unsent[]
  session?: Omit<Session, 'token'> & { encryptedToken: string }
}

/** Settings on disk. The sign-in token is encrypted; the password is never saved. */
export class Store {
  private writing: Promise<void> = Promise.resolve()

  private constructor(
    private readonly file: string,
    private readonly cipher: Cipher,
    private data: Saved,
  ) {}

  static async open(file: string, cipher: Cipher): Promise<Store> {
    let data: Partial<Saved> = {}
    try {
      data = JSON.parse(await readFile(file, 'utf8'))
    } catch {
      // First launch, or an unreadable file: start fresh.
    }
    const store = new Store(file, cipher, { ...data, installId: data.installId ?? randomUUID() })
    if (!data.installId) await store.write()
    return store
  }

  get installId() {
    return this.data.installId
  }

  get mpvPath() {
    return this.data.mpvPath
  }

  async setMpvPath(mpvPath: string) {
    this.data = { ...this.data, mpvPath }
    await this.write()
  }

  get settings() {
    return this.data.settings
  }

  async setSettings(settings: Settings) {
    this.data = { ...this.data, settings }
    await this.write()
  }

  languagesOf(showId: string | undefined): Languages | undefined {
    const shows = this.data.showLanguages ?? {}
    return showId !== undefined && Object.hasOwn(shows, showId) ? shows[showId] : undefined
  }

  /** Leave the languages out to forget them. */
  async setLanguagesOf(showId: string, languages?: Languages) {
    const { [showId]: _, ...others } = this.data.showLanguages ?? {}
    this.data = { ...this.data, showLanguages: languages ? { ...others, [showId]: languages } : others }
    await this.write()
  }

  async updateKey(): Promise<string | undefined> {
    const key = this.data.encryptedUpdateKey
    return key ? this.cipher.decrypt(Buffer.from(key, 'base64')).catch(() => undefined) : undefined
  }

  async setUpdateKey(key: string | undefined) {
    this.data = { ...this.data, encryptedUpdateKey: key && (await this.cipher.encrypt(key)).toString('base64') }
    await this.write()
  }

  async aniList(): Promise<AniListState> {
    const { name, encryptedToken, pending = [], last } = this.data.aniList ?? {}
    const token = encryptedToken && (await this.cipher.decrypt(Buffer.from(encryptedToken, 'base64')).catch(() => undefined))
    return { account: name && token ? { name, token } : undefined, pending, last }
  }

  async setAniList(change: Partial<AniListState>) {
    const secret = change.account && (await this.cipher.encrypt(change.account.token)).toString('base64')
    const { account, ...rest } = change
    this.data = { ...this.data, aniList: { ...this.data.aniList, ...rest, ...('account' in change && { name: account?.name, encryptedToken: secret }) } }
    await this.write()
  }

  get unsent() {
    return this.data.unsent ?? []
  }

  async setUnsent(unsent: Unsent[]) {
    this.data = { ...this.data, unsent }
    await this.write()
  }

  get window() {
    return this.data.window
  }

  async setWindow(place: WindowPlace) {
    this.data = { ...this.data, window: place }
    await this.write()
  }

  async session(): Promise<Session | undefined> {
    if (!this.data.session) return undefined
    const { encryptedToken, ...session } = this.data.session
    try {
      return { ...session, token: await this.cipher.decrypt(Buffer.from(encryptedToken, 'base64')) }
    } catch {
      return undefined // Saved under another Windows account: sign in again.
    }
  }

  async saveSession(session: Session | undefined) {
    if (session) {
      const { token, ...rest } = session
      this.data = { ...this.data, session: { ...rest, encryptedToken: (await this.cipher.encrypt(token)).toString('base64') } }
    } else {
      this.data = { ...this.data, session: undefined }
    }
    await this.write()
  }

  /** Resolves once everything is on disk. */
  flush() {
    return this.writing.catch(() => {})
  }

  /** One write at a time, and never a half-written file. */
  private write() {
    this.writing = this.writing.catch(() => {}).then(async () => {
      await mkdir(dirname(this.file), { recursive: true })
      await writeFile(`${this.file}.new`, JSON.stringify(this.data, null, 2))
      await rename(`${this.file}.new`, this.file)
    })
    return this.writing
  }
}
