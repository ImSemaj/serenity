// Writes resources/licenses.txt, with the license of every package that ends up inside the app.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const root = join(import.meta.dirname, '..')
const { packages } = JSON.parse(readFileSync(join(root, 'package-lock.json'), 'utf8'))
/** These are built into the page, so npm only knows them as tools. */
const BUILT_IN = ['react', 'react-dom', 'scheduler', '@fontsource-variable/albert-sans'].map((name) => `node_modules/${name}`)

const paths = Object.keys(packages).filter((path) => path && (!packages[path].dev || BUILT_IN.includes(path)))
for (const path of BUILT_IN) if (!paths.includes(path)) throw new Error(`${path} is missing, so its license would be too.`)

const notices = paths.sort().map((path) => {
  const folder = join(root, path)
  const { name, version, license } = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'))
  const file = readdirSync(folder).find((each) => /^(licen[cs]e|copying)/i.test(each))
  return `${name} ${version} (${license})\n\n${file ? readFileSync(join(folder, file), 'utf8').trim() : 'This package comes without a license file.'}\n`
})
writeFileSync(
  join(root, 'resources/licenses.txt'),
  `Serenity includes these packages. Electron's own licenses are in LICENSE.electron.txt and LICENSES.chromium.html.\n\n${notices.join(`\n${'-'.repeat(80)}\n\n`)}`,
)
console.log(`${notices.length} licenses gathered.`)
