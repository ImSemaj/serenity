import { execFile } from 'node:child_process'
import { existsSync } from 'node:fs'
import { delimiter, join } from 'node:path'
import { promisify } from 'node:util'

const run = promisify(execFile)

/** Looks everywhere mpv usually installs itself. Returns undefined when it isn't found. */
export async function findMpv(env: NodeJS.ProcessEnv = process.env, platform = process.platform): Promise<string | undefined> {
  const windows = platform === 'win32'
  const file = windows ? 'mpv.exe' : 'mpv'
  const places = (env.PATH ?? env.Path ?? '').split(delimiter).filter(Boolean)
  if (windows) {
    const registered = await registeredPath()
    if (registered && existsSync(registered)) return registered
    for (const root of [env.ProgramFiles, env.LOCALAPPDATA && join(env.LOCALAPPDATA, 'Programs'), 'C:\\']) {
      if (root) places.push(join(root, 'mpv'), join(root, 'MPV Player'))
    }
    if (env.LOCALAPPDATA) places.push(join(env.LOCALAPPDATA, 'Microsoft', 'WinGet', 'Links'))
    if (env.USERPROFILE) places.push(join(env.USERPROFILE, 'scoop', 'apps', 'mpv', 'current'))
  }
  return places.map((folder) => join(folder, file)).find((path) => existsSync(path))
}

/** Installers tell Windows where they put an app under "App Paths". */
async function registeredPath(): Promise<string | undefined> {
  for (const hive of ['HKCU', 'HKLM']) {
    try {
      const { stdout } = await run('reg', ['query', `${hive}\\Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\mpv.exe`, '/ve'], { windowsHide: true })
      const path = /REG_(?:EXPAND_)?SZ\s+"?([^"\r\n]+)"?/.exec(stdout)?.[1]?.trim()
      if (path) return path
    } catch {
      // Not registered in this hive.
    }
  }
  return undefined
}
