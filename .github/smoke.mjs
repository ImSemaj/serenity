// Opens the built app, to catch one that was packed wrong before anyone installs it.
// Usage: node .github/smoke.mjs <path to the app>
import { spawn } from 'node:child_process'
import { mkdtempSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'
import { chromium } from 'playwright-core'

const { version } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8'))
const PORT = 9333
const app = spawn(process.argv[2], [`--remote-debugging-port=${PORT}`, `--user-data-dir=${mkdtempSync(join(tmpdir(), 'smoke-'))}`, ...(process.platform === 'linux' ? ['--no-sandbox'] : [])], { stdio: 'inherit' })

async function open() {
  for (let tries = 0; ; tries++) {
    try {
      return await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`)
    } catch (error) {
      if (tries === 60 || app.exitCode !== null) throw new Error('The app didn’t open.', { cause: error })
      await wait(500)
    }
  }
}

try {
  const browser = await open()
  const page = browser.contexts()[0].pages()[0] ?? (await browser.contexts()[0].waitForEvent('page'))
  await page.getByRole('button', { name: 'Sign in' }).waitFor({ timeout: 30_000 })
  const about = await page.evaluate(() => window.serenity.about())
  if (about.value?.version !== version) throw new Error(`Expected version ${version}, but the app says ${about.value?.version}.`)
  console.log(`Serenity ${version} opens.`)
} catch (error) {
  console.error(error)
  process.exitCode = 1
} finally {
  app.kill()
}
