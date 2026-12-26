// Puts mpv for Windows in resources/mpv, to go inside the installer.
// It's the mpv project's own build, and the full one, because the smaller one needs a Microsoft runtime that not every PC has.
// To move to a newer mpv, change both lines below. `sha256sum` on the new zip gives the second.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const VERSION = '0.42.0'
const SHA256 = 'c7d4ff6a67dd33659f71d81efa56335fea2213c7522fd67235f3abf0d9ea1dbd'

const folder = join(import.meta.dirname, '../resources/mpv')
const stamp = join(folder, 'version.txt')
if (existsSync(stamp) && readFileSync(stamp, 'utf8') === SHA256) process.exit()

const url = `https://github.com/mpv-player/mpv/releases/download/v${VERSION}/mpv-v${VERSION}-x86_64-w64-mingw32-full.zip`
const response = await fetch(url)
if (!response.ok) throw new Error(`Couldn't download mpv (${response.status}).`)
const zip = Buffer.from(await response.arrayBuffer())
if (createHash('sha256').update(zip).digest('hex') !== SHA256) throw new Error('This isn’t the mpv we expected, so it won’t be used.')

rmSync(folder, { recursive: true, force: true })
mkdirSync(folder, { recursive: true })
const file = join(folder, 'mpv.zip')
writeFileSync(file, zip)
const parts = ['mpv.exe', 'LICENSE.GPL']
if (process.platform === 'win32') execFileSync(join(process.env.SystemRoot, 'System32', 'tar.exe'), ['-xf', file, '-C', folder, ...parts])
else execFileSync('unzip', ['-q', file, ...parts, '-d', folder])
rmSync(file)
writeFileSync(
  join(folder, 'README.txt'),
  `This is mpv ${VERSION}, a separate program that Serenity uses to play video. It hasn't been changed.\r
It's free software under the GNU General Public License, which is in LICENSE.GPL.\r
\r
Build:  ${url}\r
Source: https://github.com/mpv-player/mpv/tree/v${VERSION}\r
`,
)
writeFileSync(stamp, SHA256)
console.log(`mpv ${VERSION} is ready.`)
